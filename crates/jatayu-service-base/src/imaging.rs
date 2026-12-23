//! A picture decoded, turned, shrunk and encoded again: the part that covers,
//! thumbnails and the pictures for the assistant share.

use std::io::Cursor;

use image::imageops::FilterType;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits, RgbImage};

use crate::error::{CommandError, CommandResult, codes};

/// The JPEG quality a cover is encoded at, out of a hundred. Where the
/// curve flattens: higher costs bytes nobody can see, lower starts to show
/// in a flat sky or a jacket's gradient.
pub const QUALITY: u8 = 85;

/// `bytes` decoded, within [`limits`], and turned the right way up from the
/// orientation a camera wrote into it -- with whether it already was.
/// `None` for anything that cannot be read. Covers and
/// the pictures for the assistant (`jatayu_service::pictures`) are both made
/// from it, with a different size in mind.
pub fn decoded_upright(bytes: &[u8]) -> Option<(DynamicImage, bool)> {
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?;
    reader.limits(limits());
    let mut decoder = reader.into_decoder().ok()?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut image = DynamicImage::from_decoder(decoder).ok()?;
    image.apply_orientation(orientation);
    Some((image, orientation == Orientation::NoTransforms))
}

/// How large a picture this will try to decode.
///
/// A cover is fetched from an address somebody else chose, and ten
/// megabytes of a compressed image can claim to be a hundred thousand
/// pixels square -- a decompression bomb, gigabytes of memory for one
/// picture. Past these, the picture is kept as it came instead (see the
/// module doc), which is no worse than before this module existed.
pub fn limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(16_384);
    limits.max_image_height = Some(16_384);
    limits.max_alloc = Some(256 * 1024 * 1024);
    limits
}

/// `image` with its longer side brought down to `max_side` -- a cover's
/// `jatayu_service::covers::MAX_SIDE`, say.
///
/// In two steps when it is far larger: a fast box filter to twice the size
/// wanted, then Lanczos for the last halving. The box filter alone leaves a
/// cover soft at the end, and Lanczos alone over a phone's photograph is
/// most of a second of work for detail the box filter would have averaged
/// away anyway.
pub fn scaled_down(image: &DynamicImage, max_side: u32) -> DynamicImage {
    let near = max_side * 2;
    let staged;
    let from = if image.width().max(image.height()) > near {
        staged = image.thumbnail(near, near);
        &staged
    } else {
        image
    };
    from.resize(max_side, max_side, FilterType::Lanczos3)
}

/// `image` as plain RGB, anything see-through laid over white.
pub fn flattened(image: &DynamicImage) -> RgbImage {
    if !image.has_alpha() {
        return image.to_rgb8();
    }
    let rgba = image.to_rgba8();
    let mut rgb = RgbImage::new(rgba.width(), rgba.height());
    for (out, pixel) in rgb.pixels_mut().zip(rgba.pixels()) {
        let [r, g, b, a] = pixel.0;
        let over_white = |c: u8| -> u8 {
            let (c, a) = (u32::from(c), u32::from(a));
            ((c * a + 255 * (255 - a) + 127) / 255) as u8
        };
        out.0 = [over_white(r), over_white(g), over_white(b)];
    }
    rgb
}

/// `image` encoded as a JPEG at [`QUALITY`]: baseline, with colour at half
/// resolution each way (4:2:0, which `jpeg-encoder` picks below quality 90
/// and which is libjpeg's own default). On real jackets that is a fifth
/// smaller than `image`'s own encoder at the same quality, which keeps
/// colour at half resolution one way only.
///
/// Two things measured and left out. Progressive encoding came out slightly
/// larger. And Huffman tables fitted to the picture, which would save a
/// further two or three per cent, produce files `image`'s own decoder reads
/// back wrong -- flat white decodes as green -- though libjpeg reads them
/// fine. Anything here that decodes a stored cover again would then spoil
/// it, so the standard tables it is; `stored_covers_read_back_as_they_were_drawn`
/// is the test that would catch it coming back.
///
/// `None` only for a picture the encoder cannot take -- one more than 65,535
/// pixels on a side, which [`MAX_SIDE`] has already made impossible.
pub fn jpeg(image: &RgbImage) -> Option<Vec<u8>> {
    let width = u16::try_from(image.width()).ok()?;
    let height = u16::try_from(image.height()).ok()?;
    let mut out = Vec::new();
    let encoder = jpeg_encoder::Encoder::new(&mut out, QUALITY);
    encoder.encode(image.as_raw(), width, height, jpeg_encoder::ColorType::Rgb).ok()?;
    Some(out)
}

/// The longest side a picture for the assistant keeps, in pixels: the box
/// OpenAI fits every picture into before looking at it.
pub const MAX_SIDE: u32 = 2048;

/// The largest picture taken, in bytes, before anything is done to it.
/// Roomy: a phone's photograph is a few megabytes, and a large PNG
/// screenshot of a wide display not much more.
pub const MAX_BYTES: usize = 32 * 1024 * 1024;

/// A picture made ready for the model, not yet stored.
#[derive(Debug)]
pub struct Prepared {
    pub bytes: Vec<u8>,
    pub mime: &'static str,
    pub width: u32,
    pub height: u32,
}

/// Why a picture was refused, in words for the person who sent it.
pub const UNREADABLE: &str = "That picture could not be read. JPEG, PNG, WebP, GIF and BMP \
                          pictures can be sent to the assistant.";

/// `bytes` made into a picture for the model -- see the module doc -- or the
/// reason it cannot be.
///
/// Synchronous and not cheap: decoding a phone's photograph and encoding it
/// again is a good part of a second. `jatayu_service::pictures::store` runs it on the blocking pool;
/// so must anything else that calls it.
pub fn prepare(bytes: &[u8]) -> CommandResult<Prepared> {
    prepare_within(bytes, MAX_SIDE)
}

/// [`prepare`] with the longer side held to `max_side` pixels instead of
/// [`MAX_SIDE`]: a model asked to describe a picture needs far less of it
/// than one asked a question about it (see `jatayu_service::extract::picture`). Everything
/// else is as [`prepare`] -- turned upright, encoded again, nothing of where
/// it was taken left in it.
pub fn prepare_within(bytes: &[u8], max_side: u32) -> CommandResult<Prepared> {
    if bytes.len() > MAX_BYTES {
        return Err(CommandError::new(
            codes::TOO_LARGE,
            format!("That picture is over {} MB.", MAX_BYTES / (1024 * 1024)),
        ));
    }
    let Some((image, _)) = decoded_upright(bytes) else {
        return Err(CommandError::new(codes::NOT_AN_IMAGE, UNREADABLE));
    };
    let fits = image.width().max(image.height()) <= max_side;
    let image = if fits { image } else { scaled_down(&image, max_side) };
    let (width, height) = (image.width(), image.height());

    let unreadable = || CommandError::new(codes::NOT_AN_IMAGE, UNREADABLE);
    let as_jpeg = jpeg(&flattened(&image)).ok_or_else(unreadable)?;
    let photograph = jatayu_core::media::sniff_mime(bytes) == "image/jpeg";
    let (bytes, mime) = match (photograph, png(&image)) {
        (false, Some(as_png)) if as_png.len() <= as_jpeg.len() => (as_png, "image/png"),
        _ => (as_jpeg, "image/jpeg"),
    };
    Ok(Prepared { bytes, mime, width, height })
}

/// `image` as a PNG, carrying nothing but its pixels. `None` if the encoder
/// will not take it, which leaves the JPEG.
fn png(image: &DynamicImage) -> Option<Vec<u8>> {
    let mut out = Cursor::new(Vec::new());
    // Eight bits a channel: a sixteen-bit PNG is twice the bytes for depth
    // no model looks at.
    let image = if image.has_alpha() {
        DynamicImage::ImageRgba8(image.to_rgba8())
    } else {
        DynamicImage::ImageRgb8(image.to_rgb8())
    };
    image.write_to(&mut out, ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

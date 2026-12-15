//! One picture of a monitor from the PipeWire stream the desktop shares.
//!
//! A portal hands over a file descriptor to a PipeWire connection of its own
//! in which each shared monitor is a video node. A picture is: connect with
//! that descriptor, ask the node for raw frames in shared memory, keep the
//! first one that has something in it, and go. Shared memory only, because a
//! DMA-BUF needs the graphics driver's cooperation to read and a plain buffer
//! does not; the desktop falls back to one when told no other will do.
//!
//! PipeWire's objects are `!Send` and run a loop of their own, so each
//! monitor is taken on a thread of its own and nothing here touches the
//! async runtime.

use std::cell::RefCell;
use std::io::Cursor;
use std::os::fd::OwnedFd;
use std::rc::Rc;
use std::time::Duration;

use image::RgbaImage;
use pipewire as pw;
use pw::properties::properties;
use pw::spa;
use pw::spa::buffer::DataType;
use pw::spa::param::video::{VideoFormat, VideoInfoRaw};
use pw::spa::pod::{Object, Pod, Property, PropertyFlags, Value};
use pw::stream::{StreamFlags, StreamState};

/// How long a picture may take, from connecting to the first frame.
const WITHIN: Duration = Duration::from_secs(3);

/// What is said when no picture came.
const FAILED: &str = "The screen could not be pictured.";

/// `SPA_PARAM_BUFFERS_dataType` in `spa/param/buffers.h`: which kinds of
/// memory the stream may be given buffers in, as a mask of `1 << SPA_DATA_*`.
const PARAM_BUFFERS_DATA_TYPE: u32 = 6;

/// How the bytes of one pixel are arranged. The fourth byte, an alpha or
/// padding, is ignored: a screen is opaque.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Order {
    /// Blue, green, red, then the fourth.
    Bgr,
    /// Red, green, blue, then the fourth.
    Rgb,
}

/// The order of `format`'s bytes, for the four-byte formats asked for.
fn order_of(format: VideoFormat) -> Option<Order> {
    match format {
        VideoFormat::BGRx | VideoFormat::BGRA => Some(Order::Bgr),
        VideoFormat::RGBx | VideoFormat::RGBA => Some(Order::Rgb),
        _ => None,
    }
}

/// A picture from a frame's pixels: `data` holds `height` rows of `stride`
/// bytes, of which the first `width * 4` are pixels and the rest padding.
/// `None` for a frame too short to hold them, or a size that is nothing --
/// a stream's claims are checked, not trusted.
pub(super) fn to_rgba(
    data: &[u8],
    width: u32,
    height: u32,
    stride: usize,
    order: Order,
) -> Option<RgbaImage> {
    let (w, h) = (usize::try_from(width).ok()?, usize::try_from(height).ok()?);
    if w == 0 || h == 0 {
        return None;
    }
    let row = w.checked_mul(4)?;
    if stride < row {
        return None;
    }
    let needed = (h - 1).checked_mul(stride)?.checked_add(row)?;
    if data.len() < needed {
        return None;
    }
    let mut out = Vec::with_capacity(row.checked_mul(h)?);
    for y in 0..h {
        let line = data.get(y * stride..y * stride + row)?;
        for px in line.as_chunks::<4>().0 {
            let (a, b, c) = (px[0], px[1], px[2]);
            match order {
                Order::Bgr => out.extend_from_slice(&[c, b, a, 255]),
                Order::Rgb => out.extend_from_slice(&[a, b, c, 255]),
            }
        }
    }
    RgbaImage::from_raw(width, height, out)
}

/// A picture of each of `monitors` -- a descriptor of its own and the node
/// to look at -- in the same order. Any one failing fails all: half a
/// desktop is not a picture of it.
pub(super) fn all(monitors: Vec<(OwnedFd, u32)>) -> Result<Vec<RgbaImage>, String> {
    let mut workers = Vec::new();
    for (fd, node) in monitors {
        let worker = std::thread::Builder::new()
            .name("screen-capture".into())
            .spawn(move || one(fd, node))
            .map_err(|e| {
                tracing::warn!(error = %e, "could not start a capture thread");
                FAILED.to_string()
            })?;
        workers.push(worker);
    }
    let mut pictures = Vec::new();
    let mut failure = None;
    for worker in workers {
        match worker.join() {
            Ok(Ok(picture)) => pictures.push(picture),
            Ok(Err(e)) => failure = failure.or(Some(e)),
            Err(_) => failure = failure.or(Some(FAILED.to_string())),
        }
    }
    match failure {
        Some(e) => Err(e),
        None => Ok(pictures),
    }
}

/// What a frame is read with: the format the stream settled on and where the
/// first good picture goes.
struct Grab {
    format: VideoInfoRaw,
    got: Rc<RefCell<Option<RgbaImage>>>,
}

/// The first frame of `node`, on the connection `fd` is one end of.
fn one(fd: OwnedFd, node: u32) -> Result<RgbaImage, String> {
    run(fd, node).map_err(|e| {
        tracing::warn!(node, error = %e, "a monitor could not be pictured");
        FAILED.to_string()
    })
}

fn run(fd: OwnedFd, node: u32) -> Result<RgbaImage, String> {
    pw::init();
    let failed = |what: &'static str| move |e: pw::Error| format!("{what}: {e}");
    let main_loop = pw::main_loop::MainLoopRc::new(None).map_err(failed("main loop"))?;
    let context = pw::context::ContextRc::new(&main_loop, None).map_err(failed("context"))?;
    let core = context.connect_fd_rc(fd, None).map_err(failed("connect"))?;
    let stream = pw::stream::StreamBox::new(
        &core,
        "jatayu-screen",
        properties! {
            *pw::keys::MEDIA_TYPE => "Video",
            *pw::keys::MEDIA_CATEGORY => "Capture",
            *pw::keys::MEDIA_ROLE => "Screen",
        },
    )
    .map_err(failed("stream"))?;

    let got: Rc<RefCell<Option<RgbaImage>>> = Rc::default();
    let quit_on_state = main_loop.downgrade();
    let quit_on_frame = main_loop.downgrade();
    let listener = stream
        .add_local_listener_with_user_data(Grab {
            format: VideoInfoRaw::default(),
            got: got.clone(),
        })
        .state_changed(move |_, _, _, new| {
            if let StreamState::Error(e) = new {
                tracing::debug!(error = %e, "the capture stream failed");
                if let Some(m) = quit_on_state.upgrade() {
                    m.quit();
                }
            }
        })
        .param_changed(|_, grab, id, param| {
            let Some(param) = param else { return };
            if id != spa::param::ParamType::Format.as_raw() {
                return;
            }
            let is_raw_video = spa::param::format_utils::parse_format(param).is_ok_and(|(t, s)| {
                t == spa::param::format::MediaType::Video
                    && s == spa::param::format::MediaSubtype::Raw
            });
            if is_raw_video && grab.format.parse(param).is_err() {
                grab.format = VideoInfoRaw::default();
            }
        })
        .process(move |stream, grab| {
            if grab.got.borrow().is_some() {
                return;
            }
            let Some(mut buffer) = stream.dequeue_buffer() else { return };
            if let Some(image) = frame_of(&mut buffer, &grab.format) {
                *grab.got.borrow_mut() = Some(image);
                if let Some(m) = quit_on_frame.upgrade() {
                    m.quit();
                }
            }
        })
        .register()
        .map_err(failed("listener"))?;

    let params = params().ok_or("could not describe the format wanted")?;
    let (format_bytes, buffers_bytes) = (params.0, params.1);
    let mut pods = [
        Pod::from_bytes(&format_bytes).ok_or("bad format pod")?,
        Pod::from_bytes(&buffers_bytes).ok_or("bad buffers pod")?,
    ];
    stream
        .connect(
            spa::utils::Direction::Input,
            Some(node),
            StreamFlags::AUTOCONNECT | StreamFlags::MAP_BUFFERS,
            &mut pods,
        )
        .map_err(failed("connect stream"))?;

    let quit_on_time = main_loop.downgrade();
    let timer = main_loop.loop_().add_timer(move |_| {
        if let Some(m) = quit_on_time.upgrade() {
            m.quit();
        }
    });
    let _ = timer.update_timer(Some(WITHIN), None);
    main_loop.run();

    let _ = stream.disconnect();
    drop(listener);
    let picture = got.borrow_mut().take();
    picture.ok_or_else(|| "no frame came in time".to_string())
}

/// The first plane of `buffer` as a picture, when it is a whole, uncorrupted,
/// non-empty frame in memory this process can read.
fn frame_of(buffer: &mut pw::buffer::Buffer<'_>, format: &VideoInfoRaw) -> Option<RgbaImage> {
    let order = order_of(format.format())?;
    let size = format.size();
    let data = buffer.datas_mut().first_mut()?;
    if !matches!(data.type_(), DataType::MemPtr | DataType::MemFd) {
        return None;
    }
    // `Data::chunk` asserts on a null chunk; a stream that sends none is
    // skipped, not allowed to panic the thread.
    if data.as_raw().chunk.is_null() {
        return None;
    }
    let chunk = data.chunk();
    if chunk.flags().contains(spa::buffer::ChunkFlags::CORRUPTED) || chunk.size() == 0 {
        return None;
    }
    let offset = usize::try_from(chunk.offset()).ok()?;
    let length = usize::try_from(chunk.size()).ok()?;
    let width = size.width;
    let stride = match usize::try_from(chunk.stride()) {
        Ok(s) if s > 0 => s,
        _ => usize::try_from(width).ok()?.checked_mul(4)?,
    };
    let bytes = data.data()?;
    let end = offset.checked_add(length)?;
    let frame = bytes.get(offset..end)?;
    to_rgba(frame, width, size.height, stride, order)
}

/// The two parameters the stream is connected with, serialised: the raw
/// formats wanted, and the kinds of memory buffers may be in.
fn params() -> Option<(Vec<u8>, Vec<u8>)> {
    let format = spa::pod::object!(
        spa::utils::SpaTypes::ObjectParamFormat,
        spa::param::ParamType::EnumFormat,
        spa::pod::property!(
            spa::param::format::FormatProperties::MediaType,
            Id,
            spa::param::format::MediaType::Video
        ),
        spa::pod::property!(
            spa::param::format::FormatProperties::MediaSubtype,
            Id,
            spa::param::format::MediaSubtype::Raw
        ),
        spa::pod::property!(
            spa::param::format::FormatProperties::VideoFormat,
            Choice,
            Enum,
            Id,
            VideoFormat::BGRx,
            VideoFormat::BGRx,
            VideoFormat::BGRA,
            VideoFormat::RGBx,
            VideoFormat::RGBA,
        ),
        spa::pod::property!(
            spa::param::format::FormatProperties::VideoSize,
            Choice,
            Range,
            Rectangle,
            spa::utils::Rectangle { width: 1920, height: 1080 },
            spa::utils::Rectangle { width: 1, height: 1 },
            spa::utils::Rectangle { width: 16384, height: 16384 }
        ),
        spa::pod::property!(
            spa::param::format::FormatProperties::VideoFramerate,
            Choice,
            Range,
            Fraction,
            spa::utils::Fraction { num: 30, denom: 1 },
            spa::utils::Fraction { num: 0, denom: 1 },
            spa::utils::Fraction { num: 1000, denom: 1 }
        ),
    );
    let in_memory = (1i32 << DataType::MemPtr.as_raw()) | (1i32 << DataType::MemFd.as_raw());
    let buffers = Object {
        type_: spa::utils::SpaTypes::ObjectParamBuffers.as_raw(),
        id: spa::param::ParamType::Buffers.as_raw(),
        properties: vec![Property {
            key: PARAM_BUFFERS_DATA_TYPE,
            flags: PropertyFlags::empty(),
            value: Value::Int(in_memory),
        }],
    };
    let bytes = |object: Object| {
        spa::pod::serialize::PodSerializer::serialize(
            Cursor::new(Vec::new()),
            &Value::Object(object),
        )
        .ok()
        .map(|(cursor, _)| cursor.into_inner())
    };
    Some((bytes(format)?, bytes(buffers)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bgrx_becomes_rgba_and_stride_padding_is_skipped() {
        // Two pixels wide, two rows, rows 12 bytes apart (4 of padding).
        let data = [
            1, 2, 3, 0, 4, 5, 6, 0, 99, 99, 99, 99, //
            7, 8, 9, 0, 10, 11, 12, 0, 99, 99, 99, 99,
        ];
        let image = to_rgba(&data, 2, 2, 12, Order::Bgr).expect("a picture");
        assert_eq!(image.get_pixel(0, 0).0, [3, 2, 1, 255]);
        assert_eq!(image.get_pixel(1, 0).0, [6, 5, 4, 255]);
        assert_eq!(image.get_pixel(0, 1).0, [9, 8, 7, 255]);
        assert_eq!(image.get_pixel(1, 1).0, [12, 11, 10, 255]);
    }

    #[test]
    fn rgba_keeps_its_order_and_gets_an_opaque_alpha() {
        let data = [10, 20, 30, 0, 40, 50, 60, 7];
        let image = to_rgba(&data, 2, 1, 8, Order::Rgb).expect("a picture");
        assert_eq!(image.get_pixel(0, 0).0, [10, 20, 30, 255]);
        assert_eq!(image.get_pixel(1, 0).0, [40, 50, 60, 255]);
    }

    #[test]
    fn the_last_row_needs_no_padding() {
        let data = [0u8; 12 + 8];
        assert!(to_rgba(&data, 2, 2, 12, Order::Rgb).is_some());
    }

    #[test]
    fn a_short_buffer_is_nothing() {
        let data = [0u8; 12 + 7];
        assert!(to_rgba(&data, 2, 2, 12, Order::Rgb).is_none());
    }

    #[test]
    fn a_stride_narrower_than_the_row_or_an_empty_size_is_nothing() {
        let data = [0u8; 64];
        assert!(to_rgba(&data, 4, 1, 8, Order::Rgb).is_none());
        assert!(to_rgba(&data, 0, 4, 16, Order::Rgb).is_none());
        assert!(to_rgba(&data, 4, 0, 16, Order::Rgb).is_none());
    }

    #[test]
    fn absurd_sizes_do_not_overflow() {
        let data = [0u8; 16];
        assert!(to_rgba(&data, u32::MAX, u32::MAX, usize::MAX, Order::Rgb).is_none());
    }
}

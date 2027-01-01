//! Pictures made by a provider.

pub mod gemini;
pub mod openai;

use crate::error::{CommandError, CommandResult, codes};

/// A picture a hosted model sent as base64, as PNG bytes. Gemini and
/// OpenRouter's models answer in JPEG or WebP as they please, and everything
/// downstream expects PNG, so anything else readable is decoded and written
/// again. `host` names the sender in an error.
fn picture_from_base64(host: &str, b64: Option<&str>) -> CommandResult<Vec<u8>> {
    use base64::Engine;
    let unreadable =
        || CommandError::new(codes::UNREADABLE, format!("{host} did not send back a picture"));
    let raw = base64::engine::general_purpose::STANDARD
        .decode(b64.ok_or_else(unreadable)?.trim())
        .map_err(|_| unreadable())?;
    if raw.is_empty() {
        return Err(unreadable());
    }
    if raw.starts_with(b"\x89PNG") {
        return Ok(raw);
    }
    let decoded = image::load_from_memory(&raw).map_err(|_| unreadable())?;
    let mut png = std::io::Cursor::new(Vec::new());
    decoded.write_to(&mut png, image::ImageFormat::Png).map_err(|_| unreadable())?;
    Ok(png.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;

    #[test]
    fn a_picture_in_another_format_becomes_a_png() {
        let mut jpeg = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(2, 2).write_to(&mut jpeg, image::ImageFormat::Jpeg).unwrap();
        let b64 = base64::engine::general_purpose::STANDARD.encode(jpeg.into_inner());
        let png = picture_from_base64("h", Some(&b64)).unwrap();
        assert!(png.starts_with(b"\x89PNG"));
        assert!(picture_from_base64("h", Some("AAAA")).is_err());
        assert!(picture_from_base64("h", None).is_err());
    }
}

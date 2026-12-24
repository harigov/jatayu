//! Windows shows a badge only as an overlay icon on the taskbar button, so
//! the number is drawn here into a small image.

/// The side of the overlay image, in pixels. Windows shows an overlay at 16
/// logical pixels; drawing at twice that keeps it sharp on a high-density
/// screen, and the glyphs below are bold enough to survive being halved.
pub(super) const OVERLAY_SIZE: u32 = 32;

/// `--accent` from Paper in `ui/src/styles/themes.css`, the app bar badge's own
/// colour, so the taskbar's badge is the same as the one inside the window.
const BADGE_RGB: [u8; 3] = [0x2b, 0x45, 0x96];

/// The text an overlay carries: the count up to nine, then "9+" -- the app
/// bar's own rule (`AppBar.svelte`), and all a 16-pixel disc has room for.
pub(super) fn label(count: u64) -> Option<String> {
    match count {
        0 => None,
        1..=9 => Some(count.to_string()),
        _ => Some("9+".into()),
    }
}

/// Digits and "+" on a 3x5 grid, one row per byte, leftmost pixel in the
/// highest of the three bits. Drawn at a whole multiple of a pixel, so every
/// stroke stays a solid square however far it is scaled.
fn glyph(c: char) -> Option<[u8; 5]> {
    Some(match c {
        '0' => [0b111, 0b101, 0b101, 0b101, 0b111],
        '1' => [0b010, 0b110, 0b010, 0b010, 0b111],
        '2' => [0b111, 0b001, 0b111, 0b100, 0b111],
        '3' => [0b111, 0b001, 0b111, 0b001, 0b111],
        '4' => [0b101, 0b101, 0b111, 0b001, 0b001],
        '5' => [0b111, 0b100, 0b111, 0b001, 0b111],
        '6' => [0b111, 0b100, 0b111, 0b101, 0b111],
        '7' => [0b111, 0b001, 0b001, 0b001, 0b001],
        '8' => [0b111, 0b101, 0b111, 0b101, 0b111],
        '9' => [0b111, 0b101, 0b111, 0b001, 0b111],
        '+' => [0b000, 0b010, 0b111, 0b010, 0b000],
        _ => return None,
    })
}

/// `text` in white on an accent-coloured disc, as [`OVERLAY_SIZE`]-square
/// straight (not premultiplied) RGBA -- what `tauri::image::Image` takes.
pub(super) fn overlay_rgba(text: &str) -> Vec<u8> {
    let size = OVERLAY_SIZE as usize;
    let mut px = vec![0u8; size * size * 4];

    // The disc, its edge anti-aliased by how much of each pixel it covers.
    let radius = OVERLAY_SIZE as f32 / 2.0;
    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 + 0.5 - radius;
            let dy = y as f32 + 0.5 - radius;
            let cover = (radius - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0);
            let i = (y * size + x) * 4;
            px[i..i + 3].copy_from_slice(&BADGE_RGB);
            px[i + 3] = (cover * 255.0).round() as u8;
        }
    }

    // The text, centred. Larger for one character than for two, which have
    // to share the disc; one font pixel of space between characters.
    let glyphs: Vec<[u8; 5]> = text.chars().filter_map(glyph).collect();
    let scale = if glyphs.len() > 1 { 3 } else { 4 };
    let advance = 4 * scale;
    let width = (glyphs.len() * advance).saturating_sub(scale);
    let left = size.saturating_sub(width) / 2;
    let top = size.saturating_sub(5 * scale) / 2;
    for (n, rows) in glyphs.iter().enumerate() {
        for (row, bits) in rows.iter().enumerate() {
            for col in (0..3).filter(|col| bits & (0b100 >> col) != 0) {
                let x0 = left + n * advance + col * scale;
                let y0 = top + row * scale;
                for y in y0..(y0 + scale).min(size) {
                    for x in x0..(x0 + scale).min(size) {
                        let i = (y * size + x) * 4;
                        px[i..i + 4].copy_from_slice(&[255, 255, 255, 255]);
                    }
                }
            }
        }
    }
    px
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_label_stops_at_nine_like_the_app_bar() {
        assert_eq!(label(0), None);
        assert_eq!(label(1).as_deref(), Some("1"));
        assert_eq!(label(9).as_deref(), Some("9"));
        assert_eq!(label(10).as_deref(), Some("9+"));
        assert_eq!(label(u64::MAX).as_deref(), Some("9+"));
    }

    fn alpha(px: &[u8], x: usize, y: usize) -> u8 {
        px[(y * OVERLAY_SIZE as usize + x) * 4 + 3]
    }

    fn white(px: &[u8]) -> Vec<(usize, usize)> {
        let size = OVERLAY_SIZE as usize;
        (0..size * size)
            .filter(|i| px[i * 4..i * 4 + 4] == [255, 255, 255, 255])
            .map(|i| (i % size, i / size))
            .collect()
    }

    #[test]
    fn the_overlay_is_a_disc_in_a_transparent_square() {
        let px = overlay_rgba("1");
        let size = OVERLAY_SIZE as usize;
        assert_eq!(px.len(), size * size * 4);
        assert_eq!(alpha(&px, 0, 0), 0);
        assert_eq!(alpha(&px, size - 1, size - 1), 0);
        assert_eq!(alpha(&px, size / 2, size / 2), 255);
    }

    #[test]
    fn a_single_digit_is_drawn_at_four_times_its_grid() {
        // "1" has eight pixels set on its 3x5 grid, each drawn 4x4.
        assert_eq!(white(&overlay_rgba("1")).len(), 8 * 16);
    }

    #[test]
    fn two_characters_stay_inside_the_disc() {
        let radius = OVERLAY_SIZE as f32 / 2.0;
        let drawn = white(&overlay_rgba("9+"));
        // "9" has twelve pixels set and "+" five, each drawn 3x3.
        assert_eq!(drawn.len(), (12 + 5) * 9);
        for (x, y) in drawn {
            let (dx, dy) = (x as f32 + 0.5 - radius, y as f32 + 0.5 - radius);
            assert!((dx * dx + dy * dy).sqrt() < radius - 1.0, "({x}, {y}) spills off the disc");
        }
    }
}

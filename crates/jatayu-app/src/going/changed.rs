//! Reading only what has changed in a window since it was last read.
//!
//! On the way to a place a window is read again and again, to see whether what
//! was waited for is there yet, and most of it is as it was. Reading all of it
//! takes a second or so; reading the part that changed takes a tenth of that.

use image::{RgbImage, imageops};
use jatayu_models::reading::Line;

/// A window as it was last read, in its picture's pixels.
pub(super) struct Read {
    pub picture: RgbImage,
    pub lines: Vec<Line>,
}

/// A part of a picture: left, top, and just past the right and the bottom.
type Part = (u32, u32, u32, u32);

/// Pixels are compared in squares of this many.
const TILE: u32 = 16;

/// How different a pixel has to be, over its three colours, to have changed.
/// A cast of the screen is not the same twice to the last bit.
const DIFFERENT: u32 = 40;

/// How far round what changed a line of it can begin or end: text that grew
/// is one line with what was there.
const ROUND: (u32, u32) = (24, 6);

/// The most of a picture worth reading apart from the rest of it.
const MOST: f64 = 0.6;

/// Read `picture`, going by `before` for what has not changed. `read` reads a
/// whole picture.
pub(super) fn read_again<E>(
    before: Option<&Read>,
    picture: RgbImage,
    read: impl Fn(&RgbImage) -> Result<Vec<Line>, E>,
) -> Result<Read, E> {
    let whole = |picture: RgbImage| Ok(Read { lines: read(&picture)?, picture });
    let Some(before) = before.filter(|b| b.picture.dimensions() == picture.dimensions()) else {
        return whole(picture);
    };
    let Some(part) = changed(&before.picture, &picture) else {
        return Ok(Read { picture, lines: before.lines.clone() });
    };
    let part = with_its_lines(part, &before.lines, picture.dimensions());
    let (left, top, right, bottom) = part;
    let (wide, tall) = (right - left, bottom - top);
    let all = f64::from(picture.width()) * f64::from(picture.height());
    if f64::from(wide) * f64::from(tall) > all * MOST {
        return whole(picture);
    }
    let anew = read(&imageops::crop_imm(&picture, left, top, wide, tall).to_image())?;
    let mut lines: Vec<Line> =
        before.lines.iter().filter(|line| !touches(line, part)).cloned().collect();
    lines.extend(anew.into_iter().map(|line| Line {
        x: line.x + left as f32,
        y: line.y + top as f32,
        ..line
    }));
    lines.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
    Ok(Read { picture, lines })
}

/// The smallest part of the picture that everything which changed is in.
fn changed(before: &RgbImage, now: &RgbImage) -> Option<Part> {
    let (width, height) = now.dimensions();
    let row = width as usize * 3;
    let mut part: Option<Part> = None;
    for (y, (a, b)) in
        before.as_raw().chunks_exact(row).zip(now.as_raw().chunks_exact(row)).enumerate()
    {
        if a == b {
            continue;
        }
        let y = y as u32;
        for (x, (a, b)) in a.as_chunks::<3>().0.iter().zip(b.as_chunks::<3>().0).enumerate() {
            let apart: u32 = a.iter().zip(b).map(|(a, b)| u32::from(a.abs_diff(*b))).sum();
            if apart > DIFFERENT {
                let (x, y) = (x as u32 / TILE * TILE, y / TILE * TILE);
                let (left, top, right, bottom) = part.unwrap_or((x, y, 0, 0));
                part = Some((
                    left.min(x),
                    top.min(y),
                    right.max((x + TILE).min(width)),
                    bottom.max((y + TILE).min(height)),
                ));
            }
        }
    }
    part
}

/// `part` with a little round it, and all of each of `lines` it is over.
fn with_its_lines(part: Part, lines: &[Line], (width, height): (u32, u32)) -> Part {
    let (round_x, round_y) = ROUND;
    let (left, top, right, bottom) = part;
    let mut part = (
        left.saturating_sub(round_x),
        top.saturating_sub(round_y),
        (right + round_x).min(width),
        (bottom + round_y).min(height),
    );
    loop {
        let before = part;
        for line in lines.iter().filter(|line| touches(line, before)) {
            let end = |from: f32, long: f32, most: u32| ((from + long).ceil() as u32 + 2).min(most);
            part = (
                part.0.min((line.x.max(2.0) - 2.0) as u32),
                part.1.min((line.y.max(2.0) - 2.0) as u32),
                part.2.max(end(line.x, line.width, width)),
                part.3.max(end(line.y, line.height, height)),
            );
        }
        if part == before {
            return part;
        }
    }
}

fn touches(line: &Line, (left, top, right, bottom): Part) -> bool {
    line.x < right as f32
        && line.x + line.width > left as f32
        && line.y < bottom as f32
        && line.y + line.height > top as f32
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use image::Rgb;

    use super::*;

    fn line(text: &str, x: f32, y: f32, width: f32) -> Line {
        Line { text: text.into(), x, y, width, height: 14.0 }
    }

    fn blank() -> RgbImage {
        RgbImage::from_pixel(800, 600, Rgb([20, 20, 20]))
    }

    fn marked(at: (u32, u32), size: (u32, u32)) -> RgbImage {
        let mut picture = blank();
        for y in at.1..at.1 + size.1 {
            for x in at.0..at.0 + size.0 {
                picture.put_pixel(x, y, Rgb([240, 240, 240]));
            }
        }
        picture
    }

    #[test]
    fn what_has_not_changed_is_not_read_again() {
        let before = Read { picture: blank(), lines: vec![line("Inbox", 10.0, 10.0, 50.0)] };
        let mut almost = blank();
        almost.put_pixel(300, 300, Rgb([24, 22, 19]));
        let now = read_again::<()>(Some(&before), almost, |_| panic!("read")).unwrap();
        assert_eq!(now.lines, before.lines);
    }

    #[test]
    fn only_the_part_that_changed_is_read_with_the_whole_of_its_lines() {
        let lines = vec![line("Inbox", 10.0, 10.0, 50.0), line("Nick", 300.0, 200.0, 40.0)];
        let before = Read { picture: blank(), lines };
        let size = RefCell::new((0, 0));
        let now = read_again::<()>(Some(&before), marked((345, 202), (60, 10)), |part| {
            *size.borrow_mut() = part.dimensions();
            Ok(vec![line("Nick Alvarez", 4.0, 4.0, 110.0)])
        })
        .unwrap();
        let (wide, tall) = size.into_inner();
        assert!((110..260).contains(&wide) && tall < 60, "{wide}x{tall}");
        let texts: Vec<&str> = now.lines.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(texts, ["Inbox", "Nick Alvarez"]);
        let nick = &now.lines[1];
        assert!((290.0..310.0).contains(&nick.x) && (190.0..206.0).contains(&nick.y), "{nick:?}");
    }

    #[test]
    fn a_window_that_is_another_size_or_mostly_new_is_read_whole() {
        let before = Read { picture: blank(), lines: vec![line("Old", 10.0, 10.0, 50.0)] };
        let anew = |picture: RgbImage| {
            let size = picture.dimensions();
            read_again::<()>(Some(&before), picture, |whole| {
                assert_eq!(whole.dimensions(), size);
                Ok(Vec::new())
            })
            .unwrap()
        };
        assert!(anew(RgbImage::new(400, 300)).lines.is_empty());
        assert!(anew(marked((50, 20), (700, 560))).lines.is_empty());
    }
}

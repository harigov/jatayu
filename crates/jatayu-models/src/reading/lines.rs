//! Where the writing is, and what it says: the two models' inputs and outputs.
//!
//! The numbers are the publisher's own, from the `inference.yml` beside each
//! model.

use image::{RgbImage, imageops};
use rten::Model;
use rten_tensor::NdTensor;
use rten_tensor::prelude::*;

type Failed = Box<dyn std::error::Error + Send + Sync>;

/// How sure the first model is that a pixel is writing, for it to count; how
/// sure it is of a whole patch of them; and how far a patch is grown to hold
/// the letters, which it marks the middle of.
const PIXEL: f32 = 0.2;
const PATCH: f32 = 0.4;
const GROWN: f32 = 1.4;

/// The fewest pixels that can be a word.
const SMALLEST: usize = 12;

/// The height every line is read at, and how many are read together.
const TALL: u32 = 48;
const TOGETHER: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Patch {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// `picture`'s colours as a model takes them, blue first, each less `mean` and
/// over `spread`, in a frame `wide` across.
fn planes(picture: &RgbImage, wide: usize, mean: [f32; 3], spread: [f32; 3]) -> Vec<f32> {
    let tall = picture.height() as usize;
    let mut out = vec![0.0; 3 * wide * tall];
    for (x, y, pixel) in picture.enumerate_pixels() {
        for plane in 0..3 {
            out[(plane * tall + y as usize) * wide + x as usize] =
                (f32::from(pixel.0[2 - plane]) / 255.0 - mean[plane]) / spread[plane];
        }
    }
    out
}

/// The patches of `picture` with writing in them.
pub(super) fn find(model: &Model, picture: &RgbImage) -> Result<Vec<Patch>, Failed> {
    // The model halves the picture five times.
    let side = |pixels: u32| (pixels.div_ceil(32) * 32).max(32);
    let (wide, tall) = (side(picture.width()), side(picture.height()));
    let sized;
    let picture_in = if (wide, tall) == picture.dimensions() {
        picture
    } else {
        sized = imageops::resize(picture, wide, tall, imageops::FilterType::Triangle);
        &sized
    };
    let planes = planes(picture_in, wide as usize, [0.485, 0.456, 0.406], [0.229, 0.224, 0.225]);
    let input = NdTensor::from_data([1, 3, tall as usize, wide as usize], planes);
    let output: NdTensor<f32, 4> = model.run_one(input.view().into(), None)?.try_into()?;
    Ok(patches(&output.to_vec(), wide as usize, tall as usize, picture.dimensions()))
}

/// Joins what the model marked in a map `wide` by `tall` into patches, in the
/// pixels of a picture of `size`.
fn patches(map: &[f32], wide: usize, tall: usize, size: (u32, u32)) -> Vec<Patch> {
    let across = size.0 as f32 / wide as f32;
    let down = size.1 as f32 / tall as f32;
    let mut seen = vec![false; map.len()];
    let mut left_to_do = Vec::new();
    let mut found = Vec::new();
    for start in 0..map.len() {
        if seen[start] || map[start] <= PIXEL {
            continue;
        }
        seen[start] = true;
        left_to_do.push(start);
        let (mut left, mut right, mut top, mut bottom) = (wide, 0, tall, 0);
        let (mut sure, mut pixels) = (0.0, 0);
        while let Some(at) = left_to_do.pop() {
            let (x, y) = (at % wide, at / wide);
            (left, right) = (left.min(x), right.max(x));
            (top, bottom) = (top.min(y), bottom.max(y));
            sure += map[at];
            pixels += 1;
            let beside = [
                (x > 0).then(|| at - 1),
                (x + 1 < wide).then_some(at + 1),
                (y > 0).then(|| at - wide),
                (y + 1 < tall).then_some(at + wide),
            ];
            for next in beside.into_iter().flatten() {
                if !seen[next] && map[next] > PIXEL {
                    seen[next] = true;
                    left_to_do.push(next);
                }
            }
        }
        if pixels < SMALLEST || sure / (pixels as f32) < PATCH {
            continue;
        }
        let (width, height) = ((right - left + 1) as f32, (bottom - top + 1) as f32);
        let grown = width * height * GROWN / (2.0 * (width + height));
        let x = ((left as f32 - grown) * across).max(0.0);
        let y = ((top as f32 - grown) * down).max(0.0);
        let to_x = ((right as f32 + 1.0 + grown) * across).min(size.0 as f32);
        let to_y = ((bottom as f32 + 1.0 + grown) * down).min(size.1 as f32);
        let patch =
            Patch { x: x as u32, y: y as u32, width: (to_x - x) as u32, height: (to_y - y) as u32 };
        if patch.width > 0 && patch.height > 0 {
            found.push(patch);
        }
    }
    found
}

/// What each of `patches` says.
pub(super) fn read(
    model: &Model,
    letters: &[String],
    picture: &RgbImage,
    patches: &[Patch],
) -> Result<Vec<String>, Failed> {
    let width = |p: &Patch| ((p.width as f32 * TALL as f32 / p.height as f32).ceil() as u32).max(1);
    // Lines of a length together, so that little is read of nothing.
    let mut order: Vec<usize> = (0..patches.len()).collect();
    order.sort_by_key(|i| width(&patches[*i]));
    let mut said = vec![String::new(); patches.len()];
    for batch in order.chunks(TOGETHER) {
        let widest = batch.iter().map(|i| width(&patches[*i])).max().unwrap_or(TALL);
        let wide = widest.max(TALL).next_multiple_of(8) as usize;
        let mut data = Vec::with_capacity(batch.len() * 3 * wide * TALL as usize);
        for patch in batch.iter().map(|i| &patches[*i]) {
            let line = imageops::crop_imm(picture, patch.x, patch.y, patch.width, patch.height);
            let line = imageops::resize(
                &line.to_image(),
                width(patch),
                TALL,
                imageops::FilterType::Triangle,
            );
            data.extend(planes(&line, wide, [0.5; 3], [0.5; 3]));
        }
        let input = NdTensor::from_data([batch.len(), 3, TALL as usize, wide], data);
        let output: NdTensor<f32, 3> = model.run_one(input.view().into(), None)?.try_into()?;
        let [_, steps, classes] = output.shape();
        let scores = output.to_vec();
        for (patch, line) in batch.iter().zip(scores.chunks(steps * classes)) {
            said[*patch] = spelled(line.chunks(classes).map(likeliest), letters);
        }
    }
    Ok(said)
}

/// Which of `scores` is the highest.
fn likeliest(scores: &[f32]) -> usize {
    let highest = scores.iter().copied().fold(f32::MIN, f32::max);
    scores.iter().position(|score| *score == highest).unwrap_or(0)
}

/// The model says a letter for each narrow slice of a line: the same again
/// while it goes on, and 0 between two. Past the last letter it knows is a
/// space.
fn spelled(slices: impl Iterator<Item = usize>, letters: &[String]) -> String {
    let mut said = String::new();
    let mut last = 0;
    for slice in slices {
        if slice != 0 && slice != last {
            said.push_str(letters.get(slice - 1).map_or(" ", String::as_str));
        }
        last = slice;
    }
    said.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The letters the second model knows, in its order, from its
/// `inference.yml`: a list under `character_dict:`, one to a line, some of
/// them quoted.
pub(super) fn letters(yml: &str) -> Vec<String> {
    yml.lines()
        .skip_while(|line| line.trim() != "character_dict:")
        .skip(1)
        .map_while(|line| line.trim_start_matches(' ').strip_prefix("- "))
        .map(|letter| match letter.strip_prefix('\'').and_then(|l| l.strip_suffix('\'')) {
            Some(quoted) => quoted.replace("''", "'"),
            None => letter.to_string(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_letters_are_read_out_of_the_models_own_description() {
        let yml = "PostProcess:\n  name: CTCLabelDecode\n  character_dict:\n  - '!'\n  - '\"'\n  \
                   - ''''\n  - $\n  - \\\n  - 中\nOther:\n  - x\n";
        assert_eq!(letters(yml), ["!", "\"", "'", "$", "\\", "中"]);
        assert!(letters("nothing: here").is_empty());
    }

    #[test]
    fn a_line_is_spelled_from_its_slices() {
        let letters: Vec<String> = ["a", "b"].map(String::from).into();
        assert_eq!(spelled([0, 1, 1, 0, 1, 2, 2].into_iter(), &letters), "aab");
        assert_eq!(spelled([1, 3, 3, 0, 3, 2].into_iter(), &letters), "a b", "one space is enough");
        assert_eq!(spelled([0, 0].into_iter(), &letters), "");
    }

    #[test]
    fn what_was_marked_becomes_patches_in_the_pictures_own_pixels() {
        // Two words on a map half the picture's size, and a speck.
        let (wide, tall) = (64, 32);
        let mut map = vec![0.0; wide * tall];
        for y in 10..14 {
            for x in (4..20).chain(40..60) {
                map[y * wide + x] = 0.9;
            }
        }
        map[2 * wide + 2] = 0.9;
        let found = patches(&map, wide, tall, (128, 64));
        assert_eq!(found.len(), 2);
        assert!(found[0].x < 8 && found[0].x + found[0].width > 40, "{:?}", found[0]);
        assert!(found[0].y < 20 && found[0].y + found[0].height > 28, "{:?}", found[0]);
        assert!(found[1].x + found[1].width <= 128);
        assert!(patches(&[], 0, 0, (0, 0)).is_empty());
    }
}

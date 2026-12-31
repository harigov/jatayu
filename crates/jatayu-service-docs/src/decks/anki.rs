//! An Anki package, `.apkg` or `.colpkg`: a zip with a collection and its
//! media in it.
//!
//! The newest packages hold `collection.anki21b`, compressed with zstd, and a
//! `media` list in protobuf, with every file compressed too. Older ones hold
//! `collection.anki21` or only `collection.anki2`, and a list in JSON. A new
//! package also holds an old collection with one card that says to update
//! Anki, so the newest there is is the one read. The `meta` member says the
//! version, which the names already do.
//!
//! The zip is somebody else's: every member is read up to a cap, the size it
//! declares is not believed, and no name in it is ever a path.

use std::collections::{BTreeSet, HashMap};
use std::io::{Cursor, Read};

use ruzstd::decoding::StreamingDecoder;
use unicode_normalization::UnicodeNormalization;
use zip::ZipArchive;

use super::collection::{into_decks, is_blank, leave_out};
use super::{Deck, LeftOutKind, Limits};
use crate::formats::{ParseError, guarded};

/// The newest layout's collection.
const PACKED: &str = "collection.anki21b";
/// A language deck of ten thousand cards, each with a picture and three
/// recordings, has forty thousand files.
const MAX_ENTRIES: usize = 100_000;
/// The most the list of media may come to.
const MAP_CAP: u64 = 16 * 1024 * 1024;
/// A member bigger than this that unpacks to more than `MAX_RATIO` times its
/// weight is a bomb.
const RATIO_FLOOR: u64 = 1024 * 1024;
const MAX_RATIO: u64 = 500;

const NOT_A_DECK: &str = "This is not an Anki deck. Choose a file that ends in .apkg or .colpkg.";
const DAMAGED: &str = "This deck is damaged. In Anki, export it again and bring in the new file.";
const TOO_BIG: &str = "This deck is too large to be brought in here. In Anki, export a part of it.";
const TOO_MANY: &str =
    "This deck has too many files to be brought in at once. In Anki, export a part of it.";

type Package<'a> = ZipArchive<Cursor<&'a [u8]>>;

/// Read the newest collection in the package `bytes` into a deck.
pub(super) fn read(bytes: &[u8], limits: Limits) -> Result<Deck, ParseError> {
    let collection = guarded(|| collection(bytes, limits.collection))?;
    let mut deck = match crate::worker::deck(&collection) {
        Some(answer) => answer?,
        None => super::read_collection(&collection)?,
    };
    drop(collection);
    let media = Media::open(bytes, limits)?;
    without_missing(&mut deck, &media);
    Ok(deck)
}

fn collection(bytes: &[u8], cap: u64) -> Result<Vec<u8>, ParseError> {
    let mut zip = open(bytes)?;
    for name in [PACKED, "collection.anki21", "collection.anki2"] {
        let Some(at) = zip.index_for_name(name) else { continue };
        let data = member(&mut zip, at, cap)?;
        return if name == PACKED { unzstd(&data, cap) } else { Ok(data) };
    }
    Err(ParseError(NOT_A_DECK.into()))
}

fn open(bytes: &[u8]) -> Result<Package<'_>, ParseError> {
    let zip = ZipArchive::new(Cursor::new(bytes)).map_err(|_| ParseError(NOT_A_DECK.into()))?;
    if zip.len() > MAX_ENTRIES {
        return Err(ParseError(TOO_MANY.into()));
    }
    Ok(zip)
}

/// The member at `at`, unpacked, if it is no more than `cap`.
fn member(zip: &mut Package<'_>, at: usize, cap: u64) -> Result<Vec<u8>, ParseError> {
    let file = zip.by_index(at).map_err(|_| ParseError(DAMAGED.into()))?;
    let size = file.size();
    if size > cap || size > RATIO_FLOOR && size / file.compressed_size().max(1) > MAX_RATIO {
        return Err(ParseError(TOO_BIG.into()));
    }
    capped(file, cap)
}

/// Everything `from` gives, stopping a byte past `cap`: what a file says its
/// size is, is not believed.
fn capped(from: impl Read, cap: u64) -> Result<Vec<u8>, ParseError> {
    let mut out = Vec::new();
    from.take(cap + 1).read_to_end(&mut out).map_err(|_| ParseError(DAMAGED.into()))?;
    if out.len() as u64 > cap {
        return Err(ParseError(TOO_BIG.into()));
    }
    Ok(out)
}

fn unzstd(data: &[u8], cap: u64) -> Result<Vec<u8>, ParseError> {
    let decoder = StreamingDecoder::new(data).map_err(|_| ParseError(DAMAGED.into()))?;
    capped(decoder, cap)
}

// ---- protobuf -----------------------------------------------------------

/// A protobuf field's value, of the two kinds read here.
pub(super) enum Field<'a> {
    Number(u64),
    Bytes(&'a [u8]),
}

fn varint(data: &mut &[u8]) -> Option<u64> {
    let mut value = 0;
    for shift in (0..64).step_by(7) {
        let (&byte, rest) = data.split_first()?;
        *data = rest;
        value |= u64::from(byte & 0x7f) << shift;
        if byte < 0x80 {
            return Some(value);
        }
    }
    None
}

/// The fields of a protobuf message, by number: the little of the format that
/// Anki's few messages need. Other kinds of field are passed over, and reading
/// stops at anything that does not add up.
pub(super) fn protobuf(mut data: &[u8]) -> impl Iterator<Item = (u64, Field<'_>)> {
    std::iter::from_fn(move || {
        loop {
            let key = varint(&mut data)?;
            let skip = match key & 7 {
                0 => return Some((key >> 3, Field::Number(varint(&mut data)?))),
                2 => {
                    let length = usize::try_from(varint(&mut data)?).ok()?;
                    let (bytes, rest) = data.split_at_checked(length)?;
                    data = rest;
                    return Some((key >> 3, Field::Bytes(bytes)));
                }
                1 => 8,
                5 => 4,
                _ => return None,
            };
            data = data.get(skip..)?;
        }
    })
}

// ---- media --------------------------------------------------------------

fn nfc(name: &str) -> String {
    name.nfc().collect()
}

/// A file the list of media names: its name, the member of the zip that holds
/// it, and its size when the list says.
struct Listed {
    name: String,
    member: String,
    size: Option<u64>,
}

/// The newest list: the i-th entry is the member named "i".
fn packed_list(map: &[u8]) -> Vec<Listed> {
    protobuf(map)
        .filter_map(|field| match field {
            (1, Field::Bytes(entry)) => Some(entry),
            _ => None,
        })
        .take(MAX_ENTRIES)
        .enumerate()
        .map(|(at, entry)| {
            let mut listed = Listed { name: String::new(), member: at.to_string(), size: Some(0) };
            for field in protobuf(entry) {
                match field {
                    (1, Field::Bytes(name)) => {
                        listed.name = String::from_utf8_lossy(name).into_owned();
                    }
                    (2, Field::Number(size)) => listed.size = Some(size),
                    (255, Field::Number(member)) => listed.member = member.to_string(),
                    _ => {}
                }
            }
            listed
        })
        .collect()
}

fn json_list(map: &[u8]) -> Result<Vec<Listed>, ParseError> {
    let map: HashMap<String, String> =
        serde_json::from_slice(map).map_err(|_| ParseError(DAMAGED.into()))?;
    Ok(map.into_iter().map(|(member, name)| Listed { name, member, size: None }).collect())
}

/// The media of a package, taken out of it one at a time.
pub struct Media<'a> {
    zip: Package<'a>,
    /// Each file's name, in one Unicode form, with its member and its size.
    files: HashMap<String, (usize, u64)>,
    /// Each file is compressed with zstd, as the newest packages have them.
    packed: bool,
    cap: u64,
}

impl<'a> Media<'a> {
    /// The media of the package `bytes`. A file with none has no media.
    pub fn open(bytes: &'a [u8], limits: Limits) -> Result<Self, ParseError> {
        guarded(|| {
            let mut zip = open(bytes)?;
            let packed = zip.index_for_name(PACKED).is_some();
            let listed = match zip.index_for_name("media") {
                None => Vec::new(),
                Some(at) => {
                    let map = member(&mut zip, at, MAP_CAP)?;
                    if packed { packed_list(&unzstd(&map, MAP_CAP)?) } else { json_list(&map)? }
                }
            };
            let mut files = HashMap::new();
            for Listed { name, member, size } in listed {
                let Some(at) = zip.index_for_name(&member) else { continue };
                let size = match size {
                    Some(size) => size,
                    None => zip.by_index_raw(at).map_or(0, |file| file.size()),
                };
                files.entry(nfc(&name)).or_insert((at, size));
            }
            Ok(Self { zip, files, packed, cap: limits.media })
        })
    }

    /// How large the file `name` says it is, when the package has it.
    pub fn size(&self, name: &str) -> Option<u64> {
        self.files.get(&nfc(name)).map(|&(_, size)| size)
    }

    /// The file `name`. None when the package has no such file, or has one
    /// that is damaged or too large.
    pub fn read(&mut self, name: &str) -> Option<Vec<u8>> {
        let &(at, _) = self.files.get(&nfc(name))?;
        guarded(|| {
            let data = member(&mut self.zip, at, self.cap)?;
            if self.packed { unzstd(&data, self.cap) } else { Ok(data) }
        })
        .ok()
    }
}

/// Take off the cards what the package names and does not hold. A card left
/// with an empty side goes too.
fn without_missing(deck: &mut Deck, media: &Media<'_>) {
    let mut missing = BTreeSet::new();
    for card in &mut deck.cards {
        for side in [&mut card.front, &mut card.back] {
            side.media.retain(|medium| {
                let there = media.size(&medium.name).is_some();
                if !there {
                    missing.insert(medium.name.clone());
                }
                there
            });
        }
    }
    if missing.is_empty() {
        return;
    }
    let cards = std::mem::take(&mut deck.cards);
    let all = cards.len();
    let kept: Vec<_> = cards
        .into_iter()
        .filter(|card| !is_blank(card))
        .map(|card| {
            let name = deck.decks.get(card.deck as usize).map(|d| d.name.clone());
            (name.unwrap_or_default(), card)
        })
        .collect();
    let blank = all - kept.len();
    into_decks(deck, kept);
    leave_out(deck, LeftOutKind::MissingMedia, missing.len());
    leave_out(deck, LeftOutKind::Blank, blank);
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use zip::write::SimpleFileOptions;

    use super::super::COMPUTER;
    use super::*;

    fn zipped(parts: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        let mut zip = zip::ZipWriter::new(&mut out);
        for (name, content) in parts {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(content).unwrap();
        }
        zip.finish().unwrap();
        out.into_inner()
    }

    /// A zstd frame of `blocks` runs of 128 KB of zeros: a few bytes each.
    fn runs(blocks: u32) -> Vec<u8> {
        let mut frame = vec![0x28, 0xb5, 0x2f, 0xfd, 0x00, 0x38];
        for block in 0..blocks {
            let header = u32::from(block + 1 == blocks) | 1 << 1 | (128 * 1024) << 3;
            frame.extend_from_slice(&header.to_le_bytes()[..3]);
            frame.push(0);
        }
        frame
    }

    #[test]
    fn a_protobuf_message_gives_its_fields_and_passes_over_others() {
        // 1: varint 3; 2: "hi"; a fixed32 and a fixed64; 255: varint 300.
        let data = [
            0x08, 3, 0x12, 2, b'h', b'i', 0x1d, 0, 0, 0, 0, 0x21, 0, 0, 0, 0, 0, 0, 0, 0, 0xf8,
            0x0f, 0xac, 0x02,
        ];
        let read: Vec<String> = protobuf(&data)
            .map(|(number, field)| match field {
                Field::Number(n) => format!("{number}={n}"),
                Field::Bytes(b) => format!("{number}={}", String::from_utf8_lossy(b)),
            })
            .collect();
        assert_eq!(read, ["1=3", "2=hi", "255=300"]);
        for broken in [&[0x12, 200, 1][..], &[0x08], &[0xff; 20], &[0x0b]] {
            assert_eq!(protobuf(broken).count(), 0);
        }
    }

    #[test]
    fn what_unpacks_past_its_cap_is_refused() {
        assert_eq!(unzstd(&runs(2), 1 << 20).unwrap().len(), 256 * 1024);
        assert_eq!(unzstd(&runs(64), 1 << 20).unwrap_err().0, TOO_BIG);
        let limits = Limits { collection: 1000, ..COMPUTER };
        for bytes in [zipped(&[("collection.anki2", &[0; 2000])]), zipped(&[(PACKED, &runs(1))])] {
            assert_eq!(read(&bytes, limits).unwrap_err().0, TOO_BIG);
        }
        let bomb = zipped(&[("collection.anki2", &vec![0; 8 << 20])]);
        assert_eq!(read(&bomb, COMPUTER).unwrap_err().0, TOO_BIG);
    }

    /// A block of four sequences, each repeating the byte before it 65,539
    /// times: more than the 128 KB a block may come to. A decoder that does not
    /// hold it to that fills the memory before any cap here is looked at.
    #[test]
    fn a_block_that_unpacks_past_what_a_block_may_is_refused() {
        let block = [
            &[0b0100_1101, 0, 0, b'a'][..], // the literals: one byte, four times
            &[4, 0b0101_0100, 1, 0, 52],    // four sequences, one code for each part
            &[0; 8],
            &[1],
        ]
        .concat();
        let size = u8::try_from(block.len()).unwrap();
        let frame = [&[0x28, 0xB5, 0x2F, 0xFD, 0, 0x50, 0b101 | size << 3, 0, 0][..], &block];
        assert_eq!(unzstd(&frame.concat(), 1 << 20).unwrap_err().0, DAMAGED);
    }

    #[test]
    fn a_zip_with_no_collection_is_not_a_deck() {
        let bytes = zipped(&[("word/document.xml", b"<a/>")]);
        assert_eq!(read(&bytes, COMPUTER).unwrap_err().0, NOT_A_DECK);
        assert_eq!(read(b"PK\x03\x04 no", COMPUTER).unwrap_err().0, NOT_A_DECK);
    }

    #[test]
    fn a_name_in_the_list_is_only_ever_a_name() {
        let bytes = zipped(&[
            ("media", br#"{"0":"../../etc/passwd","1":"gone.png","2":"e\u0301.png"}"#),
            ("0", b"zero"),
            ("2", b"two"),
        ]);
        let mut media = Media::open(&bytes, COMPUTER).unwrap();
        assert_eq!(media.read("../../etc/passwd").unwrap(), b"zero");
        assert_eq!(media.read("etc/passwd"), None);
        assert_eq!(media.size("gone.png"), None);
        // Named one way, asked for the other.
        assert_eq!(media.size("\u{e9}.png"), Some(3));
        assert_eq!(media.read("\u{e9}.png").unwrap(), b"two");
    }
}

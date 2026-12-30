//! TinyASR's downloads (`speech::tiny`): one recogniser for each group of
//! languages, and which group to fetch for a language.
//!
//! Unlike the other recognisers it is not one model in one folder: a pack is
//! a download of its own, complete in itself, and a person takes the ones
//! for the languages they speak. Each holds the recogniser, the voice
//! detector it cuts a recording with, and `tinylid`, which tells which
//! language is being spoken when several packs are here and none was said --
//! the last two are a few megabytes, so that a pack needs nothing else.
//!
//! Every file is published gzipped, at a fixed revision of the authors' own
//! repository; both the download and what it unpacks to are pinned by size
//! and SHA-256. The language codes are the ones each recogniser file names,
//! read out of the file itself.

use super::download::is_installed;
use super::{ModelFile, ModelKind, ModelSpec, Source};
use std::path::PathBuf;

/// One group of languages: what it hears, and its download.
#[derive(Debug)]
pub struct Pack {
    /// The codes the recogniser file names, in its order: `"ta"`, and
    /// variants such as `"ar-EG"` or `"uz-Cyrl"` where it has them.
    pub languages: &'static [&'static str],
    pub(super) spec: ModelSpec,
}

/// Where an installed pack's files are.
pub struct PackPaths {
    pub recogniser: PathBuf,
    pub vad: PathBuf,
    pub language_id: PathBuf,
}

/// The part of a language code that names the language: `"en"` of `"en-US"`,
/// `"sr"` of `"sr_latn"`, lower case. Norwegian and Kurdish go by one name
/// each, though their ways of writing have codes of their own.
pub fn primary_language(code: &str) -> String {
    let primary = code.trim().split(['-', '_']).next().unwrap_or_default().to_ascii_lowercase();
    match primary.as_str() {
        "nb" | "nn" => "no".into(),
        "kmr" | "ckb" => "ku".into(),
        _ => primary,
    }
}

/// The packs' code for the way of writing a language that `code` asks for,
/// where they do not spell it as `code` does.
fn writing(code: &str) -> Option<&'static str> {
    let code = code.trim().to_ascii_lowercase();
    let mut parts = code.split(['-', '_']);
    match parts.next()? {
        "nb" => Some("no-Bokmål"),
        "nn" => Some("no-Nynorsk"),
        "kmr" => Some("ku-Kurmanji"),
        "ckb" => Some("ku-Sorani"),
        "zh" if parts.any(|part| matches!(part, "hant" | "tw" | "hk" | "mo")) => Some("zh-Hant"),
        _ => None,
    }
}

impl Pack {
    /// Its id in the catalogue and on the wire: `"tinyAsr.ta-te-kn-ml"`.
    pub fn id(&self) -> &'static str {
        self.spec.id
    }

    /// Its languages in words: "Tamil, Telugu, Kannada and Malayalam".
    pub fn name(&self) -> &'static str {
        self.spec.name
    }

    /// Which of its codes to hear `language` as: the same code, however it is
    /// cased or joined, the one for the same way of writing (`"zh-TW"` is
    /// `"zh-Hant"`, `"nb"` is `"no-Bokmål"`), or else the first for the same
    /// language (`"en-GB"` is `"en"`, `"zh"` is `"zh-Hans"`). `None` when it
    /// does not have it.
    pub fn code_for(&self, language: &str) -> Option<&'static str> {
        let joined = |code: &str| code.trim().replace('_', "-").to_ascii_lowercase();
        let wanted = joined(writing(language).unwrap_or(language));
        let primary = primary_language(language);
        let codes = self.languages.iter().copied();
        codes
            .clone()
            .find(|code| joined(code) == wanted)
            .or_else(|| codes.clone().find(|code| primary_language(code) == primary))
    }

    pub fn paths(&self) -> PackPaths {
        let dir = self.spec.dir();
        PackPaths {
            recogniser: dir.join(RECOGNISER_FILE),
            vad: dir.join(VAD_FILE),
            language_id: dir.join(LANGUAGE_ID_FILE),
        }
    }
}

const RECOGNISER_FILE: &str = "model.tzf";
const VAD_FILE: &str = "silero_vad.onnx";
const LANGUAGE_ID_FILE: &str = "tinylid.bin";

/// Where the files are published, at the revision they were pinned.
macro_rules! models {
    () => {
        "https://huggingface.co/TelegramMessenger/TinyASR/resolve/0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239/models/"
    };
}

const VAD: Source = Source::Gzip {
    url: concat!(models!(), "silero_vad.onnx.gz"),
    sha256: "4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13",
    bytes: 1_936_861,
    file: ModelFile {
        dest: VAD_FILE,
        sha256: "f6f4407b41e05e277e7f5cfd9b9ae957b1dfe763c6076a934734c0b448e09b31",
        bytes: 2_204_103,
    },
};

const LANGUAGE_ID: Source = Source::Gzip {
    url: concat!(models!(), "tinylid.bin.gz"),
    sha256: "40237963d6012b31ac8a62a3efe887f0a1a1a07ed6dd99bf0b3e48b739029876",
    bytes: 3_877_996,
    file: ModelFile {
        dest: LANGUAGE_ID_FILE,
        sha256: "fd4535843d26625a3267b5ca269e145007c62188da718672930bb409653e64bc",
        bytes: 4_443_098,
    },
};

/// A pack: its group as the publisher spells it, its codes, its languages in
/// words, and the size and SHA-256 of the download and of what it unpacks to.
macro_rules! pack {
    (
        $group:literal,
        [$($code:literal),+],
        $names:literal,
        ($gz_bytes:literal, $gz_sha256:literal),
        ($bytes:literal, $sha256:literal)
    ) => {
        Pack {
            languages: &[$($code),+],
            spec: ModelSpec {
                id: concat!("tinyAsr.", $group),
                kind: ModelKind::Speech,
                name: $names,
                description: "TinyASR, a small recognizer that runs on the processor.",
                languages: $names,
                sources: &[
                    Source::Gzip {
                        url: concat!(models!(), $group, ".tzf.gz"),
                        sha256: $gz_sha256,
                        bytes: $gz_bytes,
                        file: ModelFile { dest: RECOGNISER_FILE, sha256: $sha256, bytes: $bytes },
                    },
                    VAD,
                    LANGUAGE_ID,
                ],
            },
        }
    };
}

/// Every published group. Where two have a language, the one listed first is
/// the one to fetch for it: English from the western European pack, Persian
/// and Bengali from the packs of their own.
pub static PACKS: &[Pack] = &[
    pack!(
        "am",
        ["am"],
        "Amharic",
        (36_730_123, "51a75b6df8bdc1b1d220015c5a9849499dfe63b8e1c59b7e9d4fa5777f6bb827"),
        (41_182_851, "a055c0c0e7b50a5ee20f1a7185f8da096138e3f6f863abac93cb2eae8f4b59e6")
    ),
    pack!(
        "ar",
        [
            "ar",
            "ar-EG",
            "ar-Levantine",
            "ar-Gulf",
            "ar-IQ",
            "ar-MA",
            "ar-DZ",
            "ar-TN",
            "ar-LY",
            "ar-SD",
            "ar-YE",
            "ar-MR"
        ],
        "Arabic",
        (31_288_180, "ab77dcb6a17fd2b4b0d0ecf1534f6b1147ab28dbabcd6e5a4c4340bdd5eeb4e3"),
        (47_732_701, "9d7104277ee5cb5e6e2b66ad135ea1eea841ea43b1eb4108227e1ad47bcfaf41")
    ),
    pack!(
        "be",
        ["be"],
        "Belarusian",
        (36_771_925, "550c75a2e67f7d9a8f9a294a30d174ea3d4e6823035ce7905581f034c406f744"),
        (41_182_431, "9a7deed4e0a6d5e9a6c700b4f50a450fccd0866c13aebea8cd6600aca3491e40")
    ),
    pack!(
        "bg-sr-hr-bs-sl-mk",
        ["bg", "sr", "sr_latn", "hr", "bs", "sl", "mk"],
        "Bulgarian, Serbian, Croatian, Bosnian, Slovenian and Macedonian",
        (36_792_910, "5a0818f88129b4ca15a6e5684901329a056661d9b8b8025d69ac8bb242d9d189"),
        (41_178_617, "e368b3d48c6cf6d33f7b601eda3eed32c29240ac84ee03950daedcc41e4f9eb3")
    ),
    pack!(
        "bn",
        ["bn"],
        "Bengali",
        (35_834_382, "acf676cdf33b97072f83224a5af7af105f1a4d86d7e448b6a4afc5d387cba791"),
        (40_115_488, "4ffebaba81f6b29ea4a17e36c7027469b582ef53bd813c640176db3418bb8d04")
    ),
    pack!(
        "el",
        ["el"],
        "Greek",
        (35_845_004, "d3f8672c1908d2bcc34c92ee33b32ea89deea0c0e94559b923d5b4a7f3cc2361"),
        (40_113_843, "1812d4438bf59356ffc03658f2a6889b59a7dec00269f3735a0c7465e55c5c6a")
    ),
    pack!(
        "en-es-it-pt",
        ["en", "es", "it", "pt"],
        "English, Spanish, Italian and Portuguese",
        (32_201_841, "7f2dcfcf16abd076769291aff538afa48ae08697c1ec69b90c7b9896f28b2e20"),
        (36_923_569, "93d31b5893148bc52012611ad0075fd84d1b51eee5b32bac8fca39fa1c8afdf3")
    ),
    pack!(
        "fa",
        ["fa"],
        "Persian",
        (35_815_690, "88dce8f9af55e337f325834222808017fe5764a35e5a8ac52375b4779808e71f"),
        (40_114_515, "a80a02ad9ebf8d07b44ab748f7117a76406dab060b4db24d919095e4aab18d8e")
    ),
    pack!(
        "en-fa",
        ["en", "fa"],
        "English and Persian",
        (30_111_631, "026ec5da9f9eede7619f2c18e1fe2766a389dd6368f998572d2edc7cb9e36411"),
        (34_619_127, "35464d05b0f542c898a1194fb7d5abcb99f2743760abcf4dc48934e08a0583c8")
    ),
    pack!(
        "en-km",
        ["en", "km"],
        "English and Khmer",
        (30_127_841, "3c967ecf85208ef859f8610084df306b844f01a82f072aeda1413f960774d590"),
        (34_618_350, "5ab914b9d8e694ebfbb97483e732b0988ba2921baf4d36ce65f75182ca8d92d1")
    ),
    pack!(
        "en-ru-uk",
        ["en", "ru", "uk"],
        "English, Russian and Ukrainian",
        (33_400_935, "5215d4e6c90b9c119f1267862d83833ba5b6ea9c28c5df4ebefe4265e26f2f53"),
        (38_257_705, "78ab8bfdf294829dcc804ec9403283bb9ce4e69483ea59812c49ea5934b7ee69")
    ),
    pack!(
        "fr-de",
        ["fr", "de"],
        "French and German",
        (32_274_593, "bad824503ae2250abab9004e36e863746e540209e01200a2294314e185a6b226"),
        (37_013_290, "18d414e8063fc51930fde88790432d1072043f8a23962c494371471d3cdbb4dc")
    ),
    pack!(
        "gu-bn-pa-si-or-as",
        ["gu", "bn", "pa", "si", "or", "as"],
        "Gujarati, Bengali, Punjabi, Sinhala, Odia and Assamese",
        (38_290_793, "5199fb8981ed019731d7baa1b078043607814b9c10ee76f0ef741a4583d9c83d"),
        (42_788_832, "51e11a0bd0b8f4d5ca1f5fd30211fb9f5f06e9de6a19a7a14af079e7c96bbab1")
    ),
    pack!(
        "he",
        ["he"],
        "Hebrew",
        (37_799_563, "dcda824d137c690816796803af6dfccaab82beb3a1d9387e446803b12aa2d365"),
        (42_249_722, "5e31c234cc34fa53237b0064ddf077f2d82379948b7897390817b63c9e6e02bf")
    ),
    pack!(
        "hi-mr-ur",
        ["hi", "hi-Deva", "mr", "mr-Deva", "ur"],
        "Hindi, Marathi and Urdu",
        (31_845_582, "e3e961db0dfb0fc7508b70015280a1e7aae97d5a458840ca08b7d475e59a94ed"),
        (42_916_681, "8b936c34c4aa1857425c016e5e304db87419129d3509835fd539ade5ddd4a133")
    ),
    pack!(
        "hu-fi-et",
        ["hu", "fi", "et"],
        "Hungarian, Finnish and Estonian",
        (37_774_766, "1a9748a89206e1dd0d34111d36e9c26e6ce81118da9258287601adcaaebca353"),
        (42_240_304, "0195c174615b8ebf537631b4d7e701afccb4267fbca371d0db6b58ab89790566")
    ),
    pack!(
        "id-ms",
        ["id", "ms"],
        "Indonesian and Malay",
        (31_307_736, "5f4dc3a9a59b4ffbac3dfcef3cbd487c1859cb3967f38c1400e7a85230ae7eac"),
        (37_020_915, "6cf71c6dff66da4e56b82cba4aa1b2042674cd3da3ba599e84e9fdf9b3533b3b")
    ),
    pack!(
        "ja",
        ["ja", "ja-Hira", "ja-Kana"],
        "Japanese",
        (38_764_152, "a45ae9ceefd835f445129186d305162ee40a2c7603b2c8bd762e4a51cbb303d7"),
        (43_302_166, "a26b9d0a81371d26fd8bb53feff6488051496d9843da86a74f5838dc560b6da8")
    ),
    pack!(
        "ka-hy",
        ["ka", "hy"],
        "Georgian and Armenian",
        (36_813_389, "28977ea8f4dae34968e1bc8f717dc8c34773fdbad97e5991c4fa369e22e5d73b"),
        (41_183_471, "597b4283e5d0656afa6442e6e01d080370b4706e089fc518c429cc75a971d2df")
    ),
    pack!(
        "kk-ky",
        ["kk", "ky"],
        "Kazakh and Kyrgyz",
        (37_766_858, "9af0bc3bb49824d7c5e02a9f81118b19d5d8984af75479a8ab18e8e0ccc7bd12"),
        (42_249_763, "10a4794ec58ad81a25be9e41e15c06f7a0e8fb567091730cdf69309a50a094fd")
    ),
    pack!(
        "ko",
        ["ko"],
        "Korean",
        (37_771_646, "90628502ceb88b0d06f7d47a0d01f2a2c5be7ff5df940050c8a58837396a24f0"),
        (42_241_406, "e35c44fd5da9f41daed7a7a2f18ef5cf3c00946a828de698258a28dce367dc4b")
    ),
    pack!(
        "ku",
        ["ku-Kurmanji", "ku-Sorani"],
        "Kurdish",
        (36_787_158, "142e1985f19571e75761fecd7d40d27d67f6c21090e4245cdebbb28205b08ae8"),
        (41_178_347, "0c0a05fb7876b20ebe3abbe58ccddf56f2294561bd75ee175e4a8939f26d20ca")
    ),
    pack!(
        "lt-lv",
        ["lt", "lv"],
        "Lithuanian and Latvian",
        (36_807_639, "908d833e27a77289c20ff114b9567e45836d33eb7b79af037df649906b7d6991"),
        (41_175_992, "6b9cd898258b9e7eef85879e0b41a2af56e91ca6975aa5a570ef3e5f3b388148")
    ),
    pack!(
        "mn",
        ["mn"],
        "Mongolian",
        (36_715_471, "4ad0c074a4996f2e7de27a96504b5967fb53dc218b1c701c7c7b34d87f50f295"),
        (41_184_009, "499b413f1e53cedb90c535c62ed024622130e67bfe0762fcf4b8a075b583d32d")
    ),
    pack!(
        "my",
        ["my"],
        "Burmese",
        (35_838_550, "d0deec7b8c745e5f66424c3b98e745d300b0c5f881372a040216dfcbdffda7ce"),
        (40_117_529, "98a6517d220300f8fe9ff2a40b54097a0157149f2efbdf3bc453377b4c65ea09")
    ),
    pack!(
        "nl-sv-no-da-is-af",
        ["nl", "sv", "no-Bokmål", "no-Nynorsk", "da", "is", "af"],
        "Dutch, Swedish, Norwegian, Danish, Icelandic and Afrikaans",
        (38_278_216, "f3953e13b986071c11fc333ae6d9ca973fc0a67e9364fb5203e4ac7082e8d234"),
        (42_774_575, "e1e95c3cee91f2c3f812ef772588260b91312858924b791976af831baa1604be")
    ),
    pack!(
        "pl-cs-sk",
        ["pl", "cs", "sk"],
        "Polish, Czech and Slovak",
        (31_813_763, "66ecf9a7b787e9dc77e8b1eb56357e38f309101ea8c531825b34961f8da891fd"),
        (39_697_123, "85fe86f3c4dd21c290d8e564def1b3c0b45c92590a39f17baf3205d16189ca84")
    ),
    pack!(
        "ro-sq",
        ["ro", "sq"],
        "Romanian and Albanian",
        (36_809_390, "3ded1e7a2330cf38ebabbf1521d90f91ab6f3c32fbf01be009910fc190546d91"),
        (41_175_750, "4e87e1938a0ec5c6e709c9e8188cb206e70c85abaa02097ce4ea2d7e6da335bf")
    ),
    pack!(
        "ta-te-kn-ml",
        ["ta", "te", "kn", "ml"],
        "Tamil, Telugu, Kannada and Malayalam",
        (38_749_394, "650a602c38c3472f0edc7aed79419fa059dc1b8887dc2e49e2333503add04853"),
        (43_324_246, "f00f25e36f8c93b2fa5dc013551082da6084efc23154eab9f60aaf35500659e4")
    ),
    pack!(
        "tg",
        ["tg"],
        "Tajik",
        (36_742_394, "362f72d70df36b7c7dfeb78b440165d2c3035468dcb39eed0997aa371ebe2f69"),
        (41_182_427, "1b08f1e609a6d5f92e7f1e38ef9177318736edba49846278df07078a0ae0fd21")
    ),
    pack!(
        "th-lo",
        ["th", "lo"],
        "Thai and Lao",
        (36_804_870, "0293cfe94a3a344c308365e348570427d6436f7bcc737da961d69eedc4c2b7d8"),
        (41_183_271, "2d80ed75a6ac3e7e7bf7a584f8ec3c879e82f100e5d0a5559147623e1764a42e")
    ),
    pack!(
        "tk",
        ["tk"],
        "Turkmen",
        (36_778_359, "17c8a03f92f6a80f3d20536fea81b685b8fe801f7b2226c767cf0f27fb27c967"),
        (41_178_490, "949368e54cf9627e7efb169359b4efbc371a05f72db30a0065d5cb939d579fac")
    ),
    pack!(
        "tr-az",
        ["tr", "az"],
        "Turkish and Azerbaijani",
        (31_313_496, "8c24de3262e4615cb0734a32be7ebf9e48eaddf60d9a9bfd4f95d16bb0691a78"),
        (37_020_527, "7026d94521e77c9a85daa14a24a5b255cb27fce9455de2bb4d1c92a3ff2cd3e6")
    ),
    pack!(
        "tt-ba",
        ["tt", "ba"],
        "Tatar and Bashkir",
        (37_754_681, "3417ec872ce7cd9fff0935534a01d788d05b66d5c3e1b6c84f2b46d020442052"),
        (42_248_672, "ec7282b816c9a8f2086b3ca97ee88a585f14b576c27fed3679b79039700b326c")
    ),
    pack!(
        "uz",
        ["en", "uz-Latn", "uz-Latin-Russian", "uz-Cyrl"],
        "Uzbek and English",
        (34_192_838, "28593eb4d94907077162a508c3953913e25ee1ae7e1c49888812e86e4a955546"),
        (39_151_265, "1d792a998e99f902e9fb5222efcbf9c0672bcd933f7b547f796dc5e29586058a")
    ),
    pack!(
        "vi",
        ["vi"],
        "Vietnamese",
        (36_794_068, "57435cb0ccc03aabd571b15fe550dcb5474f7abc75d4e7f541aaa7d5cf6d25fe"),
        (41_179_177, "6c4f2ad58ad6444bae8c636c98d0ed6ef8305f266bac5769d948dcb366ade31f")
    ),
    pack!(
        "yue",
        ["yue"],
        "Cantonese",
        (39_728_127, "8e7cce5aed5c546930259bb7f0eb5073b72194c2a403775b5b30e00c32fec29e"),
        (44_359_429, "a1976fee77ded43003a17bfd6c77645b264c79b3d09543e2bb07d26fa648132c")
    ),
    pack!(
        "zh",
        ["zh-Hans", "zh-Hant"],
        "Chinese",
        (37_248_428, "533cd1ccf30fc6f4e0308dfa81f80f0323bacc51a927c1850a24e7a8e176bb59"),
        (49_852_403, "77e634e6b16298862169df056b9f279dc9d4fd13f982eccc4f690c86a35e1bdd")
    ),
];

/// The pack with this id.
pub fn pack(id: &str) -> Option<&'static Pack> {
    PACKS.iter().find(|p| p.id() == id)
}

/// The pack to fetch for `language`, a code of any case with or without a
/// region (`"te"`, `"en-US"`). `None` for a language TinyASR does not know.
pub fn pack_for(language: &str) -> Option<&'static Pack> {
    PACKS.iter().find(|p| p.code_for(language).is_some())
}

/// The packs that are downloaded and whole, in [`PACKS`]' order.
pub fn installed_packs() -> Vec<&'static Pack> {
    PACKS.iter().filter(|p| is_installed(&p.spec)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn a_language_is_found_by_its_code_however_it_is_written() {
        assert_eq!(pack_for("te").map(Pack::id), Some("tinyAsr.ta-te-kn-ml"));
        assert_eq!(pack_for("TE-in").map(Pack::id), Some("tinyAsr.ta-te-kn-ml"));
        assert_eq!(pack_for("sr_Latn").and_then(|p| p.code_for("sr-latn")), Some("sr_latn"));
        for (code, heard_as) in [
            ("zh", "zh-Hans"),
            ("zh-Hant", "zh-Hant"),
            ("zh-TW", "zh-Hant"),
            ("zh_Hant_HK", "zh-Hant"),
            ("no", "no-Bokmål"),
            ("nb-NO", "no-Bokmål"),
            ("nn", "no-Nynorsk"),
            ("ckb", "ku-Sorani"),
            ("uz-Cyrl", "uz-Cyrl"),
        ] {
            assert_eq!(pack_for(code).and_then(|p| p.code_for(code)), Some(heard_as), "{code}");
        }
        assert_eq!(pack_for("ar-EG").and_then(|p| p.code_for("ar-EG")), Some("ar-EG"));
        assert!(pack_for("sw").is_none());
        assert!(pack_for("").is_none());
    }

    #[test]
    fn a_language_in_several_packs_is_fetched_from_the_first() {
        assert_eq!(pack_for("en-US").map(Pack::id), Some("tinyAsr.en-es-it-pt"));
        assert_eq!(pack_for("fa").map(Pack::id), Some("tinyAsr.fa"));
        assert_eq!(pack_for("bn").map(Pack::id), Some("tinyAsr.bn"));
    }

    /// The count the interface and the help give.
    #[test]
    fn there_are_seventy_three_languages() {
        let languages: HashSet<String> =
            PACKS.iter().flat_map(|p| p.languages).map(|code| primary_language(code)).collect();
        assert_eq!(languages.len(), 73);
    }
}

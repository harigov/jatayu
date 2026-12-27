//! The small rules about text that every way money arrives shares: a sync,
//! a file, a person typing. Here once, so a character added to one list is
//! added to all of them -- the copies these replaced had already drifted.

/// Characters that change how text reads without being seen: bidirectional
/// overrides and isolates, zero-width characters, the Arabic letter mark and
/// the byte-order mark, and the soft hyphen, the Mongolian vowel separator
/// and the Unicode tag block that some models read as ASCII. A transfer's
/// memo is the sender's words, and one of these can make a payee read as
/// somebody else's -- on screen, or in a confirmation that quotes it.
///
/// The shared [`hidden`](crate::hidden) list, plus the zero-width joiner and
/// non-joiner that list keeps for scripts and emoji: a payee name has no use
/// for them, and this list has always dropped them.
pub fn is_invisible(c: char) -> bool {
    crate::hidden::is_hidden(c) || matches!(c, '\u{200C}' | '\u{200D}' | '\u{2065}')
}

/// An ISO 4217 code, upper-cased, if `text` is three ASCII letters.
pub fn currency_code(text: &str) -> Option<String> {
    let code = text.trim();
    (code.len() == 3 && code.bytes().all(|b| b.is_ascii_alphabetic()))
        .then(|| code.to_ascii_uppercase())
}

/// Codes of money no bank keeps. An amount here is a whole number of minor
/// units of at most three places, which these do not fit: they would round
/// away to nothing.
const CRYPTO: &[&str] = &[
    "ADA", "APT", "ARB", "ATOM", "AVAX", "BCH", "BNB", "BTC", "BUSD", "DAI", "DASH", "DOGE", "DOT",
    "ETC", "ETH", "LINK", "LTC", "MATIC", "NEAR", "POL", "SAT", "SATS", "SHIB", "SOL", "STETH",
    "TON", "TRX", "TUSD", "UNI", "USDC", "USDT", "WBTC", "WETH", "XBT", "XLM", "XMR", "XRP", "XTZ",
    "ZEC",
];

/// What somebody is told who names one of them.
pub const NO_CRYPTO: &str = "Jatayu’s Money keeps ordinary currencies, not crypto.";

/// Whether `code` is one of the [`CRYPTO`] codes, in any case.
pub fn is_crypto(code: &str) -> bool {
    let code = code.trim().to_ascii_uppercase();
    CRYPTO.contains(&code.as_str())
}

/// The most characters of an account number this application ever keeps.
pub const MASK_CHARS: usize = 4;

/// The last [`MASK_CHARS`] characters of what a bank calls an account's mask
/// -- never more of a number, whatever a bank sends.
pub fn mask(text: &str) -> String {
    let chars: Vec<char> = text.trim().chars().collect();
    chars[chars.len().saturating_sub(MASK_CHARS)..].iter().collect()
}

/// A bank's line, already lower-cased, with its stars as spaces and its short
/// forms spelt out. The app draws `AMZN MKTP US*4OT` as Amazon Marketplace
/// (`readablePayee` in `ui/src/lib/money/money.ts`, with the same short
/// forms), and a search has to find the name somebody can see.
pub fn spelt_out(line: &str) -> String {
    let words: Vec<&str> = line
        .split(|c: char| c == '*' || c.is_whitespace())
        .filter(|word| !word.is_empty())
        .map(|word| match word {
            "amzn" => "amazon",
            "mktp" | "mktpl" => "marketplace",
            word => word,
        })
        .collect();
    words.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_banks_line_is_spelt_out_as_the_app_draws_it() {
        assert_eq!(spelt_out("amzn mktp us*4ot"), "amazon marketplace us 4ot");
        assert_eq!(spelt_out("uber   *trip"), "uber trip");
        assert_eq!(spelt_out("blue bottle"), "blue bottle");
    }

    #[test]
    fn the_invisible_list_covers_overrides_isolates_and_marks() {
        for c in [
            '\u{202E}',
            '\u{2066}',
            '\u{200B}',
            '\u{FEFF}',
            '\u{061C}',
            '\u{200C}',
            '\u{200D}',
            '\u{00AD}',
            '\u{180E}',
            '\u{E0041}',
            '\u{E007F}',
        ] {
            assert!(is_invisible(c), "{:?}", c);
        }
        assert!(!is_invisible('a') && !is_invisible(' '));
    }

    #[test]
    fn crypto_codes_are_told_from_ordinary_ones() {
        for code in ["BTC", " eth ", "XBT", "usdt", "USDC", "SOL", "DOGE"] {
            assert!(is_crypto(code), "{code}");
        }
        // Real currencies, some a letter away from one that is not, and the
        // ISO codes for metals.
        for code in ["USD", "PEN", "TOP", "BTN", "XAU", "XDR", "KWD"] {
            assert!(!is_crypto(code), "{code}");
        }
    }

    #[test]
    fn a_currency_is_three_letters_and_a_mask_four_characters() {
        assert_eq!(currency_code(" usd ").as_deref(), Some("USD"));
        assert_eq!(currency_code("US"), None);
        assert_eq!(currency_code("U5D"), None);
        assert_eq!(mask("xxxx-xxxx-1234"), "1234");
        assert_eq!(mask("12"), "12");
    }
}

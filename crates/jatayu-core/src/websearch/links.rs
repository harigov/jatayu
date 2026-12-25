//! What a card for a link shows, and how to tell that two addresses are the
//! same page.
//!
//! The assistant's `show_links` tool fetches a page and asks here what the
//! page says about itself. The reading of the markup is the library's (see
//! `sources::page`), which has been reading the same three accounts a page
//! gives -- OpenGraph, schema.org and its title -- since the first recipe.

use serde_json::Value;
use url::Url;

use crate::agent::LinkPrice;

/// What a page says about itself that a card can show.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PageCard {
    pub title: String,
    /// The address of a picture of it.
    pub picture: Option<String>,
    pub price: Option<LinkPrice>,
}

/// Read a page for a card. `landed` is where it was found after redirects,
/// which its relative addresses are relative to.
pub fn page_card(html: &str, landed: &str) -> PageCard {
    super::sources::page::card(html, landed)
}

/// The host an address goes to, as a card names it: no `www.`, no port, and
/// nothing somebody put before an `@` to look like one.
pub fn site_of(address: &str) -> Option<String> {
    let url = Url::parse(address.trim()).ok()?;
    if !matches!(url.scheme(), "https" | "http") {
        return None;
    }
    let host = url.host_str()?.to_ascii_lowercase();
    let short = host.strip_prefix("www.").filter(|rest| rest.contains('.'));
    Some(short.unwrap_or(&host).to_string())
}

/// A price a page gave, if it is one: an amount above nothing in a currency
/// with a code.
///
/// schema.org asks for a plain decimal, and most pages give one. A comma is
/// read only where it can mean one thing, between groups of three with a
/// decimal point after them: "1,299" is thirteen hundred to one reader and
/// one and a third to another, and a wrong price is worse than none.
pub(crate) fn price_of(amount: Option<&Value>, currency: &str) -> Option<LinkPrice> {
    let currency = crate::money::text::currency_code(currency)?;
    let written = match amount? {
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.trim().to_string(),
        _ => return None,
    };
    let plain = match written.split_once(',') {
        None => written,
        Some(_) => {
            let (whole, cents) = written.rsplit_once('.')?;
            let mut groups = whole.split(',');
            let first = groups.next()?;
            if first.is_empty() || first.len() > 3 || !groups.all(|g| g.len() == 3) {
                return None;
            }
            format!("{}.{cents}", whole.replace(',', ""))
        }
    };
    let (whole, cents) = plain.split_once('.').unwrap_or((&plain, ""));
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if whole.is_empty() || whole.len() > 9 || cents.len() > 4 || !digits(whole) || !digits(cents) {
        return None;
    }
    if plain.bytes().all(|b| matches!(b, b'0' | b'.')) {
        return None;
    }
    let cents = cents.trim_end_matches('0');
    let amount = match cents.len() {
        0 => whole.to_string(),
        1 => format!("{whole}.{cents}0"),
        _ => format!("{whole}.{cents}"),
    };
    Some(LinkPrice { amount, currency })
}

/// Are these the same page?
///
/// Asked before a picture a search found is put on a card: the search
/// answers with pictures of *something*, and only the one that is on the
/// very page linked to is a picture of the thing.
///
/// The same site and the same path -- with the same query, if the address
/// has one, since that is where some shops keep which thing it is -- or the
/// same site and the same catalogue number in the path. A shop reaches one
/// thing by several paths (`/dp/B00FLYWNYQ`, `/Instant-Pot/dp/B00FLYWNYQ`),
/// and the number is what they share.
pub fn same_page(a: &str, b: &str) -> bool {
    let (Some(site_a), Some(site_b)) = (site_of(a), site_of(b)) else { return false };
    if site_a != site_b {
        return false;
    }
    let (Ok(a), Ok(b)) = (Url::parse(a.trim()), Url::parse(b.trim())) else { return false };
    let path = |u: &Url| u.path().trim_end_matches('/').to_string();
    if !path(&a).is_empty() && path(&a) == path(&b) && telling(&a) == telling(&b) {
        return true;
    }
    let numbers = |u: &Url| -> Vec<String> {
        let segments = u.path_segments().into_iter().flatten();
        segments.filter(|s| is_catalogue_number(s)).map(str::to_ascii_lowercase).collect()
    };
    let theirs = numbers(&b);
    numbers(&a).iter().any(|n| theirs.contains(n))
}

/// The parts of a query that can say which page this is: all of them but the
/// ones that only say how somebody got there.
fn telling(url: &Url) -> Vec<(String, String)> {
    const HOW: [&str; 10] =
        ["ref", "ref_", "tag", "psc", "th", "gclid", "fbclid", "msclkid", "srsltid", "cmpid"];
    let mut pairs: Vec<(String, String)> = url
        .query_pairs()
        .map(|(k, v)| (k.to_ascii_lowercase(), v.into_owned()))
        .filter(|(k, _)| !k.starts_with("utm_") && !HOW.contains(&k.as_str()))
        .collect();
    pairs.sort();
    pairs
}

/// Eight or more letters and digits with a digit among them and nothing
/// else: a number a shop files something under, and not a word in a title.
fn is_catalogue_number(segment: &str) -> bool {
    segment.len() >= 8
        && segment.bytes().all(|b| b.is_ascii_alphanumeric())
        && segment.bytes().any(|b| b.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn price(amount: &str, currency: &str) -> Option<LinkPrice> {
        Some(LinkPrice { amount: amount.into(), currency: currency.into() })
    }

    #[test]
    fn a_price_is_read_only_when_it_can_mean_one_thing() {
        for (given, kept) in [
            (json!("29.95"), "29.95"),
            (json!(29.95), "29.95"),
            (json!(30), "30"),
            (json!("30.00"), "30"),
            (json!("29.5"), "29.50"),
            (json!("1,299.00"), "1299"),
            (json!("12,345,678.90"), "12345678.90"),
        ] {
            assert_eq!(price_of(Some(&given), "usd"), price(kept, "USD"), "{given}");
        }
        for given in
            ["", "0", "0.00", "1,299", "29,95", "$29.95", "from 20", "-5", "1e9", "12,34.00", "."]
        {
            assert_eq!(price_of(Some(&json!(given)), "USD"), None, "{given}");
        }
        assert_eq!(price_of(Some(&json!("29.95")), ""), None, "no currency, no price");
        assert_eq!(price_of(None, "USD"), None);
    }

    #[test]
    fn a_shops_page_gives_its_name_picture_and_price() {
        let page = r#"<head><title>TÄRNABY lamp - IKEA</title>
            <meta property="og:title" content="T&auml;rnaby table lamp">
            <meta property="og:image" content="/images/tarnaby.jpg">
            <script type="application/ld+json">{"@type":"Product","name":"TÄRNABY",
              "offers":{"@type":"Offer","price":29.99,"priceCurrency":"USD"}}</script></head>"#;
        let card = page_card(page, "https://www.ikea.com/us/en/p/tarnaby/");
        assert_eq!(card.title, "Tärnaby table lamp");
        assert_eq!(card.picture.as_deref(), Some("https://www.ikea.com/images/tarnaby.jpg"));
        assert_eq!(card.price, price("29.99", "USD"));
    }

    #[test]
    fn a_page_selling_a_thing_at_several_prices_names_none_of_them() {
        let page = |offers: &str| {
            let html = format!(
                r#"<script type="application/ld+json">{{"@type":"Product","offers":{offers}}}</script>"#
            );
            page_card(&html, "https://shop.example/x").price
        };
        let each = |amounts: &[&str]| {
            let all: Vec<String> = amounts
                .iter()
                .map(|a| format!(r#"{{"price":"{a}","priceCurrency":"EUR"}}"#))
                .collect();
            page(&format!("[{}]", all.join(",")))
        };
        assert_eq!(each(&["10", "12"]), None);
        assert_eq!(each(&["10", "10.00"]), price("10", "EUR"));
        assert_eq!(each(&["10", "ask us"]), None);
        assert_eq!(each(&[]), None);
        let range = r#"{"lowPrice":"10","highPrice":"40","priceCurrency":"EUR"}"#;
        assert_eq!(page(range), None);
        let one = r#"{"lowPrice":"10","highPrice":"10","priceCurrency":"EUR"}"#;
        assert_eq!(page(one), price("10", "EUR"));
        assert_eq!(page(r#"{"lowPrice":"10","priceCurrency":"EUR"}"#), None);
    }

    #[test]
    fn a_page_that_says_nothing_about_itself_is_an_empty_card() {
        assert_eq!(page_card("", "https://example.com/"), PageCard::default());
        assert_eq!(page_card("<p>hello", "nonsense"), PageCard::default());
        let odd = r#"<meta property="og:image" content="javascript:alert(1)">"#;
        assert_eq!(page_card(odd, "https://example.com/").picture, None);
    }

    #[test]
    fn a_site_is_where_the_address_really_goes() {
        assert_eq!(site_of("https://www.Amazon.com/dp/B00FLYWNYQ").unwrap(), "amazon.com");
        assert_eq!(site_of("https://amazon.com@evil.example/dp/1").unwrap(), "evil.example");
        assert_eq!(site_of("http://shop.example:8443/x").unwrap(), "shop.example");
        assert_eq!(site_of("javascript:alert(1)"), None);
        assert_eq!(site_of("mailto:a@example.com"), None);
        assert_eq!(site_of("amazon.com"), None);
    }

    #[test]
    fn two_addresses_are_one_page_when_the_path_or_the_number_says_so() {
        for (a, b) in [
            (
                "https://www.amazon.com/dp/B00FLYWNYQ",
                "https://amazon.com/Instant-Pot/dp/B00FLYWNYQ/ref=sr",
            ),
            ("https://example.com/a/b/", "http://www.example.com/a/b"),
            ("https://example.com/pan?utm_source=x", "https://example.com/pan"),
            ("https://example.com/item?id=4", "https://example.com/item?id=4&ref=home"),
        ] {
            assert!(same_page(a, b), "{a} {b}");
        }
        for (a, b) in [
            ("https://www.amazon.com/dp/B00FLYWNYQ", "https://www.amazon.com/dp/B00FLYWNYZ"),
            ("https://www.amazon.com/dp/B00FLYWNYQ", "https://www.amazon.de/dp/B00FLYWNYQ"),
            ("https://example.com/item?id=4", "https://example.com/item?id=5"),
            ("https://example.com/", "https://example.com/"),
            (
                "https://example.com/cast-iron-skillets/a",
                "https://example.com/cast-iron-skillets/b",
            ),
            ("nonsense", "nonsense"),
        ] {
            assert!(!same_page(a, b), "{a} {b}");
        }
    }
}

//! Company results: what is read out of the SEC's pages, against small files
//! written by hand, and what unfollowing the source does.
//!
//! Nothing here touches the network.

use jatayu_core::money::stocks::Stock;
use jatayu_core::news::{NewsSource, SourceKind};
use jatayu_service::ctx::Ctx;
use jatayu_service::http::USER_AGENT;
use jatayu_service::news::earnings::{
    FilingKind, document_address, exhibit_link, index_address, management_discussion, newest,
    parse_submissions, parse_tickers, refusal, sec_address, submissions_address, ticker_key,
    title_for, user_agent,
};
use serde_json::json;

#[allow(dead_code)]
mod support;

const TICKERS: &[u8] = include_bytes!("fixtures/news/sec-tickers.json");
const SUBMISSIONS: &[u8] = include_bytes!("fixtures/news/sec-submissions.json");
const INDEX: &str = include_str!("fixtures/news/sec-index.html");
const REPORT: &str = include_str!("fixtures/news/sec-10q.htm");

const FOLDER: &str = "https://www.sec.gov/Archives/edgar/data/320193/000032019326000024/";

#[test]
fn the_contact_follows_the_apps_own_name_when_one_is_given() {
    assert_eq!(user_agent(""), USER_AGENT);
    assert_eq!(user_agent("someone@example.com"), format!("{USER_AGENT} someone@example.com"));
    assert!(refusal(false).contains("add a contact email in Money's settings"));
    assert_eq!(refusal(true), "The SEC refused the request for now.");
}

#[test]
fn a_brokers_ticker_finds_the_secs() {
    let tickers = parse_tickers(TICKERS).unwrap();
    assert_eq!(tickers.get(&ticker_key("brk.b")), Some(&1_067_983));
    assert_eq!(tickers.get(&ticker_key("BRK/B")), Some(&1_067_983));
    assert_eq!(tickers.get("AAPL"), Some(&320_193));
    assert_eq!(tickers.get("NONUMBER"), None);
    assert_eq!(parse_tickers(b"not json"), None);
}

#[test]
fn releases_and_reports_are_picked_from_lists_of_uneven_length() {
    let company = parse_submissions(SUBMISSIONS).unwrap();
    assert_eq!(company.name, "Apple Inc.");
    let kinds: Vec<FilingKind> = company.filings.iter().map(|f| f.kind).collect();
    use FilingKind::{Annual, Quarterly, Release};
    // Not the other 8-K, the Form 4 or the amendment.
    assert_eq!(kinds, [Quarterly, Release, Release, Quarterly, Annual, Release]);

    let picked: Vec<&str> = newest(&company.filings).iter().map(|f| f.accession.as_str()).collect();
    assert_eq!(picked.len(), 5, "three releases and two reports");
    assert!(!picked.contains(&"0000320193-25-000100"), "the third report is left");

    // The last row has no accepted time and no report date: its filing day.
    let last = company.filings.last().unwrap();
    assert_eq!(last.period, None);
    assert_eq!(last.accepted, "2025-10-30T12:00:00Z".parse().unwrap());

    assert_eq!(parse_submissions(br#"{"filings":{"recent":{}}}"#).unwrap().filings, []);
    assert_eq!(parse_submissions(b"{}"), None);
}

#[test]
fn a_filing_is_named_after_the_period_it_is_about() {
    let company = parse_submissions(SUBMISSIONS).unwrap();
    let all = &company.filings;
    let title = |i: usize| title_for("Apple", "AAPL", &all[i], all);
    assert_eq!(title(0), "Apple (AAPL): quarterly report to 27 June 2026");
    assert_eq!(title(1), "Apple (AAPL): results for the quarter to 27 June 2026");
    assert_eq!(title(2), "Apple (AAPL): results for the quarter to 28 March 2026");
    assert_eq!(title(4), "Apple (AAPL): annual report to 27 September 2025");
    assert_eq!(title(5), "Apple (AAPL): results for the year to 27 September 2025");
    assert_eq!(title_for("", "AAPL", &all[1], &[]), "AAPL: results, 31 July 2026");
}

#[test]
fn addresses_stay_on_the_secs_own_site() {
    assert_eq!(submissions_address(320_193), "https://data.sec.gov/submissions/CIK0000320193.json");
    let company = parse_submissions(SUBMISSIONS).unwrap();
    let release = &company.filings[1];
    assert_eq!(
        index_address(320_193, &release.accession),
        format!("{FOLDER}0000320193-26-000024-index.html"),
    );
    assert_eq!(document_address(320_193, release), Some(format!("{FOLDER}aapl-8k.htm")));

    let mut climbing = release.clone();
    climbing.document = "../../other.htm".into();
    assert_eq!(document_address(320_193, &climbing), None);

    let base = format!("{FOLDER}index.html");
    for elsewhere in [
        "http://www.sec.gov/a.htm",
        "https://sec.gov.example.com/a.htm",
        "https://example.com/a.htm",
        "//evilsec.gov/a.htm",
        "https://user@www.sec.gov/a.htm",
        "/ix?doc=https://example.com/a.htm",
        "javascript:alert(1)",
    ] {
        assert_eq!(sec_address(&base, elsewhere), None, "{elsewhere}");
    }
}

#[test]
fn the_press_release_is_the_first_exhibit_99_and_not_the_viewer() {
    let base = format!("{FOLDER}0000320193-26-000024-index.html");
    assert_eq!(exhibit_link(INDEX, &base), Some(format!("{FOLDER}a8-kex991.htm")));
    assert_eq!(exhibit_link("<p>Nothing here</p>", &base), None);
}

#[test]
fn the_discussion_is_cut_from_its_heading_to_the_next_item() {
    let cut = management_discussion(REPORT, false).unwrap();
    for wanted in [
        "Revenue grew",
        "94,036",
        "<td colspan=\"2\">Net sales by category</td>",
        "Liquidity remains strong",
    ] {
        assert!(cut.contains(wanted), "{wanted}: {cut}");
    }
    for unwanted in [
        "not wanted",
        "SECRET-FACTS",
        "NOT-SHOWN",
        "Financial Statements",
        "Market Risk",
        "ix:",
        "style=",
    ] {
        assert!(!cut.contains(unwanted), "{unwanted}: {cut}");
    }
    for tag in ["div", "table", "tr", "td", "span"] {
        let opened =
            cut.matches(&format!("<{tag}>")).count() + cut.matches(&format!("<{tag} ")).count();
        assert_eq!(opened, cut.matches(&format!("</{tag}>")).count(), "{tag}: {cut}");
    }
}

#[test]
fn a_report_with_only_a_table_of_contents_has_no_discussion() {
    let contents = "<table><tr><td>Item 2.</td><td>Management's Discussion</td></tr>\
                    <tr><td>Item 3.</td><td>Market Risk</td></tr></table><p>Text.</p>";
    assert_eq!(management_discussion(contents, false), None);
    assert_eq!(management_discussion("", true), None);
}

#[test]
fn a_very_long_discussion_is_cut_between_characters_and_closed() {
    let body = "<p>Sales rose \u{2019}again\u{2019} \u{2014} and &amp; again.</p>".repeat(20_000);
    let html = format!(
        "<div><p>ITEM 7. MANAGEMENT\u{2019}S DISCUSSION AND ANALYSIS</p>{body}\
         <p>Item 8. Financial Statements</p></div>"
    );
    let cut = management_discussion(&html, true).unwrap();
    assert!(cut.len() <= 200 * 1024, "{}", cut.len());
    assert!(cut.len() > 150 * 1024, "{}", cut.len());
    assert!(cut.starts_with("<div>") && cut.ends_with("</div>"));
    assert_eq!(cut.matches("<p>").count(), cut.matches("</p>").count());
}

#[tokio::test]
async fn unfollowing_the_source_stops_following_every_companys_results() {
    let (svc, _dir) = support::vault::service(None);
    let vault = svc.get().unwrap();
    let source = NewsSource::new(SourceKind::Earnings, "Company results");
    vault.save_news_source(&source).unwrap();
    vault
        .update_stock_book(|book| {
            let mut stock = Stock::new("AAPL");
            stock.follow_earnings = true;
            book.stocks.push(stock);
            Ok(())
        })
        .unwrap();

    let id = source.id.to_string();
    svc.call(Ctx::local(), "delete_news_source", json!({ "id": id })).await.unwrap();

    assert!(vault.news_sources().unwrap().is_empty());
    assert!(!vault.stocks().unwrap()[0].follow_earnings);
}

#[tokio::test]
async fn company_results_cannot_be_followed_from_the_feed() {
    let (svc, _dir) = support::vault::service(None);
    let args = json!({ "source": { "type": "earnings" } });
    assert!(svc.call(Ctx::local(), "add_news_source", args).await.is_err());
}

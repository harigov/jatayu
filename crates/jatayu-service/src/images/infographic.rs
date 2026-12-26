//! `draw_infographic`: an interactive page the assistant writes, shown live
//! in the app's own conversations, with a picture of it for everywhere else.
//!
//! The model writes HTML, CSS and JS with its data written in. We keep two
//! files under `Assistant/Infographics` in Files: the page itself, which the
//! app shows in a sandboxed frame (served with a policy that lets it run its
//! own scripts and reach nothing, see the file routes), and a still PNG of it
//! drawn by the same headless browser the drawings use. A phone notification,
//! an email or a chat that cannot run scripts carries the still.
//!
//! The page is only what was true when it was written: nothing is fetched,
//! so nothing is live.

use std::sync::Arc;

use jatayu_core::files::FileOrigin;
use rig_agent::core::tool::{PortableDynamicTool, ToolExecutionError, ToolOutput};
use serde_json::{Value, json};

use super::tools::{
    Allowance, DRAW_INFOGRAPHIC, INFOGRAPHICS_PER_TURN, give_back, invalid, made, text, tool_error,
};
use super::{Encoding, keep, keep_page};
use crate::error::{CommandError, CommandResult, codes};
use crate::host::pages;
use crate::illustrate::{self, MAX_SIDE, MAX_SOURCE_BYTES, MAX_WIDTH, MIN_WIDTH, PAGE_WIDTH};
use crate::service::Service;

/// Where an infographic and its still are kept, under the files folder.
const FOLDER: &str = "Assistant/Infographics";

/// The base look of a page, before the model's own styles: no margin, room
/// round the content, the system's font, and light or dark as the viewer is.
const BASE_STYLE: &str = "<style>html,body{margin:0}\
    body{padding:16px;font-family:system-ui,-apple-system,sans-serif}\
    :root{color-scheme:light dark}</style>";

/// Tells the parent how tall the page is -- a `jatayu-infographic-size`
/// message with the height in pixels -- once at load, and whenever the
/// page's height changes after, so the app can size the frame to it.
const SIZE_REPORTER: &str = "<script>(function(){var last=0;\
    function send(){var h=Math.ceil(document.documentElement.getBoundingClientRect().height);\
    if(h!==last){last=h;parent.postMessage({type:\"jatayu-infographic-size\",height:h},\"*\");}}\
    addEventListener(\"load\",send);send();\
    if(window.ResizeObserver){new ResizeObserver(send).observe(document.documentElement);}\
    })();</script>";

/// `html` as a whole page: under the same policy the app serves it with,
/// titled, laid out for a phone's width and a desktop's, in light or dark,
/// and reporting its height to whatever frames it.
///
/// A fragment is put in a document of ours; a whole document the model wrote
/// keeps its own, with our tags put in its `<head>` and our script before
/// its `</body>`. Its own `http-equiv` tags are dropped first -- a refresh
/// would send the frame elsewhere -- so the only policy in the page is ours.
/// So are the elements that reach past it ([`pages::without_outside`]).
pub fn page_document(title: &str, markup: &str) -> CommandResult<String> {
    let html = pages::without_outside(&pages::without_refresh(markup)?)?;
    let policy = pages::SCRIPT_POLICY;
    let title_tag = format!("<title>{}</title>", escape(title));
    let head = format!(
        "<meta charset=\"utf-8\">\
         <meta http-equiv=\"x-dns-prefetch-control\" content=\"off\">\
         <meta http-equiv=\"Content-Security-Policy\" content=\"{policy}\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">"
    );
    let lower = html.to_ascii_lowercase();
    if find_tag(&lower, "<html").is_none() {
        return Ok(format!(
            "<!doctype html><html><head>{head}{title_tag}{BASE_STYLE}</head>\
             <body>{html}{SIZE_REPORTER}</body></html>"
        ));
    }
    // A whole document: ours goes first in its head, so its own styles win.
    let ours = if lower.contains("<title") {
        format!("{head}{BASE_STYLE}")
    } else {
        format!("{head}{title_tag}{BASE_STYLE}")
    };
    let mut page = html;
    let at = match find_tag(&lower, "<head").and_then(|open| tag_end(&lower, open)) {
        Some(end) => end,
        None => {
            // No head: make one right after the `<html …>` tag.
            let end = find_tag(&lower, "<html").and_then(|open| tag_end(&lower, open)).unwrap_or(0);
            page.insert_str(end, "<head></head>");
            end + "<head>".len()
        }
    };
    page.insert_str(at, &ours);
    // The reporter goes last: before the final `</body>`, or at the end.
    match page.to_ascii_lowercase().rfind("</body>") {
        Some(close) => page.insert_str(close, SIZE_REPORTER),
        None => page.push_str(SIZE_REPORTER),
    }
    Ok(page)
}

/// Where the tag `open` (like `<head`) starts in `lower`, not a longer tag
/// that begins the same way, like `<header`.
fn find_tag(lower: &str, open: &str) -> Option<usize> {
    lower.match_indices(open).map(|(at, _)| at).find(|&at| {
        !lower[at + open.len()..].starts_with(|c: char| c.is_ascii_alphanumeric() || c == '-')
    })
}

/// The index just past the `>` that closes the tag opened at `open`, in
/// `lower`.
fn tag_end(lower: &str, open: usize) -> Option<usize> {
    lower[open..].find('>').map(|i| open + i + 1)
}

/// `s` safe to put in element text.
fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// `draw_infographic`. Only offered where there is a browser to draw the
/// still with ([`illustrate::can_draw_html`]).
pub fn draw_infographic_tool(
    svc: Arc<Service>,
    origin: FileOrigin,
    allowance: Arc<Allowance>,
) -> PortableDynamicTool {
    PortableDynamicTool::new(
        DRAW_INFOGRAPHIC,
        "Make an interactive infographic: a small web page -- HTML, CSS and JavaScript with its \
         data written into it -- that they can explore right in the conversation. Use it for \
         data they will want to look into: filter, hover for detail, switch between views, drag \
         a slider, sort a table, step through a small simulation. For a picture that is just \
         to be looked at, use draw_illustration instead. The page is kept in their Files and \
         shown live with your reply (so do not link it); a still picture of it is kept too and \
         is what goes anywhere a page cannot run, such as an email or a notification. \
         Every number, date and label comes from this conversation or your tools; never make \
         up data to fill one. Everything has to be inside the page: nothing is fetched, so no \
         external scripts, stylesheets, fonts, CDNs or pictures from addresses -- they will \
         not load; write plain JavaScript and draw charts with SVG or canvas yourself; a \
         picture can only be a data: URL. It must look right in light and dark (use \
         `prefers-color-scheme`) and from 320 px to 800 px wide, so let it flow and wrap. \
         Keep it under about 200 KB and the text no smaller than 14px. You cannot see the \
         result: if the answer says something was cut off, make it again to fit."
            .to_string(),
        json!({
            "type": "object",
            "properties": {
                "title": {
                    "type": "string",
                    "description": "A short name for the infographic, a few words: what its \
                                    files are called and the page's title.",
                },
                "html": {
                    "type": "string",
                    "description": "The page: a fragment with its <style> and <script>, or a \
                                    whole HTML document. Everything inline.",
                },
                "description": {
                    "type": "string",
                    "description": "One sentence saying what it shows, for someone who \
                                    cannot see it. Kept as its caption.",
                },
                "width": {
                    "type": "integer",
                    "description": "The width, in CSS pixels, its still picture is drawn at \
                                    (800 when left out).",
                },
                "height": {
                    "type": "integer",
                    "description": "The height, in CSS pixels, its still picture is drawn at. \
                                    Leave it out to fit the content.",
                },
            },
            "required": ["title", "html"],
            "additionalProperties": false,
        }),
        move |arguments: Value| {
            let (svc, allowance) = (svc.clone(), allowance.clone());
            Box::pin(async move {
                let title = text(&arguments, "title")
                    .ok_or_else(|| invalid("draw_infographic: `title` is required"))?;
                let source = text(&arguments, "html")
                    .ok_or_else(|| invalid("draw_infographic: `html` is required"))?;
                let caption = text(&arguments, "description").unwrap_or_default();
                let size = |key: &str| {
                    arguments
                        .get(key)
                        .and_then(Value::as_u64)
                        .map(|n| n.min(u64::from(u32::MAX)) as u32)
                };
                let width = size("width").unwrap_or(PAGE_WIDTH).clamp(MIN_WIDTH, MAX_WIDTH);
                let height = size("height").map(|h| h.clamp(1, MAX_SIDE));
                if !crate::agent::take_one(&allowance.infographics) {
                    return Err(ToolExecutionError::other(format!(
                        "That is {INFOGRAPHICS_PER_TURN} infographics this turn, the most one \
                         turn may make. Show them these first."
                    )));
                }
                let made_one = async {
                    if source.len() > MAX_SOURCE_BYTES {
                        return Err(CommandError::new(
                            codes::TOO_LARGE,
                            format!(
                                "that page is over {} KB; make something simpler",
                                MAX_SOURCE_BYTES / 1024
                            ),
                        ));
                    }
                    if !illustrate::can_draw_html() {
                        return Err(CommandError::new(
                            codes::UNSUPPORTED,
                            "an infographic cannot be made here: it needs Chrome or Chromium \
                             installed on a computer, or a phone's own web view. Use \
                             draw_illustration with an SVG instead.",
                        ));
                    }
                    let page = page_document(title, source)?;
                    let drawn = pages::draw_page(&page, width, height).await?;
                    let vault = svc.require_unlocked()?;
                    let still = keep(
                        &svc,
                        &vault,
                        drawn.png,
                        Encoding::AsMade,
                        title,
                        caption,
                        origin,
                        Some(FOLDER),
                    )
                    .await?;
                    let kept_page =
                        keep_page(&svc, &vault, page, title, caption, origin, Some(FOLDER)).await?;
                    Ok::<_, CommandError>((still, kept_page, drawn.notes))
                };
                // Only an infographic made counts: a page that would not
                // draw is to be written again, and the retry must not be
                // refused.
                let (still, page, notes) = made_one.await.map_err(|e| {
                    give_back(&allowance.infographics);
                    tool_error(e)
                })?;
                let mut out = made(&still, &notes);
                out["page_id"] = json!(page.id.to_string());
                Ok(ToolOutput::json(out))
            })
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fragment_is_wrapped_in_a_document_under_the_policy() {
        let page =
            page_document("Sales <2026>", "<div id=\"a\">hi</div><script>1</script>").unwrap();
        assert!(page.starts_with("<!doctype html>"));
        assert!(page.contains("<title>Sales &lt;2026&gt;</title>"));
        assert!(page.contains(pages::SCRIPT_POLICY));
        assert!(page.contains("name=\"viewport\""));
        assert!(page.contains("color-scheme:light dark"));
        // The policy comes before anything the model wrote.
        assert!(page.find("Content-Security-Policy").unwrap() < page.find("<div").unwrap());
        // The reporter is the last thing in the body.
        let reporter = page.find("jatayu-infographic-size").unwrap();
        assert!(reporter > page.find("hi</div>").unwrap());
        assert!(page.ends_with("</script></body></html>"));
        assert!(page.contains("ResizeObserver"));
        assert!(page.contains("parent.postMessage"));
    }

    #[test]
    fn a_whole_document_keeps_its_own_and_gains_ours() {
        let theirs = "<!DOCTYPE html><html lang=\"en\"><HEAD><style>p{color:red}</style></HEAD>\
                      <body><p>x</p></BODY></html>";
        let page = page_document("T", theirs).unwrap();
        assert_eq!(page.matches("<html").count(), 1, "{page}");
        assert_eq!(page.matches("<body").count(), 1, "{page}");
        // Ours is first in its head, so its own style still wins.
        let ours = page.find("Content-Security-Policy").unwrap();
        assert!(page.find("<HEAD>").unwrap() < ours);
        assert!(ours < page.find("p{color:red}").unwrap());
        assert!(page.contains("<title>T</title>"));
        // The reporter is before its closing body tag.
        let reporter = page.find("jatayu-infographic-size").unwrap();
        assert!(reporter > page.find("<p>x</p>").unwrap());
        assert!(reporter < page.find("</BODY>").unwrap());
    }

    #[test]
    fn a_document_with_a_title_and_no_head_is_still_made_whole() {
        let page =
            page_document("T", "<html><body><title>Mine</title><p>x</p></body></html>").unwrap();
        assert_eq!(page.matches("<title").count(), 1, "{page}");
        assert!(page.contains("<head>"));
        assert!(page.find("Content-Security-Policy").unwrap() < page.find("<body>").unwrap());
        assert!(page.contains("jatayu-infographic-size"));
    }

    #[test]
    fn a_header_is_not_a_head() {
        let page = page_document("T", "<html><body><header>h</header></body></html>").unwrap();
        assert!(page.find("Content-Security-Policy").unwrap() < page.find("<header>").unwrap());
        assert_eq!(page.matches("<head>").count(), 1, "{page}");
    }

    #[test]
    fn a_page_cannot_send_itself_elsewhere_with_a_refresh() {
        let page =
            page_document("T", "<meta http-equiv=\"refresh\" content=\"0;url=https://x\"><p>")
                .unwrap();
        assert!(!page.contains("refresh"), "{page}");
        // Only our own tags are left: no DNS prefetching, and the policy.
        assert_eq!(page.matches("http-equiv").count(), 2);
        assert!(page.contains("<meta http-equiv=\"x-dns-prefetch-control\" content=\"off\">"));
    }

    #[test]
    fn a_page_keeps_nothing_that_reaches_past_it() {
        let page = page_document(
            "T",
            "<html><head><link rel=\"preconnect\" href=\"https://x.example\"></head>\
             <body><iframe></iframe><p>x</p></body></html>",
        )
        .unwrap();
        for gone in ["<link", "<iframe", "x.example"] {
            assert!(!page.contains(gone), "{gone}: {page}");
        }
        assert!(page.contains("<p>x</p>"));
        assert!(page.contains(pages::SCRIPT_POLICY));
    }

    #[test]
    fn the_tool_says_when_to_use_it_and_that_nothing_is_fetched() {
        let svc = Arc::new(Service::new());
        let tool = draw_infographic_tool(svc, FileOrigin::Assistant, Allowance::new());
        let description = tool.definition().description;
        for must in [
            "draw_illustration instead",
            "never make up data",
            "nothing is fetched",
            "prefers-color-scheme",
            "320 px to 800 px",
            "200 KB",
        ] {
            assert!(description.contains(must), "{must}: {description}");
        }
    }

    /// A page that will not be made, written again and again, is told why
    /// each time rather than told the turn has used up its infographics.
    #[tokio::test]
    async fn an_infographic_that_failed_does_not_count_against_the_turn() {
        let svc = Arc::new(Service::new());
        let allowance = Allowance::new();
        let tool = draw_infographic_tool(svc, FileOrigin::Assistant, allowance.clone());
        for _ in 0..INFOGRAPHICS_PER_TURN + 2 {
            let err = tool
                .execute(json!({
                    "title": "x",
                    "html": "x".repeat(MAX_SOURCE_BYTES + 1),
                }))
                .await
                .unwrap_err();
            assert!(err.to_string().contains("over"), "{err}");
        }
        assert_eq!(
            allowance.infographics.load(std::sync::atomic::Ordering::SeqCst),
            INFOGRAPHICS_PER_TURN
        );
    }
}

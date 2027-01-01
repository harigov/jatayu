//! A picture out of words.

use crate::Shared;
use crate::pick::{self, answered_by};
use crate::refuse::{Answer, Refused};
use axum::extract::State;
use axum::extract::rejection::JsonRejection;
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Json, Response};
use base64::Engine;
use jatayu_core::imagegen::LocalImageModel;
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

/// The size when none is asked for: what these models finish at on a small computer.
const USUAL: (u32, u32) = (512, 512);
const MAX_PROMPT: usize = 4_000;

#[derive(Deserialize)]
pub(crate) struct Ask {
    #[serde(default)]
    model: Option<String>,
    prompt: String,
    #[serde(default)]
    n: Option<u32>,
    #[serde(default)]
    size: Option<String>,
    #[serde(default)]
    response_format: Option<String>,
}

/// `1024x768` as these models make it: each side a multiple of 64, from 256 to 1024.
fn size(asked: Option<&str>) -> (u32, u32) {
    let side = |s: &str| {
        let pixels: u32 = s.trim().parse().ok()?;
        Some((pixels.clamp(256, 1024) + 32) / 64 * 64)
    };
    asked
        .and_then(|size| size.split_once(['x', 'X', '×']))
        .and_then(|(width, height)| Some((side(width)?, side(height)?)))
        .unwrap_or(USUAL)
}

pub(crate) async fn generate(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    ask: Result<Json<Ask>, JsonRejection>,
) -> Answer<Response> {
    let Json(ask) = ask.map_err(|e| Refused::invalid("prompt", e.body_text()))?;
    let prompt = ask.prompt.trim();
    if prompt.is_empty() {
        return Err(Refused::invalid("prompt", "Say what the picture should be."));
    }
    if prompt.chars().count() > MAX_PROMPT {
        return Err(Refused::invalid(
            "prompt",
            format!(
                "That is longer than a picture model will take: at most {MAX_PROMPT} characters."
            ),
        ));
    }
    let model = pick::pick::<LocalImageModel>(
        ask.model.as_deref(),
        pick::is_exact(&headers),
        None,
        &shared.defaults().await,
    )?;
    // There is nowhere for a picture to be fetched from: who asks for an address gets
    // one with the picture in it.
    let as_address = ask.response_format.as_deref() == Some("url");
    let mut made = Vec::new();
    for _ in 0..ask.n.unwrap_or(1).clamp(1, 10) {
        let png = jatayu_models::images::paint(
            model,
            prompt.to_string(),
            size(ask.size.as_deref()),
            None,
        )
        .await?;
        let png = base64::engine::general_purpose::STANDARD.encode(png);
        made.push(match as_address {
            true => json!({ "url": format!("data:image/png;base64,{png}") }),
            false => json!({ "b64_json": png }),
        });
    }
    let created = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let body = json!({ "created": created, "output_format": "png", "data": made });
    Ok((answered_by(model), Json(body)).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_size_is_one_these_models_make() {
        assert_eq!(size(Some("1024x1024")), (1024, 1024));
        assert_eq!(size(Some("1536x1024")), (1024, 1024));
        assert_eq!(size(Some("768x512")), (768, 512));
        assert_eq!(size(Some("500x100")), (512, 256));
        for usual in [None, Some("auto"), Some("big"), Some("0xzero")] {
            assert_eq!(size(usual), USUAL, "{usual:?}");
        }
    }
}

//! A body check-in read from a few progress photos by the medium model:
//! body fat, the nine size groups, and what differed from the last check-in.
//!
//! The model is shown today's photos and up to two from the newest earlier
//! check-in, so it is asked what visibly changed rather than to size a
//! stranger from nothing. Every number is clamped to what a size or a body
//! fat can be, and an answer with no usable number is refused rather than
//! stored as a blank.

use crate::error::{CommandError, CommandResult, codes};
use crate::pictures;
use crate::service::{Service, blocking};
use jatayu_core::Vault;
use jatayu_core::health::{
    BodyEstimate, BodyFatFrom, CheckinPhoto, Latest, MAX_BODY_FAT_PCT, MIN_BODY_FAT_PCT, Metric,
    PhotoView, SCAN_SOURCE, SizeGroup, carry_forward, units,
};
use jatayu_core::llm::ModelTier;
use jiff::Timestamp;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use super::food::clean_text;
use super::photo::{ask_with_pictures, bounded, model};

/// How long the photos may be thought about.
const TIMEOUT: Duration = Duration::from_secs(90);

/// The most photos one estimate reads.
const MAX_ESTIMATE_PHOTOS: usize = 3;
/// How many of the earlier check-in's photos may be added for comparison.
const MAX_EARLIER_PHOTOS: usize = 2;

const MAX_SUMMARY_CHARS: usize = 500;
const MAX_PROBLEM_CHARS: usize = 200;
const MAX_PROBLEMS: usize = 10;

const SYSTEM: &str = "\
You read progress photos for a personal fitness tracker. Estimate body fat \
and how large each muscle group looks. Judge only what the photos show. \
Never comment on attractiveness, never guess who the person is, and make no \
medical claims. Be kind and specific.";

/// The nine groups, in their fixed order, with the scale the person sees.
fn scale_text() -> String {
    let mut out = String::from(
        "Sizes are from -1 to 1 against an average untrained adult of the same sex and height: \
         -1 very small, 0 average, +0.5 clearly trained, +1 very muscular. For the waist, -1 is \
         very slim, 0 average, +1 very large.\n",
    );
    for group in SizeGroup::ALL {
        out.push_str(&format!("- {}: {}\n", group.key(), group.label()));
    }
    out
}

fn schema() -> Value {
    let mut sizes = serde_json::Map::new();
    for group in SizeGroup::ALL {
        sizes.insert(
            group.key().to_string(),
            json!({
                "type": "number",
                "description": format!("{} from -1 to 1; leave out if you cannot see it.", group.label()),
            }),
        );
    }
    json!({
        "type": "object",
        "properties": {
            "bodyFatPct": {
                "type": ["number", "null"],
                "description": "Estimated body fat percentage, or null when you cannot judge it.",
            },
            "sizes": {
                "type": "object",
                "properties": sizes,
                "additionalProperties": false,
            },
            "summary": {
                "type": "string",
                "description": "One or two sentences to the person about what changed, or the starting point.",
            },
            "problems": {
                "type": "array",
                "items": { "type": "string" },
                "description": "Things that made the photos hard to read: light, pose, loose clothing, a missing view.",
            },
        },
        "required": ["bodyFatPct", "sizes", "summary", "problems"],
        "additionalProperties": false,
    })
}

/// The body in the check-in photos, estimated by the medium model.
pub async fn estimate(
    _svc: &Arc<Service>,
    vault: Arc<Vault>,
    photos: Vec<CheckinPhoto>,
) -> CommandResult<BodyEstimate> {
    if photos.is_empty() {
        return Err(CommandError::new(codes::INVALID, "Choose at least one photo."));
    }
    if photos.len() > MAX_ESTIMATE_PHOTOS {
        return Err(CommandError::new(
            codes::INVALID,
            format!("At most {MAX_ESTIMATE_PHOTOS} photos can be read at once."),
        ));
    }

    let now = jiff::Timestamp::now();
    let (today_prepared, earlier, prior) = {
        let vault = vault.clone();
        let photos = photos.clone();
        blocking(move || -> CommandResult<_> {
            let zone = vault.zone();
            let today = now.to_zoned(zone.clone()).date();
            let mut prepared = Vec::with_capacity(photos.len());
            for photo in &photos {
                let bytes = vault.health_file_bytes(photo.file)?;
                prepared.push(pictures::prepare(&bytes)?);
            }
            // The newest check-in of any kind is where the sizes start from (a
            // hand-set one corrects the photos before it); the photos to
            // compare with are the newest that has any.
            let checkins = vault.list_body_checkins(None, Some(now))?;
            let prior = checkins.iter().max_by_key(|c| c.at).cloned();
            let pictured =
                checkins.into_iter().filter(|c| !c.photos.is_empty()).max_by_key(|c| c.at);
            let mut earlier = Vec::new();
            if let Some(pictured) = &pictured {
                let ordered = pictured
                    .photos
                    .iter()
                    .filter(|p| p.view == PhotoView::Front)
                    .chain(pictured.photos.iter().filter(|p| p.view != PhotoView::Front));
                for photo in ordered.take(MAX_EARLIER_PHOTOS) {
                    let Ok(bytes) = vault.health_file_bytes(photo.file) else { continue };
                    let Ok(p) = pictures::prepare(&bytes) else { continue };
                    earlier.push((p, photo.view, pictured.at.to_zoned(zone.clone()).date()));
                }
            }
            let settings = vault.health_settings()?;
            let metrics = [
                Metric::NeckCircumference,
                Metric::ChestCircumference,
                Metric::HipCircumference,
                Metric::UpperArmCircumference,
                Metric::ForearmCircumference,
                Metric::ThighCircumference,
                Metric::CalfCircumference,
                Metric::WaistCircumference,
                Metric::Weight,
                Metric::BodyFat,
            ];
            let mut latest = vault.health_latest(&metrics, today)?;
            let since = now
                .checked_sub(jiff::SignedDuration::from_hours(24 * 14))
                .unwrap_or(Timestamp::MIN);
            latest.retain(|l| l.at >= since && l.at <= now);
            let scan = vault
                .health_latest_from(&[Metric::BodyFat], today, SCAN_SOURCE)?
                .into_iter()
                .find(|l| l.metric == Metric::BodyFat);
            Ok((prepared, earlier, (prior, settings, zone, today, latest, scan)))
        })
        .await?
    };

    let (prior, settings, zone, today, latest, scan) = prior;
    let anchor = scan_anchor(prior.as_ref().map(|c| c.at), scan.as_ref());
    let mut pictures = today_prepared;
    let mut text = String::new();

    text.push_str("Today's photos:\n");
    for (i, photo) in photos.iter().enumerate() {
        let view = match photo.view {
            PhotoView::Front => "front",
            PhotoView::Side => "side",
            PhotoView::Back => "back",
        };
        text.push_str(&format!("Picture {}: today's {view} photo.\n", i + 1));
    }
    if !earlier.is_empty() {
        let date = earlier[0].2;
        text.push_str(&format!(
            "\nEarlier photos, from the check-in on {date} (compare against these):\n"
        ));
        for (offset, (_, view, _)) in earlier.iter().enumerate() {
            let view = match view {
                PhotoView::Front => "front",
                PhotoView::Side => "side",
                PhotoView::Back => "back",
            };
            text.push_str(&format!(
                "Picture {}: from the check-in on {date} ({view}).\n",
                pictures.len() + offset + 1
            ));
        }
        pictures.extend(earlier.into_iter().map(|(p, _, _)| p));
    }
    if let Some(prior) = &prior
        && (prior.body_fat_pct.is_some() || !prior.sizes.is_empty())
    {
        let date = prior.at.to_zoned(zone.clone()).date();
        text.push_str(&format!("\nAt the last check-in, on {date}:\n"));
        if let Some(body_fat) = prior.body_fat_pct {
            text.push_str(&format!("- body fat: {body_fat:.1} %\n"));
        }
        for group in SizeGroup::ALL {
            if let Some(size) = prior.sizes.get(&group) {
                text.push_str(&format!("- {}: {:.2}\n", group.key(), size));
            }
        }
    }
    if let Some(scan) = anchor {
        let date = scan.at.to_zoned(zone.clone()).date();
        text.push_str(&format!(
            "\nA body scan (DEXA) on {date} measured body fat {:.1} %. That is a measurement: \
             start from it rather than the last check-in, and move it only as far as the photos \
             show a change since that date.\n",
            scan.value
        ));
    }

    text.push('\n');
    text.push_str(&scale_text());
    text.push_str(
        "When there was a last check-in, start from its sizes and move a group only as \
         far as it visibly changed -- a month of training is usually 0.05 to 0.15. A group that \
         looks the same keeps its earlier number exactly. Body fat likewise.\n\
         Leave out a group you cannot see.\n\
         summary: one or two sentences to the person, what looks different since the earlier \
         photos (or, the first time, what this check-in sets as their starting point); \
         encouraging, never about weight loss unless the waist or body fat changed.\n\
         problems: anything that kept you from seeing well -- light, pose, loose clothing, a \
         missing view.\n",
    );

    let mut context = String::new();
    let profile = &settings.profile;
    if let Some(sex) = profile.sex {
        context.push_str(&format!(
            "Sex: {}.\n",
            match sex {
                jatayu_core::health::Sex::Female => "female",
                jatayu_core::health::Sex::Male => "male",
            }
        ));
    }
    if let Some(age) = profile.age_on(today) {
        context.push_str(&format!("Age: {age}.\n"));
    }
    if let Some(height) = profile.height_cm.filter(|h| h.is_finite() && *h > 0.0) {
        context.push_str(&format!("Height: {}.\n", units::height_text(height, &settings.units)));
    }
    if !latest.is_empty() {
        context.push_str("Recent readings (last 14 days):\n");
        for reading in &latest {
            if let Some(anchor) = anchor
                && reading.metric == Metric::BodyFat
                && reading.at == anchor.at
                && same_source(&reading.source, &anchor.source)
            {
                continue;
            }
            let shown_unit = units::display_unit(reading.metric, &settings.units);
            let value = units::from_canonical(reading.metric, reading.value, &shown_unit);
            context.push_str(&format!(
                "- {}: {:.1} {}\n",
                reading.metric.info().name,
                value,
                shown_unit
            ));
        }
    }
    if !context.is_empty() {
        text.push_str("\nAbout the person:\n");
        text.push_str(&context);
    }
    text.push_str(&format!("\nToday is {today} ({}).\n", zone.iana_name().unwrap_or("local time")));

    let access = model(&vault, ModelTier::Medium).await?;
    let answer = ask_with_pictures(&access, SYSTEM, &text, &pictures, schema(), TIMEOUT).await?;
    let mut estimate = estimate_from(&answer)?;
    let model_gave_body_fat = estimate.body_fat_pct.is_some();
    estimate.body_fat_from =
        model_gave_body_fat.then(|| BodyFatFrom::Model { name: access.config.model.model.clone() });
    if let Some(prior) = &prior {
        carry_forward(
            &mut estimate.sizes,
            &mut estimate.body_fat_pct,
            &mut estimate.body_fat_from,
            prior,
        );
    }
    if apply_scan_body_fat(&mut estimate.body_fat_pct, model_gave_body_fat, anchor) {
        estimate.body_fat_from = Some(BodyFatFrom::Scan);
    }
    estimate.compared_with = prior.map(|c| c.id);
    Ok(estimate)
}

/// Whether two source names are the same source: the same name, without
/// regard to case or surrounding space.
fn same_source(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

/// The body scan a check-in starts from: the scan when it is newer than the
/// last check-in, or when there is no earlier check-in.
fn scan_anchor(prior_at: Option<Timestamp>, scan: Option<&Latest>) -> Option<&Latest> {
    let scan = scan?;
    prior_at.is_none_or(|prior| scan.at > prior).then_some(scan)
}

/// When the model gave no body fat, the estimate takes the scan's: it is a
/// measurement and the anchor the photos were asked to move from. Answers
/// whether it did.
fn apply_scan_body_fat(
    body_fat_pct: &mut Option<f64>,
    model_gave_body_fat: bool,
    scan: Option<&Latest>,
) -> bool {
    if !model_gave_body_fat && let Some(scan) = scan {
        *body_fat_pct = Some(scan.value);
        return true;
    }
    false
}

/// The estimate in the model's answer, read tolerantly and clamped. An answer
/// without a body fat or a single size is not usable.
fn estimate_from(answer: &Value) -> CommandResult<BodyEstimate> {
    let body_fat_pct =
        bounded(&answer["bodyFatPct"], MAX_BODY_FAT_PCT).filter(|pct| *pct >= MIN_BODY_FAT_PCT);
    let mut sizes = BTreeMap::new();
    if let Some(map) = answer["sizes"].as_object() {
        for group in SizeGroup::ALL {
            let Some(raw) = map.get(group.key()) else { continue };
            let Some(n) = number(raw) else { continue };
            sizes.insert(group, n.clamp(-1.0, 1.0));
        }
    }
    if body_fat_pct.is_none() && sizes.is_empty() {
        return Err(CommandError::new(
            codes::UNREADABLE,
            "The photos could not be read. Try again, or set the sizes by hand.",
        ));
    }
    let summary = clean_text(answer["summary"].as_str().unwrap_or_default(), MAX_SUMMARY_CHARS);
    let problems = answer["problems"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|v| v.as_str())
                .map(|s| clean_text(s, MAX_PROBLEM_CHARS))
                .filter(|s| !s.is_empty())
                .take(MAX_PROBLEMS)
                .collect()
        })
        .unwrap_or_default();
    Ok(BodyEstimate {
        body_fat_pct,
        body_fat_from: None,
        sizes,
        summary,
        problems,
        compared_with: None,
    })
}

fn number(value: &Value) -> Option<f64> {
    let n = match value {
        Value::Number(n) => n.as_f64()?,
        Value::String(s) => s.trim().parse::<f64>().ok()?,
        _ => return None,
    };
    n.is_finite().then_some(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_good_answer_is_read_with_clamped_sizes() {
        let answer = json!({
            "bodyFatPct": 18.4,
            "sizes": { "chest": 0.25, "arms": "0.4", "waist": -0.1, "thighs": 2.0 },
            "summary": "  Shoulders a little fuller. ",
            "problems": [" The back photo is too dark. ", "  "],
        });
        let e = estimate_from(&answer).unwrap();
        assert_eq!(e.body_fat_pct, Some(18.4));
        assert_eq!(e.sizes.get(&SizeGroup::Chest), Some(&0.25));
        assert_eq!(e.sizes.get(&SizeGroup::Arms), Some(&0.4));
        assert_eq!(e.sizes.get(&SizeGroup::Waist), Some(&-0.1));
        assert_eq!(e.sizes.get(&SizeGroup::Thighs), Some(&1.0), "clamped");
        assert_eq!(e.summary, "Shoulders a little fuller.");
        assert_eq!(e.problems, vec!["The back photo is too dark."]);
    }

    #[test]
    fn a_partial_answer_keeps_what_it_gave() {
        let e = estimate_from(&json!({ "bodyFatPct": null, "sizes": { "back": 0.1 } })).unwrap();
        assert_eq!(e.body_fat_pct, None);
        assert_eq!(e.sizes.len(), 1);
        assert_eq!(e.summary, "");
        assert!(e.problems.is_empty());
    }

    #[test]
    fn junk_or_out_of_range_alone_is_unreadable() {
        for junk in [
            json!({}),
            json!({ "bodyFatPct": "bad", "sizes": { "chest": "lots" }, "summary": "hi" }),
            json!({ "bodyFatPct": 0.5, "sizes": {} }),
            json!({ "bodyFatPct": 90, "sizes": { "chest": null } }),
            json!({ "bodyFatPct": 0.5, "sizes": { "chest": "not a number" } }),
        ] {
            let err = estimate_from(&junk).unwrap_err();
            assert_eq!(err.code, codes::UNREADABLE, "{junk}");
        }
    }

    #[test]
    fn body_fat_out_of_range_is_bounded_or_left_out() {
        let high = estimate_from(&json!({ "bodyFatPct": 99, "sizes": { "chest": 0.1 } })).unwrap();
        assert_eq!(high.body_fat_pct, None, "bounded leaves out a body fat above 70");
        let low = estimate_from(&json!({ "bodyFatPct": 0.1, "sizes": { "chest": 0.1 } })).unwrap();
        assert_eq!(low.body_fat_pct, None, "and one below 2");
        let good = estimate_from(&json!({ "bodyFatPct": "22.5", "sizes": {} })).unwrap();
        assert_eq!(good.body_fat_pct, Some(22.5));
    }

    fn scan_body_fat(at: &str, value: f64) -> Latest {
        Latest {
            metric: Metric::BodyFat,
            value,
            at: at.parse().unwrap(),
            source: SCAN_SOURCE.to_string(),
            previous: None,
        }
    }

    #[test]
    fn a_scan_is_the_anchor_only_when_it_is_newer_than_the_last_check_in() {
        let scan = scan_body_fat("2026-12-06T12:00:00Z", 24.6);
        let prior: Timestamp = "2026-12-01T12:00:00Z".parse().unwrap();
        let newer: Timestamp = "2026-12-10T12:00:00Z".parse().unwrap();
        assert!(scan_anchor(None, None).is_none(), "no scan, no anchor");
        assert_eq!(scan_anchor(None, Some(&scan)), Some(&scan), "no check-in: the scan anchors");
        assert_eq!(scan_anchor(Some(prior), Some(&scan)), Some(&scan), "newer than the check-in");
        assert_eq!(scan_anchor(Some(newer), Some(&scan)), None, "older than the check-in");
        let same: Timestamp = "2026-12-06T12:00:00Z".parse().unwrap();
        assert_eq!(scan_anchor(Some(same), Some(&scan)), None, "not newer when they are equal");
    }

    #[test]
    fn a_body_fat_the_model_gave_wins_and_the_scans_fills_one_it_left_out() {
        let scan = scan_body_fat("2026-12-06T12:00:00Z", 24.6);
        let mut fat = Some(18.0);
        apply_scan_body_fat(&mut fat, true, Some(&scan));
        assert_eq!(fat, Some(18.0), "the model's body fat is kept");
        let mut fat = Some(20.0);
        apply_scan_body_fat(&mut fat, false, Some(&scan));
        assert_eq!(fat, Some(24.6), "the scan wins over what the last check-in carried forward");
        let mut fat = Some(20.0);
        apply_scan_body_fat(&mut fat, false, None);
        assert_eq!(fat, Some(20.0), "with no anchor the carried value stands");
    }
}

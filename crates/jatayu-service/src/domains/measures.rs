//! What is measured, and what it came to: the catalogue, points and their
//! summaries, for every app's numbers alike.
//!
//! Scoped to Trackers, and to whatever else a number is of: `Ctx::access`
//! says which domains the caller may read, and the vault leaves the rest out.

use crate::command;
use crate::ctx::Ctx;
use crate::error::{CommandError, CommandResult, codes};
use crate::service::{Service, blocking};
use jatayu_core::measure::{self, Bucket, MeasureEntry, Point, PointQuery, Summary};
use jatayu_core::plan::MeasuredTarget;
use serde::Deserialize;
use std::sync::Arc;

use super::Nothing;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Points {
    pub query: PointQuery,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Summarise {
    pub query: PointQuery,
    pub bucket: Bucket,
}

/// The widest window points or summaries are asked for over: three years,
/// with the leap day.
const LONGEST_WINDOW_DAYS: i32 = 1_096;

/// The most trackers and measures one question names, together.
const MOST_ASKED: usize = 200;

/// Holds a question to what one answer can reasonably carry.
fn check(query: &PointQuery) -> CommandResult<()> {
    let days = (query.to - query.from).get_days();
    let refused = if query.to < query.from || days >= LONGEST_WINDOW_DAYS {
        "a window runs forwards and covers at most three years".to_string()
    } else if query.trackers.len() + query.measures.len() > MOST_ASKED {
        format!("ask for at most {MOST_ASKED} trackers and measures at once")
    } else {
        return Ok(());
    };
    Err(CommandError::new(codes::INVALID, refused))
}

/// Every measure this caller may read.
async fn list_measures(
    svc: Arc<Service>,
    ctx: Ctx,
    _args: Nothing,
) -> CommandResult<Vec<MeasureEntry>> {
    let vault = svc.require()?;
    let access = ctx.access();
    blocking(move || {
        // A score is not on offer until its way of being given has passed.
        let scores = vault.eloquence_trusted()?.is_some();
        Ok(measure::catalogue()
            .iter()
            .filter(|m| m.offered && access.measure(m))
            .filter(|m| scores || !measure::eloquence::ALL.contains(&m.key.as_ref()))
            .map(|m| m.entry())
            .collect())
    })
    .await
}

/// Every point there is for some trackers and measures, oldest first.
async fn measure_points(svc: Arc<Service>, ctx: Ctx, args: Points) -> CommandResult<Vec<Point>> {
    check(&args.query)?;
    let vault = svc.require()?;
    blocking(move || Ok(vault.measured(&ctx.access(), &args.query)?)).await
}

/// The same points as one number a day, a week or a month. Worked out here
/// and never kept.
async fn measure_summary(
    svc: Arc<Service>,
    ctx: Ctx,
    args: Summarise,
) -> CommandResult<Vec<Summary>> {
    check(&args.query)?;
    let vault = svc.require()?;
    blocking(move || Ok(vault.measure_summary(&ctx.access(), &args.query, args.bucket)?)).await
}

/// Where every goal's target on a measured tracker stands. The interface
/// works the others out from their days; these need every point.
async fn measured_targets(
    svc: Arc<Service>,
    ctx: Ctx,
    _args: Nothing,
) -> CommandResult<Vec<MeasuredTarget>> {
    let vault = svc.require()?;
    let today = svc.today();
    blocking(move || Ok(vault.measured_targets(&ctx.access(), today)?)).await
}

pub static COMMANDS: &[crate::command::Command] = &[
    command! {
        name: "list_measures", scope: Trackers, effect: Read,
        args: Nothing, returns: "MeasureEntry[]", signature: &[],
        run: list_measures,
    },
    command! {
        name: "measure_points", scope: Trackers, effect: Read,
        args: Points, returns: "Point[]",
        signature: &[("query", "PointQuery", true)],
        run: measure_points,
    },
    command! {
        name: "measure_summary", scope: Trackers, effect: Read,
        args: Summarise, returns: "MeasureSummary[]",
        signature: &[("query", "PointQuery", true), ("bucket", "MeasureBucket", true)],
        run: measure_summary,
    },
    command! {
        name: "measured_targets", scope: Trackers, effect: Read,
        args: Nothing, returns: "MeasuredTarget[]", signature: &[],
        run: measured_targets,
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ctx::{Caller, Scope};
    use jatayu_core::id::TranscriptId;
    use jatayu_core::measure::{Follow, Observation, ObservedValue, Origin, meetings};
    use jiff::civil::date;
    use serde_json::{Value, json};

    fn service() -> (Arc<Service>, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let config = jatayu_core::VaultConfig {
            name: "Test".into(),
            backend: "sqlite".into(),
            settings: Default::default(),
            password: None,
            kdf: Default::default(),
            auto_lock_seconds: 900,
            forget_key_seconds: 0,
        };
        let vault = jatayu_vault::create(dir.path(), config).unwrap();
        let svc = Arc::new(Service::new());
        svc.set(vault);
        (svc, dir)
    }

    fn holding(scopes: Vec<Scope>) -> Ctx {
        Ctx { caller: Caller::Device("a-client".into()), scopes, ..Ctx::local() }
    }

    fn keys(measures: &Value) -> Vec<&str> {
        measures.as_array().unwrap().iter().filter_map(|m| m["key"].as_str()).collect()
    }

    #[tokio::test]
    async fn the_list_holds_what_the_caller_may_read_and_no_untrusted_score() {
        let (svc, _dir) = service();
        let all = svc.call(Ctx::local(), "list_measures", json!({})).await.unwrap();
        assert!(keys(&all).contains(&meetings::PACE));
        assert!(keys(&all).contains(&"health.steps"));
        // Nobody has turned scoring on in a new vault.
        assert!(!keys(&all).contains(&"meetings.eloquence"));

        let narrow = svc
            .call(holding(vec![Scope::Trackers, Scope::Meetings]), "list_measures", json!({}))
            .await
            .unwrap();
        assert!(keys(&narrow).contains(&meetings::PACE));
        assert!(!keys(&narrow).contains(&"health.steps"));
        assert!(!keys(&narrow).contains(&"screentime.minutes"));
    }

    #[tokio::test]
    async fn a_question_too_wide_is_refused_in_words() {
        let (svc, _dir) = service();
        let ask = |from, to, measures: usize| {
            let follow = Follow { measure: meetings::PACE.into(), only: Vec::new() };
            let query =
                PointQuery { from, to, trackers: Vec::new(), measures: vec![follow; measures] };
            json!({ "query": query, "bucket": "day" })
        };
        let start = date(2024, 1, 1);
        for name in ["measure_points", "measure_summary"] {
            for (what, args) in [
                ("too long", ask(start, date(2027, 1, 1), 1)),
                ("backwards", ask(start, date(2023, 12, 31), 1)),
                ("too many", ask(start, start, MOST_ASKED + 1)),
            ] {
                let e = svc.call(Ctx::local(), name, args).await.expect_err(what);
                assert_eq!(e.code, codes::INVALID, "{name}, {what}: {e:?}");
            }
            let widest = ask(start, date(2026, 12, 31), MOST_ASKED);
            let got = svc.call(Ctx::local(), name, widest).await.unwrap();
            assert_eq!(got, json!([]), "{name}: nothing has been measured");
        }
    }

    #[tokio::test]
    async fn meetings_are_points_and_their_day_is_their_median() {
        let (svc, _dir) = service();
        let vault = svc.require().unwrap();
        for pace in [130.0, 142.0, 190.0] {
            let at = "2026-09-01T09:00:00Z".parse().unwrap();
            vault
                .put_observation(&Observation {
                    origin: Origin::transcript(TranscriptId::new()),
                    at,
                    until: None,
                    tz: "UTC".into(),
                    local_date: date(2026, 9, 1),
                    values: [(
                        meetings::PACE.to_string(),
                        ObservedValue { value: pace, method: "voiced.1".into() },
                    )]
                    .into(),
                    context: Default::default(),
                    projector: 1,
                    origin_updated_at: at,
                })
                .unwrap();
        }
        let query = PointQuery::of_measure(meetings::PACE, date(2026, 9, 1), date(2026, 9, 1));
        let points =
            svc.call(Ctx::local(), "measure_points", json!({ "query": query })).await.unwrap();
        assert_eq!(points.as_array().unwrap().len(), 3);
        let days = json!({ "query": query, "bucket": "day" });
        let summary = svc.call(Ctx::local(), "measure_summary", days.clone()).await.unwrap();
        assert_eq!((&summary[0]["value"], &summary[0]["count"]), (&json!(142.0), &json!(3)));

        // Without Meetings there is nothing there, rather than a refusal.
        let narrow = holding(vec![Scope::Trackers]);
        let none = svc.call(narrow, "measure_summary", days).await.unwrap();
        assert_eq!(none, json!([]));
    }

    #[tokio::test]
    async fn a_vault_with_no_targets_has_none_measured() {
        let (svc, _dir) = service();
        let got = svc.call(Ctx::local(), "measured_targets", json!({})).await.unwrap();
        assert_eq!(got, json!([]));
    }
}

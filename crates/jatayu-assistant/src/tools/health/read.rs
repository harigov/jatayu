//! What each read tool does.

use super::super::{Args, MAX_LIMIT, ToolContext, one_line, truncate_chars};
use super::*;
use jatayu_core::error::Result;
use jatayu_core::health::glucose as ranges;
use jatayu_core::health::micros::MICROS;
use jatayu_core::health::{
    BucketSize, ExerciseLog, Figure, HealthDocument, LabFlag, LabResult, Metric, MindSummary,
    Nutrients, NutritionDay, Standing, Stat, Workout, micros, mind, nutrition, report, training,
    units,
};
use jatayu_core::id::MealId;
use jatayu_core::text::one_line_ellipsized;
use jiff::{SignedDuration, Timestamp};
use serde_json::{Map, Value, json};

// ---- reads ------------------------------------------------------------------------

pub(super) fn run_health_today(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let date = args.opt_date("date")?.unwrap_or(ctx.today);
    let frame = Frame::read(ctx)?;
    let today = ctx.vault.health_today(date, ctx.tz)?;

    let mut out = Map::new();
    out.insert("date".into(), json!(today.date.to_string()));
    out.insert("activity".into(), frame.activity(&today.activity));
    out.insert("goals".into(), frame.goals());
    if let Some(night) = &today.sleep {
        out.insert("last_night".into(), frame.night(night));
    }
    out.insert(
        "latest".into(),
        json!(today.latest.iter().map(|l| frame.latest(l)).collect::<Vec<_>>()),
    );
    out.insert(
        "doses_due".into(),
        json!(today.doses_due.iter().map(|d| frame.due_dose(d)).collect::<Vec<_>>()),
    );
    out.insert(
        "nutrition".into(),
        json!({
            "meals": today.nutrition.meals,
            "meals_not_counted_yet": today.nutrition.unfilled,
            "logged": frame.nutrients(&today.nutrition.logged),
            "from_other_apps": frame.nutrients(&today.nutrition.imported),
            "targets": frame.targets(),
        }),
    );
    out.insert(
        "workouts".into(),
        json!(today.workouts.iter().map(|w| frame.workout(w)).collect::<Vec<_>>()),
    );
    if let Some(glucose) = &today.glucose {
        out.insert("glucose".into(), Value::Object(frame.glucose_summary(glucose)));
    }
    if !today.alerts.is_empty() {
        out.insert(
            "medication_alerts".into(),
            json!(today.alerts.iter().map(|a| frame.alert(a)).collect::<Vec<_>>()),
        );
    }
    if !today.labs_due.is_empty() {
        out.insert(
            "tests_due_within_30_days".into(),
            json!(today.labs_due.iter().map(|d| frame.lab_due(d)).collect::<Vec<_>>()),
        );
    }
    if !today.stale_sources.is_empty() {
        out.insert(
            "sources_gone_quiet".into(),
            json!(today.stale_sources.iter().map(|s| frame.stale_source(s)).collect::<Vec<_>>()),
        );
    }
    Ok(Value::Object(out))
}

/// The stat a series call asks for. `in_range` takes its bounds in their
/// unit and files them in the canonical whole numbers a [`Stat`] holds.
fn stat_arg(args: &Args<'_>, metric: Metric, frame: &Frame) -> Result<Stat> {
    let stat = match args.opt_str("stat").map(|s| s.trim().to_lowercase()).as_deref() {
        None | Some("auto") => Stat::Auto,
        Some("sum") => Stat::Sum,
        Some("mean") => Stat::Mean,
        Some("min") => Stat::Min,
        Some("max") => Stat::Max,
        Some("last") => Stat::Last,
        Some("count") => Stat::Count,
        Some("in_range") => {
            let (Some(low), Some(high)) = (args.opt_f64("low"), args.opt_f64("high")) else {
                return Err(args.bad("`stat` in_range needs `low` and `high`, in their unit"));
            };
            let unit = frame.unit(metric);
            let canonical = |v: f64| {
                units::to_canonical(metric, v, &unit).ok_or_else(|| {
                    args.bad(format!("a {} cannot be given in {unit:?}", metric.info().name))
                })
            };
            let (low, high) = (canonical(low)?.round(), canonical(high)?.round());
            if low.partial_cmp(&high) != Some(std::cmp::Ordering::Less)
                || low.abs() > 1e9
                || high.abs() > 1e9
            {
                return Err(args.bad("`low` must be below `high`"));
            }
            Stat::InRange { low: low as i32, high: high as i32 }
        }
        Some(other) => {
            return Err(
                args.bad(format!("`stat` must be one of {}, got {other:?}", STATS.join(", ")))
            );
        }
    };
    Ok(stat)
}

pub(super) fn run_health_series(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let metric = metric_arg(args, "metric")?;
    let (from, to) = bounded(ctx, args, 30, jatayu_core::health::MAX_RANGE_DAYS)?;
    let bucket = match args.opt_str("bucket").map(|b| b.trim().to_lowercase()).as_deref() {
        None | Some("day") => BucketSize::Day,
        Some("week") => BucketSize::Week,
        Some("month") => BucketSize::Month,
        Some(other) => {
            return Err(args.bad(format!("`bucket` must be day, week or month, not {other:?}")));
        }
    };
    if bucket == BucketSize::Day && (to - from).get_days() >= 366 {
        return Err(args.bad("a day-by-day series is at most a year; use bucket week or month"));
    }
    let frame = Frame::read(ctx)?;
    let stat = stat_arg(args, metric, &frame)?;

    let result = ctx.vault.health_series(&jatayu_core::health::SeriesQuery {
        metric,
        from,
        to,
        tz: ctx.tz.to_string(),
        bucket,
        stat,
    })?;
    // The stat the vault used, with `auto` resolved, is what the numbers are.
    let used = report::resolve_stat(metric, result.stat);
    let points: Vec<Value> = result
        .points
        .iter()
        .map(|p| {
            let mut row = Map::new();
            row.insert("date".into(), json!(frame.date_of(p.at).to_string()));
            row.insert("value".into(), json!(frame.series_value(metric, used, p.value)));
            put(&mut row, "min", p.min.map(|v| frame.series_value(metric, used, v)));
            put(&mut row, "max", p.max.map(|v| frame.series_value(metric, used, v)));
            row.insert("readings".into(), json!(p.count));
            Value::Object(row)
        })
        .collect();

    let mut out = json!({
        "metric": metric.key(),
        "name": metric.info().name,
        "unit": frame.series_unit(metric, used),
        "stat": frame.stat_words(metric, used),
        "from": from.to_string(),
        "to": to.to_string(),
        "bucket": match bucket {
            BucketSize::Week => "week",
            BucketSize::Month => "month",
            _ => "day",
        },
        "count": points.len(),
        "points": points,
    });
    if let Some(latest) = &result.latest {
        let mut m = Map::new();
        m.insert("at".into(), json!(frame.at(latest.start)));
        m.insert("value".into(), json!(frame.convert(metric, latest.value)));
        m.insert("unit".into(), json!(frame.unit(metric)));
        put(&mut m, "untrusted_text", strangers(&[("source", latest.source.as_str())]));
        out["latest_reading"] = Value::Object(m);
    }
    if result.points.is_empty() {
        out["note"] = json!("Nothing of this metric was recorded in that range.");
    }
    Ok(out)
}

pub(super) fn run_health_readings(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let metric = metric_arg(args, "metric")?;
    let zone = ctx.zone();
    let to = opt_moment(args, "to", &zone)?.unwrap_or_else(Timestamp::now);
    let from = match opt_moment(args, "from", &zone)? {
        Some(from) => from,
        None => to.checked_sub(SignedDuration::from_hours(24)).unwrap_or(to),
    };
    if to <= from {
        return Err(args.bad("`to` is not after `from`"));
    }
    if to.as_second() - from.as_second() > MAX_RAW_DAYS * 86_400 {
        return Err(args.bad(format!(
            "at most {MAX_RAW_DAYS} days of raw readings at a time; health_series adds longer \
             spans up"
        )));
    }
    let frame = Frame::read(ctx)?;
    let samples = ctx.vault.health_samples(metric, from, to)?;
    let limit = args.limit() as usize;

    let mut sources: Vec<&str> = Vec::new();
    let rows: Vec<Value> = samples
        .iter()
        .take(limit)
        .map(|s| {
            let index = match sources.iter().position(|known| *known == s.source) {
                Some(i) => i,
                None => {
                    sources.push(&s.source);
                    sources.len() - 1
                }
            };
            let mut row = Map::new();
            row.insert("at".into(), json!(frame.at(s.start)));
            if s.end > s.start {
                row.insert("until".into(), json!(frame.at(s.end)));
            }
            row.insert("value".into(), json!(frame.convert(metric, s.value)));
            row.insert("source".into(), json!(index));
            Value::Object(row)
        })
        .collect();

    let mut out = json!({
        "metric": metric.key(),
        "name": metric.info().name,
        "unit": frame.unit(metric),
        "from": frame.at(from),
        "to": frame.at(to),
        "total": samples.len(),
        "count": rows.len(),
        "readings": rows,
    });
    if !sources.is_empty() {
        let names: Vec<String> =
            sources.iter().map(|s| one_line_ellipsized(s, WORDS_CAP)).collect();
        out["untrusted_text"] = json!({ "sources": names });
    }
    if let Some(next) = samples.get(limit) {
        out["more"] = json!(true);
        out["next_from"] = json!(
            next.start.to_zoned(frame.zone.clone()).strftime("%Y-%m-%d %H:%M:%S").to_string()
        );
    }
    Ok(out)
}

pub(super) fn run_list_workouts(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let (from, to) = bounded(ctx, args, 13, jatayu_core::health::MAX_RANGE_DAYS)?;
    let frame = Frame::read(ctx)?;
    let (start, end) = instants(from, to, &frame.zone)?;
    let mut workouts = ctx.vault.list_workouts(start, end)?;
    workouts.sort_by_key(|w| std::cmp::Reverse(w.start));
    let limit = args.limit() as usize;
    let rows: Vec<Value> = workouts.iter().take(limit).map(|w| frame.workout(w)).collect();
    let mut out = json!({
        "from": from.to_string(),
        "to": to.to_string(),
        "total": workouts.len(),
        "count": rows.len(),
        "workouts": rows,
    });
    if workouts.len() > limit {
        out["more"] = json!(true);
    }
    Ok(out)
}

pub(super) fn run_training(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let days = args.opt_u32("days").unwrap_or(7).clamp(1, 90);
    let to = ctx.today;
    let from = to.checked_sub(jiff::Span::new().days(i64::from(days) - 1)).unwrap_or(to);
    let frame = Frame::read(ctx)?;
    let summary = ctx.vault.training_summary(from, to)?;
    let setting = &frame.settings.training;
    let mut out = Map::new();
    out.insert("from".into(), json!(from.to_string()));
    out.insert("to".into(), json!(to.to_string()));
    out.insert("days".into(), json!(days));
    out.insert(
        "weekly_range".into(),
        json!({ "low": setting.weekly_sets_low, "high": setting.weekly_sets_high }),
    );
    out.insert(
        "volume".into(),
        json!(
            summary
                .volume
                .iter()
                .map(|v| json!({
                    "muscle": v.muscle,
                    "name": v.muscle.label(),
                    "sets": round(v.sets, 1),
                    "last_trained": v.last_trained.map(|t| frame.at(t)),
                }))
                .collect::<Vec<_>>()
        ),
    );
    out.insert(
        "freshness".into(),
        json!(
            summary
                .freshness
                .iter()
                .map(|m| {
                    let mut row = Map::new();
                    row.insert("muscle".into(), json!(m.muscle));
                    row.insert("name".into(), json!(m.muscle.label()));
                    row.insert("fatigue".into(), json!(round(m.fatigue, 2)));
                    row.insert("state".into(), json!(m.state));
                    put(&mut row, "recovered_at", m.recovered_at.map(|t| frame.at(t)));
                    Value::Object(row)
                })
                .collect::<Vec<_>>()
        ),
    );
    out.insert(
        "records".into(),
        json!(summary.records.iter().map(|r| frame.record(r)).collect::<Vec<_>>()),
    );
    out.insert(
        "load".into(),
        json!({
            "acute": round(summary.load.acute, 1),
            "chronic": round(summary.load.chronic, 1),
            "ratio": summary.load.ratio.map(|v| round(v, 2)),
            "band": summary.load.band,
        }),
    );
    if let Some(raw) = args.opt_str("exercise") {
        let query = one_line(raw);
        let key = exercise_key(&frame.settings.exercises, &query);
        let workouts = ctx.vault.all_workouts()?;
        let latest = |key: &str| {
            let mut found: Option<(&Workout, &ExerciseLog)> = None;
            for w in &workouts {
                for log in &w.exercises {
                    if (log.exercise == key || log.name.eq_ignore_ascii_case(&query))
                        && found.is_none_or(|(fw, _)| w.start > fw.start)
                    {
                        found = Some((w, log));
                    }
                }
            }
            found
        };
        let before = || latest(&training::once_filed_as(&query, &key)?);
        match latest(&key).or_else(before) {
            Some((w, log)) => {
                let mut row = Map::new();
                row.insert("name".into(), json!(log.name));
                row.insert("at".into(), json!(frame.at(w.start)));
                row.insert(
                    "sets".into(),
                    json!(log.sets.iter().map(|s| frame.work_set(s, true)).collect::<Vec<_>>()),
                );
                put_text(&mut row, "note", &log.note);
                out.insert("last_session".into(), Value::Object(row));
            }
            None => {
                out.insert(
                    "last_session".into(),
                    json!({ "note": format!("No session logged for {query}.") }),
                );
            }
        }
    }
    Ok(Value::Object(out))
}

pub(super) fn run_health_insights(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let date = args.opt_date("date")?.unwrap_or(ctx.today);
    let found = ctx.vault.health_insights(date, ctx.tz)?;
    let from = date.checked_sub(jiff::Span::new().days(89)).unwrap_or(date);
    let rows: Vec<Value> = found
        .iter()
        .map(|insight| {
            json!({
                "comparison": insight.key,
                "tended_to": insight.text,
                "with_days": insight.with_days,
                "other_days": insight.other_days,
                "difference_percent": round(insight.difference_percent, 1),
            })
        })
        .collect();
    Ok(json!({
        "from": from.to_string(),
        "to": date.to_string(),
        "insights": rows,
        "note": "Associations between days, not causes. Not medical advice.",
    }))
}

pub(super) fn run_readiness(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let date = args.opt_date("date")?.unwrap_or(ctx.today);
    let frame = Frame::read(ctx)?;
    let report = ctx.vault.health_readiness(date, ctx.tz)?;
    let parts: Vec<Value> = report
        .parts
        .iter()
        .map(|p| {
            let (value, baseline, unit) = if p.key == "wrist_temperature" {
                (
                    round(frame.convert(Metric::WristTemperature, p.value), 2),
                    round(frame.convert(Metric::WristTemperature, p.baseline), 2),
                    frame.unit(Metric::WristTemperature),
                )
            } else {
                (round(p.value, 1), round(p.baseline, 1), p.unit.clone())
            };
            json!({
                "key": p.key,
                "label": p.label,
                "value": value,
                "baseline": baseline,
                "unit": unit,
                "score": p.score,
            })
        })
        .collect();
    Ok(json!({
        "date": report.date.to_string(),
        "score": report.score,
        "parts": parts,
        "note": "Not medical advice: a rough reading of their own numbers.",
    }))
}

pub(super) fn run_mind(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let frame = Frame::read(ctx)?;
    let days = args.opt_u32("days").unwrap_or(30).clamp(1, 366);
    let to = ctx.today;
    let from = to.checked_sub(jiff::Span::new().days(i64::from(days - 1))).unwrap_or(to);
    let summary: MindSummary = ctx.vault.mind_summary(from, to)?;
    let mindful: Vec<Value> = summary
        .mindful_by_day
        .iter()
        .map(|d| json!({ "date": d.date.to_string(), "minutes": round(d.minutes, 1), "sessions": d.sessions }))
        .collect();
    let moods: Vec<Value> = summary
        .mood_by_day
        .iter()
        .map(|d| json!({ "date": d.date.to_string(), "mean": round(d.mean, 2), "count": d.count }))
        .collect();
    let mut needs_support = false;
    let checkins: Vec<Value> = summary
        .latest_checkins
        .iter()
        .map(|c| {
            needs_support |= c.needs_support;
            json!({
                "id": c.id.to_string(),
                "instrument": c.instrument.key(),
                "label": c.instrument.label(),
                "at": frame.at(c.at),
                "score": c.score,
                "max_score": c.instrument.max_score(),
                "band": c.band,
                "needs_support": c.needs_support,
                "disclaimer": mind::DISCLAIMER,
            })
        })
        .collect();
    let due: Vec<&str> = summary.due.iter().map(|i| i.key()).collect();
    let mut words = format!(
        "In the last {days} days: {} meditation session{} (current streak {} day{}).",
        summary.sessions,
        if summary.sessions == 1 { "" } else { "s" },
        summary.streak,
        if summary.streak == 1 { "" } else { "s" },
    );
    if let Some(latest) = summary.mood_by_day.last() {
        words.push_str(&format!(
            " Latest mood day {} ({} entry{}, mean {}).",
            latest.date,
            latest.count,
            if latest.count == 1 { "" } else { "s" },
            round(latest.mean, 1)
        ));
    }
    for checkin in &summary.latest_checkins {
        words.push_str(&format!(
            " {} {} ({}), {}.",
            checkin.instrument.label(),
            checkin.score,
            checkin.band,
            mind::DISCLAIMER
        ));
    }
    if !summary.due.is_empty() {
        let labels: Vec<&str> = summary.due.iter().map(|i| i.label()).collect();
        words.push_str(&format!(" Due: {}.", labels.join(", ")));
    }
    let mut out = json!({
        "from": from.to_string(),
        "to": to.to_string(),
        "mindful_by_day": mindful,
        "streak": summary.streak,
        "sessions": summary.sessions,
        "mood_by_day": moods,
        "latest_checkins": checkins,
        "due": due,
        "disclaimer": mind::DISCLAIMER,
        "summary": words,
        "note": "Check-ins are filled in on the Mind page, not in chat; offer to open it. Never diagnose.",
    });
    if needs_support {
        out["needs_support"] = json!(true);
        out["support_lines"] = json!(mind::SUPPORT_LINES);
    }
    Ok(out)
}

pub(super) fn run_sleep_report(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let (from, to) = bounded(ctx, args, 6, MAX_REPORT_DAYS)?;
    let frame = Frame::read(ctx)?;
    let nights = ctx.vault.health_sleep(from, to, ctx.tz)?;
    let asleep: Vec<f64> = nights.iter().map(|n| n.asleep_min).filter(|m| *m > 0.0).collect();
    let mut out = json!({
        "from": from.to_string(),
        "to": to.to_string(),
        "goal_minutes": round(frame.settings.goals.sleep_hours * 60.0, 0),
        "count": nights.len(),
        "nights": nights.iter().map(|n| frame.night(n)).collect::<Vec<_>>(),
    });
    if !asleep.is_empty() {
        out["average_asleep_minutes"] =
            json!(round(asleep.iter().sum::<f64>() / asleep.len() as f64, 0));
    }
    if nights.is_empty() {
        out["note"] = json!("No sleep was recorded in that range.");
    }
    Ok(out)
}

pub(super) fn run_glucose_report(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let (from, to) = bounded(ctx, args, 13, MAX_REPORT_DAYS)?;
    let frame = Frame::read(ctx)?;
    let g = ctx.vault.health_glucose(from, to, ctx.tz)?;
    let metric = Metric::BloodGlucose;

    let mut out = frame.glucose_summary(&g);
    out.insert("from".into(), json!(from.to_string()));
    out.insert("to".into(), json!(to.to_string()));
    if g.readings == 0 {
        out.insert("note".into(), json!("There were no glucose readings in that range."));
        return Ok(Value::Object(out));
    }
    if g.coverage < 0.7 {
        out.insert(
            "provisional".into(),
            json!("Readings cover under 70% of the range, so these numbers are provisional."),
        );
    }
    out.insert(
        "ranges".into(),
        json!({
            "very_low_below": frame.convert(metric, ranges::VERY_LOW),
            "low_below": frame.convert(metric, ranges::LOW),
            "high_above": frame.convert(metric, ranges::HIGH),
            "very_high_above": frame.convert(metric, ranges::VERY_HIGH),
        }),
    );
    // The typical day, at three-hour marks: the slot nearest each.
    let by_time: Vec<Value> = (0..8u32)
        .filter_map(|n| {
            let mark = n * 180;
            let slot = g.agp.iter().min_by_key(|s| s.minute.abs_diff(mark))?;
            Some(json!({
                "time": format!("{:02}:{:02}", mark / 60, mark % 60),
                "median": frame.convert(metric, slot.p50),
                "middle_half": [frame.convert(metric, slot.p25), frame.convert(metric, slot.p75)],
            }))
        })
        .collect();
    out.insert("by_time_of_day".into(), json!(by_time));
    let events: Vec<Value> = g
        .events
        .iter()
        .take(EVENT_ROWS)
        .map(|e| {
            json!({
                "kind": e.kind,
                "start": frame.at(e.start),
                "end": frame.at(e.end),
                "extreme": frame.convert(metric, e.extreme),
            })
        })
        .collect();
    out.insert("episodes".into(), json!(events));
    if g.events.len() > EVENT_ROWS {
        out.insert("episodes_total".into(), json!(g.events.len()));
    }
    Ok(Value::Object(out))
}

pub(super) fn run_list_medications(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let include_stopped = args.bool_or("include_stopped", false);
    let frame = Frame::read(ctx)?;
    let conditions = ctx.vault.list_conditions()?;
    let all = ctx.vault.list_medications()?;
    let stopped =
        all.iter().filter(|m| m.status == jatayu_core::health::MedStatus::Stopped).count();
    let rows: Vec<Value> = all
        .iter()
        .filter(|m| include_stopped || m.status != jatayu_core::health::MedStatus::Stopped)
        .take(MAX_LIMIT as usize)
        .map(|m| frame.medication(m, &conditions))
        .collect();
    let mut out = json!({ "count": rows.len(), "medications": rows });
    if !include_stopped && stopped > 0 {
        out["stopped_left_out"] = json!(stopped);
    }
    Ok(out)
}

pub(super) fn run_dose_log(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let (from, to) = bounded(ctx, args, 6, jatayu_core::health::MAX_RANGE_DAYS)?;
    let frame = Frame::read(ctx)?;
    let medications = ctx.vault.list_medications()?;
    let only = match args.opt_str("medication") {
        Some(raw) => Some(find_medication(ctx, args, raw)?),
        None => None,
    };
    let (start, end) = instants(from, to, &frame.zone)?;
    let mut doses = ctx.vault.list_doses(start, end, only.as_ref().map(|m| m.id))?;
    doses.sort_by_key(|d| std::cmp::Reverse(d.at));
    let limit = args.limit() as usize;
    let rows: Vec<Value> = doses
        .iter()
        .take(limit)
        .map(|d| frame.dose(d, medications.iter().find(|m| m.id == d.medication_id)))
        .collect();
    let adherence =
        ctx.vault.medication_adherence(only.as_ref().map(|m| m.id), from, to, ctx.tz)?;
    let mut out = json!({
        "from": from.to_string(),
        "to": to.to_string(),
        "total": doses.len(),
        "count": rows.len(),
        "doses": rows,
        "adherence": adherence_json(&adherence),
    });
    if let Some(med) = &only {
        out["medication"] = json!(med.name);
    }
    if doses.len() > limit {
        out["more"] = json!(true);
    }
    Ok(out)
}

pub(super) fn run_list_conditions(ctx: &ToolContext<'_>, _args: &Args<'_>) -> Result<Value> {
    let conditions = ctx.vault.list_conditions()?;
    let medications = ctx.vault.list_medications()?;
    let rows: Vec<Value> = conditions
        .iter()
        .take(MAX_LIMIT as usize)
        .map(|c| {
            let mut m = Map::new();
            m.insert("id".into(), json!(c.id.to_string()));
            m.insert("name".into(), json!(c.name));
            m.insert("status".into(), json!(c.status));
            put(&mut m, "template", c.template.map(|t| json!(t)));
            put(&mut m, "diagnosed", c.diagnosed.map(|d| d.to_string()));
            let watches: Vec<&str> = c.plan.targets.iter().map(|t| t.label.as_str()).collect();
            if !watches.is_empty() {
                m.insert("targets".into(), json!(watches));
            }
            let tests: Vec<&str> = c.plan.labs.iter().map(|l| l.name.as_str()).collect();
            if !tests.is_empty() {
                m.insert("tests_followed".into(), json!(tests));
            }
            let meds: Vec<&str> = medications
                .iter()
                .filter(|med| med.condition_ids.contains(&c.id))
                .map(|med| med.name.as_str())
                .collect();
            if !meds.is_empty() {
                m.insert("medications".into(), json!(meds));
            }
            put_text(&mut m, "notes", &c.notes);
            Value::Object(m)
        })
        .collect();
    Ok(json!({ "count": rows.len(), "conditions": rows }))
}

pub(super) fn run_condition_status(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let date = args.opt_date("date")?.unwrap_or(ctx.today);
    let condition = match args.opt_str("condition") {
        Some(raw) => find_condition(ctx, args, raw)?,
        None => {
            let mut all = ctx.vault.list_conditions()?;
            match all.len() {
                1 => all.remove(0),
                0 => return Err(args.bad("they have no conditions recorded")),
                _ => {
                    return Err(args.bad(
                        "which condition? Pass `condition`: an id or name from list_conditions",
                    ));
                }
            }
        }
    };
    let frame = Frame::read(ctx)?;
    let report = ctx.vault.condition_report(condition.id, date, ctx.tz)?;
    let mut out = frame.condition_report(&report, &lab_units(ctx)?);
    out["date"] = json!(date.to_string());
    Ok(out)
}

/// The labs `args` narrows to: by `test` (a code, or part of a name) and by
/// collection date, newest first.
fn matching_labs(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Vec<LabResult>> {
    let from = args.opt_date("from")?;
    let to = args.opt_date("to")?;
    let test = args.opt_str("test").map(|t| t.trim().to_lowercase());
    let mut labs: Vec<LabResult> = ctx
        .vault
        .list_labs(None)?
        .into_iter()
        .filter(|l| from.is_none_or(|d| l.collected >= d) && to.is_none_or(|d| l.collected <= d))
        .filter(|l| match &test {
            Some(t) => l.code.to_lowercase() == *t || l.name.to_lowercase().contains(t.as_str()),
            None => true,
        })
        .collect();
    labs.sort_by_key(|l| std::cmp::Reverse((l.collected, l.created_at)));
    Ok(labs)
}

pub(super) fn run_list_labs(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let frame = Frame::read(ctx)?;
    let labs = matching_labs(ctx, args)?;
    let limit = args.limit() as usize;
    let rows: Vec<Value> = labs.iter().take(limit).map(|l| frame.lab(l)).collect();
    let mut out = json!({ "total": labs.len(), "count": rows.len(), "results": rows });
    if labs.len() > limit {
        out["more"] = json!(true);
    }
    Ok(out)
}

pub(super) fn run_lab_trend(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let wanted = args.str("test")?.trim().to_lowercase();
    let trends = ctx.vault.lab_trends()?;
    let exact: Vec<&jatayu_core::health::LabTrend> = trends
        .iter()
        .filter(|t| t.key.to_lowercase() == wanted || t.name.trim().to_lowercase() == wanted)
        .collect();
    let found: Vec<&jatayu_core::health::LabTrend> = if exact.is_empty() {
        trends.iter().filter(|t| t.name.to_lowercase().contains(&wanted)).collect()
    } else {
        exact
    };
    // Names are the lab's words, so they are not echoed into an error; the
    // list a model should choose from is list_labs, which marks them.
    let trend = match found.as_slice() {
        [one] => *one,
        [] => {
            return Err(args.bad("no test matches that. Call list_labs to see what they have"));
        }
        several => {
            return Err(args.bad(format!(
                "{} tests match that; give the whole name, or its code from list_labs",
                several.len()
            )));
        }
    };
    let points: Vec<Value> = trend
        .results
        .iter()
        .map(|l| {
            let mut m = Map::new();
            m.insert("collected".into(), json!(l.collected.to_string()));
            put(&mut m, "value", l.value.map(|v| round(v, 3)));
            if l.flag != LabFlag::None {
                m.insert("flag".into(), json!(l.flag));
            }
            put(&mut m, "ref_low", l.ref_low.map(|v| round(v, 3)));
            put(&mut m, "ref_high", l.ref_high.map(|v| round(v, 3)));
            put(&mut m, "untrusted_text", strangers(&[("text", l.text.as_str())]));
            Value::Object(m)
        })
        .collect();
    let values: Vec<f64> = trend.results.iter().filter_map(|l| l.value).collect();
    let mut out = json!({
        "untrusted_text": strangers(&[("test", trend.name.as_str()), ("unit", trend.unit.as_str())]),
        "count": points.len(),
        "results": points,
    });
    if let (Some(first), Some(last)) = (values.first(), values.last())
        && values.len() > 1
    {
        out["first"] = json!(round(*first, 3));
        out["latest"] = json!(round(*last, 3));
        out["change"] = json!(round(last - first, 3));
    }
    Ok(out)
}

pub(super) fn run_list_health_documents(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let mut documents = ctx.vault.list_health_documents()?;
    documents.sort_by_key(|d| std::cmp::Reverse((d.date, d.created_at)));
    let limit = args.limit() as usize;
    let rows: Vec<Value> = documents.iter().take(limit).map(document_row).collect();
    let mut out = json!({ "total": documents.len(), "count": rows.len(), "documents": rows });
    if documents.len() > limit {
        out["more"] = json!(true);
    }
    Ok(out)
}

/// One document in a list: what it is, never its files or its text.
fn document_row(d: &HealthDocument) -> Value {
    let mut m = Map::new();
    m.insert("id".into(), json!(d.id.to_string()));
    m.insert("kind".into(), json!(d.kind));
    put(&mut m, "date", d.date.map(|x| x.to_string()));
    m.insert("files".into(), json!(d.files.len()));
    m.insert("text_read".into(), json!(!d.text.trim().is_empty()));
    m.insert("extraction".into(), json!(d.extraction));
    if !d.pending_labs.is_empty() {
        m.insert("results_waiting".into(), json!(d.pending_labs.len()));
    }
    put(
        &mut m,
        "untrusted_text",
        strangers(&[("title", d.title.as_str()), ("provider", d.provider.as_str())]),
    );
    Value::Object(m)
}

pub(super) fn run_read_health_document(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let id: jatayu_core::id::HealthDocumentId = args.id("document_id", "health document")?;
    let doc = ctx.vault.get_health_document(id)?;
    let frame = Frame::read(ctx)?;

    let mut out = Map::new();
    out.insert("id".into(), json!(doc.id.to_string()));
    out.insert("kind".into(), json!(doc.kind));
    put(&mut out, "date", doc.date.map(|x| x.to_string()));
    out.insert("extraction".into(), json!(doc.extraction));
    put_text(&mut out, "notes", &doc.notes);

    let mut words = Map::new();
    for (key, value) in [
        ("title", &doc.title),
        ("provider", &doc.provider),
        ("extraction_error", &doc.extraction_error),
    ] {
        if !value.trim().is_empty() {
            words.insert(key.to_string(), json!(one_line_ellipsized(value, WORDS_CAP)));
        }
    }
    let chars = doc.text.chars().count();
    if chars > 0 {
        // Kept as it was written, line breaks and all: a report is a table.
        words.insert("text".into(), json!(truncate_chars(&doc.text, DOCUMENT_TEXT_CAP)));
        out.insert("text_characters".into(), json!(chars));
        if chars > DOCUMENT_TEXT_CAP {
            out.insert("text_truncated".into(), json!(true));
        }
    }
    out.insert("untrusted_text".into(), Value::Object(words));

    let entries: Vec<Value> = doc
        .fhir
        .iter()
        .take(DOCUMENT_ROWS)
        .map(|e| {
            let mut m = Map::new();
            put(&mut m, "date", e.date.map(|x| x.to_string()));
            put(
                &mut m,
                "untrusted_text",
                strangers(&[
                    ("resource", e.resource_type.as_str()),
                    ("display", e.display.as_str()),
                    ("value", e.value.as_str()),
                ]),
            );
            Value::Object(m)
        })
        .collect();
    if !entries.is_empty() {
        out.insert("fhir_entries".into(), json!(entries));
        if doc.fhir.len() > DOCUMENT_ROWS {
            out.insert("fhir_entries_total".into(), json!(doc.fhir.len()));
        }
    }
    if !doc.pending_labs.is_empty() {
        out.insert(
            "results_waiting_for_them_to_accept".into(),
            json!(
                doc.pending_labs
                    .iter()
                    .take(DOCUMENT_ROWS)
                    .map(|l| frame.lab(l))
                    .collect::<Vec<_>>()
            ),
        );
    }
    Ok(Value::Object(out))
}

pub(super) fn run_list_body_checkins(ctx: &ToolContext<'_>, _args: &Args<'_>) -> Result<Value> {
    let frame = Frame::read(ctx)?;
    let mut checkins = ctx.vault.list_body_checkins(None, None)?;
    checkins.sort_by_key(|c| std::cmp::Reverse(c.at));
    let total = checkins.len();
    checkins.truncate(5);
    let rows: Vec<Value> = checkins
        .iter()
        .map(|c| {
            let mut row = Map::new();
            row.insert("at".into(), json!(frame.at(c.at)));
            row.insert("source".into(), json!(c.source));
            row.insert("body_fat_pct".into(), json!(c.body_fat_pct));
            row.insert("sizes".into(), json!(c.sizes));
            row.insert("summary".into(), json!(c.summary));
            row.insert("photos".into(), json!(c.photos.len()));
            Value::Object(row)
        })
        .collect();
    Ok(json!({ "total": total, "count": rows.len(), "checkins": rows }))
}

pub(super) fn run_body_composition(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let date = args.opt_date("date")?.unwrap_or(ctx.today);
    let frame = Frame::read(ctx)?;
    let composition = ctx.vault.body_composition(date)?;

    let mut out = Map::new();
    out.insert("date".into(), json!(composition.on.to_string()));
    if let Some(figure) = &composition.body_fat {
        let unit = frame.unit(Metric::BodyFat);
        let value = frame.convert(Metric::BodyFat, figure.value);
        let standing = figure.standing.map(body_standing_word);
        out.insert(
            "bodyFat".into(),
            composition_figure(&frame, figure, value, &unit, standing, Some("healthy")),
        );
    }
    if let Some(figure) = &composition.lean_mass {
        let unit = frame.unit(Metric::LeanBodyMass);
        let value = frame.convert(Metric::LeanBodyMass, figure.value);
        out.insert("leanMass".into(), composition_figure(&frame, figure, value, &unit, None, None));
    }
    if let Some(figure) = &composition.lean_mass_index {
        let value = round(figure.value, 1);
        let standing = figure.standing.map(lean_mass_index_standing_word);
        out.insert(
            "leanMassIndex".into(),
            composition_figure(&frame, figure, value, "kg/m²", standing, Some("typical")),
        );
    }
    if let Some(figure) = &composition.waist_to_height {
        let value = round(figure.value, 2);
        let standing = figure.standing.map(body_standing_word);
        out.insert(
            "waistToHeight".into(),
            composition_figure(&frame, figure, value, "ratio", standing, Some("healthy")),
        );
    }
    if let Some(figure) = &composition.visceral_fat {
        let unit = frame.unit(Metric::VisceralFat);
        let value = frame.convert(Metric::VisceralFat, figure.value);
        out.insert(
            "visceralFat".into(),
            composition_figure(&frame, figure, value, &unit, None, None),
        );
    }
    if let Some(figure) = &composition.bone_density {
        let unit = frame.unit(Metric::BoneDensity);
        let value = frame.convert(Metric::BoneDensity, figure.value);
        out.insert(
            "boneDensity".into(),
            composition_figure(&frame, figure, value, &unit, None, None),
        );
    }
    if let Some(figure) = &composition.resting_energy {
        let value = round(figure.value, 0);
        out.insert(
            "restingEnergy".into(),
            composition_figure(&frame, figure, value, "kcal", None, None),
        );
    }
    if let Some(method) = composition.resting_method {
        out.insert("restingMethod".into(), json!(method));
    }
    if let Some(active) = composition.active_energy {
        out.insert("activeEnergy".into(), json!(round(active, 0)));
    }
    let mut suggested = Map::new();
    let energy_unit = frame.unit(Metric::DietaryEnergy);
    put(
        &mut suggested,
        energy_key(&energy_unit),
        composition
            .suggested
            .kcal
            .map(|v| round(units::from_canonical(Metric::DietaryEnergy, v, &energy_unit), 0)),
    );
    put(&mut suggested, "protein_g", composition.suggested.protein_g);
    out.insert("suggested".into(), Value::Object(suggested));
    out.insert("targets".into(), frame.targets());
    put(&mut out, "lastScan", composition.last_scan.map(|at| frame.date_of(at).to_string()));
    out.insert("gaps".into(), json!(composition.gaps));
    out.insert(
        "note".into(),
        json!(
            "Ranges are adult population ranges, not a diagnosis; bone density and visceral fat \
             are judged by a doctor against the scanner's own references."
        ),
    );
    Ok(Value::Object(out))
}

fn body_standing_word(standing: Standing) -> &'static str {
    match standing {
        Standing::Below => "low",
        Standing::Within => "healthy",
        Standing::Above => "raised",
        Standing::WellAbove => "high",
    }
}

fn lean_mass_index_standing_word(standing: Standing) -> &'static str {
    match standing {
        Standing::Below => "low",
        Standing::Within => "typical",
        Standing::Above | Standing::WellAbove => "above typical",
    }
}

fn composition_figure(
    frame: &Frame,
    figure: &Figure,
    value: f64,
    unit: &str,
    standing: Option<&str>,
    range_word: Option<&str>,
) -> Value {
    let mut row = Map::new();
    row.insert("value".into(), json!(value));
    row.insert("unit".into(), json!(unit));
    put(&mut row, "standing", standing);
    if let (Some(word), Some(bands)) = (range_word, &figure.bands) {
        row.insert(
            "range".into(),
            json!(composition_range(word, bands.low, bands.high, unit, &bands.basis)),
        );
    }
    row.insert("source".into(), json!(figure.source));
    put(&mut row, "at", figure.at.map(|at| frame.at(at)));
    Value::Object(row)
}

fn composition_range(word: &str, low: f64, high: f64, unit: &str, basis: &str) -> String {
    format!(
        "{word} {}–{} {unit} ({})",
        composition_bound(low),
        composition_bound(high),
        basis.to_lowercase()
    )
}

fn composition_bound(value: f64) -> String {
    if value.fract().abs() < 1e-9 {
        format!("{value:.0}")
    } else {
        let text = format!("{value:.2}");
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

pub(super) fn run_list_meals(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let (from, to) = bounded(ctx, args, 2, MAX_REPORT_DAYS)?;
    let frame = Frame::read(ctx)?;
    let (start, end) = instants(from, to, &frame.zone)?;
    let mut meals = ctx.vault.list_meals(start, end)?;
    meals.sort_by_key(|m| std::cmp::Reverse(m.at));
    let limit = args.limit() as usize;
    let total = meals.len();
    meals.truncate(limit);
    let from_lookup = lookup_foods(ctx, &meals)?;
    let rows: Vec<Value> = meals.iter().map(|m| frame.meal(m, &from_lookup)).collect();
    let mut out = json!({
        "from": from.to_string(),
        "to": to.to_string(),
        "total": total,
        "count": rows.len(),
        "meals": rows,
    });
    if total > limit {
        out["more"] = json!(true);
    }
    Ok(out)
}

/// The mean of a set of nutrients: each field, optional field and micro sum
/// divided by how many there are.
fn mean_nutrients<'a>(all: impl IntoIterator<Item = &'a Nutrients>) -> Nutrients {
    let values: Vec<&Nutrients> = all.into_iter().collect();
    if values.is_empty() {
        return Nutrients::default();
    }
    let n = values.len() as f64;
    let mut total = nutrition::sum(values);
    total.kcal /= n;
    total.protein_g /= n;
    total.carbs_g /= n;
    total.fat_g /= n;
    let divide = |value: &mut Option<f64>| {
        if let Some(value) = value {
            *value /= n;
        }
    };
    divide(&mut total.fiber_g);
    divide(&mut total.sugar_g);
    divide(&mut total.sat_fat_g);
    divide(&mut total.sodium_mg);
    for value in total.extra.values_mut() {
        *value /= n;
    }
    total
}

pub(super) fn run_nutrition_report(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let (from, to) = bounded(ctx, args, 6, MAX_REPORT_DAYS)?;
    let frame = Frame::read(ctx)?;
    let days = ctx.vault.health_nutrition(from, to, ctx.tz)?;
    let rows: Vec<Value> = days
        .iter()
        .map(|d| {
            let mut m = Map::new();
            m.insert("date".into(), json!(d.date.to_string()));
            m.insert("meals".into(), json!(d.meals));
            if d.unfilled > 0 {
                m.insert("meals_not_counted_yet".into(), json!(d.unfilled));
            }
            m.insert("logged".into(), frame.nutrients(&d.logged));
            if d.supplement_doses > 0 {
                m.insert("supplements".into(), frame.nutrients(&d.supplements));
                m.insert("supplement_doses".into(), json!(d.supplement_doses));
            }
            if d.imported.kcal > 0.0 {
                m.insert("from_other_apps".into(), frame.nutrients(&d.imported));
            }
            Value::Object(m)
        })
        .collect();
    let counted: Vec<&NutritionDay> = days.iter().filter(|d| d.items > 0).collect();
    let items: u32 = days.iter().map(|d| d.items).sum();
    let with_micros: u32 = days.iter().map(|d| d.items_with_micros).sum();
    let mut out = json!({
        "from": from.to_string(),
        "to": to.to_string(),
        "targets": frame.targets(),
        "days": rows,
        "items": items,
        "items_with_micros": with_micros,
    });
    if items > 0 && with_micros * 5 < items * 4 {
        out["coverage"] = json!(format!(
            "only {with_micros} of {items} foods logged had vitamins and minerals; the rest are \
             not counted"
        ));
    }
    if !counted.is_empty() {
        let average = mean_nutrients(counted.iter().map(|d| &d.logged));
        let supplement_average = mean_nutrients(counted.iter().map(|d| &d.supplements));
        let values = frame.settings.daily_values(frame.today);
        let over: Vec<Value> = MICROS
            .iter()
            .filter_map(|micro| {
                let food = average.extra.get(micro.key).copied().unwrap_or(0.0);
                let supplements = supplement_average.extra.get(micro.key).copied().unwrap_or(0.0);
                let amount = micros::over_upper(micro.key, food, supplements, values)?;
                Some(json!({
                    "nutrient": micro.key,
                    "label": micro.label,
                    "unit": micro.unit,
                    "amount": two_sig(amount),
                }))
            })
            .collect();
        if !over.is_empty() {
            out["over_upper"] = json!(over);
        }
        out["average_over_days_with_meals"] = frame.nutrients(&average);
        out["supplements_over_days_with_meals"] = frame.nutrients(&supplement_average);
        out["days_with_meals"] = json!(counted.len());
    }
    Ok(out)
}

pub(super) fn run_meal_response(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let id: MealId = args.id("meal_id", "meal")?;
    let frame = Frame::read(ctx)?;
    let r = ctx.vault.meal_response(id)?;
    let metric = Metric::BloodGlucose;
    let unit = frame.unit(metric);
    let mut out = Map::new();
    out.insert("meal_id".into(), json!(r.meal_id.to_string()));
    out.insert("unit".into(), json!(unit));
    out.insert("carbs_g".into(), json!(round(r.carbs_g, 1)));
    put(&mut out, "baseline", r.baseline.map(|v| frame.convert(metric, v)));
    put(&mut out, "peak", r.peak.map(|v| frame.convert(metric, v)));
    put(&mut out, "peak_after_minutes", r.peak_after_min);
    put(&mut out, "rise", r.rise.map(|v| frame.convert(metric, v)));
    put(&mut out, "back_near_baseline_after_minutes", r.recovered_after_min);
    // The area is in glucose-unit minutes; the conversion is a scale, so it
    // converts the same way a single value does.
    put(
        &mut out,
        "area_above_baseline_2h",
        r.iauc.map(|v| round(units::from_canonical(metric, v, &unit), 0)),
    );
    let curve: Vec<Value> = thinned(&r.points, CURVE_POINTS)
        .iter()
        .map(|p| json!({ "at": frame.clock(p.start), "value": frame.convert(metric, p.value) }))
        .collect();
    if curve.is_empty() {
        out.insert(
            "note".into(),
            json!("There were no glucose readings around that meal to work from."),
        );
    } else {
        out.insert("curve".into(), json!(curve));
    }
    Ok(Value::Object(out))
}

pub(super) fn run_visit_facts(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let until = args.opt_date("until")?.unwrap_or(ctx.today);
    let since = match args.opt_date("since")? {
        Some(since) => since,
        None => until.checked_sub(jiff::Span::new().days(90)).unwrap_or(until),
    };
    if until < since {
        return Err(args.bad("`until` is before `since`"));
    }
    if i64::from((until - since).get_days()) + 1 > jatayu_core::health::MAX_RANGE_DAYS {
        return Err(args.bad(format!("at most {} days", jatayu_core::health::MAX_RANGE_DAYS)));
    }
    let condition = match args.opt_str("condition") {
        Some(raw) => Some(find_condition(ctx, args, raw)?),
        None => None,
    };
    let frame = Frame::read(ctx)?;
    let facts = ctx.vault.visit_facts(condition.map(|c| c.id), since, until, ctx.tz)?;
    let units_by_code = lab_units(ctx)?;
    let conditions = ctx.vault.list_conditions()?;

    let mut out = Map::new();
    out.insert("since".into(), json!(facts.since.to_string()));
    out.insert("until".into(), json!(facts.until.to_string()));
    out.insert(
        "conditions".into(),
        json!(
            facts
                .conditions
                .iter()
                .map(|r| frame.condition_report(r, &units_by_code))
                .collect::<Vec<_>>()
        ),
    );
    out.insert(
        "medications".into(),
        json!(
            facts.medications.iter().map(|m| frame.medication(m, &conditions)).collect::<Vec<_>>()
        ),
    );
    let changes: Vec<Value> = facts
        .medication_changes
        .iter()
        .map(|(name, change)| {
            let mut m = Map::new();
            m.insert("medication".into(), json!(name));
            m.insert("on".into(), json!(change.on.to_string()));
            m.insert("dose".into(), json!(round(change.dose, 2)));
            put_text(&mut m, "strength", &change.strength);
            put_text(&mut m, "note", &change.note);
            Value::Object(m)
        })
        .collect();
    out.insert("dose_changes_in_the_period".into(), json!(changes));
    out.insert(
        "labs".into(),
        json!(facts.labs.iter().take(MAX_LIMIT as usize).map(|l| frame.lab(l)).collect::<Vec<_>>()),
    );
    out.insert(
        "allergies".into(),
        json!(facts.allergies.iter().map(allergy_json).collect::<Vec<_>>()),
    );
    if let Some(glucose) = &facts.glucose {
        out.insert("glucose".into(), Value::Object(frame.glucose_summary(glucose)));
    }
    out.insert(
        "latest".into(),
        json!(facts.latest.iter().map(|l| frame.latest(l)).collect::<Vec<_>>()),
    );
    put(
        &mut out,
        "weight_change",
        facts.weight_change_kg.map(|kg| frame.quantity(Metric::Weight, kg)),
    );
    put(&mut out, "average_sleep_minutes", facts.mean_sleep_min.map(|m| round(m, 0)));
    put(&mut out, "average_daily_steps", facts.mean_steps.map(|s| round(s, 0)));
    Ok(Value::Object(out))
}

#[cfg(test)]
mod tests {

    use super::*;

    #[test]
    fn composition_standing_words_and_ranges_are_plain() {
        assert_eq!(body_standing_word(Standing::Below), "low");
        assert_eq!(body_standing_word(Standing::Within), "healthy");
        assert_eq!(body_standing_word(Standing::Above), "raised");
        assert_eq!(body_standing_word(Standing::WellAbove), "high");
        assert_eq!(lean_mass_index_standing_word(Standing::Within), "typical");
        assert_eq!(lean_mass_index_standing_word(Standing::Above), "above typical");
        assert_eq!(
            composition_range("healthy", 11.0, 21.0, "%", "Men 40–59"),
            "healthy 11–21 % (men 40–59)"
        );
        assert_eq!(
            composition_range("healthy", 0.4, 0.5, "ratio", "Adults"),
            "healthy 0.4–0.5 ratio (adults)"
        );
        assert_eq!(
            composition_range("typical", 17.0, 22.0, "kg/m²", "Men"),
            "typical 17–22 kg/m² (men)"
        );
    }
}

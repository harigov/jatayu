//! What code counts of how somebody's days go, told as numbers beside the
//! learned lines and never as one: "9 evening sessions planned and 2 done" is
//! a fact, and "keep evenings clear" is a judgement about it.

use jiff::civil::Weekday;

use super::PartOfDay;
use super::cases::weekday_name;

/// How many weeks back the numbers look.
pub const WEEKS: i32 = 6;

/// Fewest planned in one place for its share to say anything.
const AT_LEAST: u32 = 3;

/// Sessions planned and done on one weekday, in one part of the day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slot {
    pub weekday: Weekday,
    /// `None` for one that had a day and no time.
    pub part: Option<PartOfDay>,
    pub planned: u32,
    pub done: u32,
}

/// Six weeks, counted. See `Vault::plan_numbers`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlanNumbers {
    /// Sessions towards goals, by when they were planned for.
    pub sessions: Vec<Slot>,
    /// Tasks given a day, counted once for each day they were given, and how
    /// many were done by the end of it.
    pub tasks_planned: u32,
    pub tasks_done: u32,
}

impl PlanNumbers {
    /// Count one session planned for `weekday`, at `part` if it had a time.
    pub fn session(&mut self, weekday: Weekday, part: Option<PartOfDay>, done: bool) {
        let here = |s: &&mut Slot| s.weekday == weekday && s.part == part;
        match self.sessions.iter_mut().find(here) {
            Some(slot) => {
                slot.planned += 1;
                slot.done += u32::from(done);
            }
            None => {
                let done = u32::from(done);
                self.sessions.push(Slot { weekday, part, planned: 1, done });
            }
        }
    }

    /// In lines for a prompt; `None` when there is too little to say anything.
    pub fn render(&self) -> Option<String> {
        let mut out: Vec<String> = Vec::new();
        for part in PartOfDay::ALL.into_iter().map(Some).chain([None]) {
            let slots = || self.sessions.iter().filter(move |s| s.part == part);
            let planned: u32 = slots().map(|s| s.planned).sum();
            let done: u32 = slots().map(|s| s.done).sum();
            if planned < AT_LEAST {
                continue;
            }
            let mut days: Vec<&Slot> = slots().filter(|s| s.planned >= AT_LEAST).collect();
            days.sort_by_key(|s| s.weekday.to_monday_zero_offset());
            let days: Vec<String> = days
                .iter()
                .map(|s| format!("{} {} of {}", weekday_name(s.weekday), s.done, s.planned))
                .collect();
            let when =
                part.map_or("with a day and no time".into(), |p| format!("in the {}", p.words()));
            let by_day =
                if days.is_empty() { String::new() } else { format!(" ({})", days.join(", ")) };
            out.push(format!("Sessions {when}: {done} done of {planned} planned{by_day}"));
        }
        if self.tasks_planned >= AT_LEAST {
            out.push(format!(
                "Tasks given a day: {} done by the end of it, of {}",
                self.tasks_done, self.tasks_planned
            ));
        }
        (!out.is_empty()).then(|| {
            let lines: Vec<String> = out.iter().map(|l| format!("- {l}")).collect();
            format!("Counted over the last {WEEKS} weeks:\n{}", lines.join("\n"))
        })
    }
}

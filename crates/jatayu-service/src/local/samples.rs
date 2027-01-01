//! What a decision model is timed with: a handful of made-up messages against
//! the categories Settings → Mail starts with. Also what the real-model
//! test in `tests/decide_real.rs` checks a model's answers against.

use crate::decision::ChoiceOption;
use jatayu_models::local::decide::Timing;

/// [`crate::mail::sort`]'s own question.
pub const INSTRUCTIONS: &str = crate::mail::sort::INSTRUCTIONS;

/// The starting categories, as mail sorting asks with them.
pub fn categories() -> Vec<ChoiceOption> {
    jatayu_core::mail::MailSorting::default()
        .categories
        .into_iter()
        .map(|c| ChoiceOption { name: c.name, description: c.description })
        .collect()
}

/// A message as mail sorting shows one to the model -- the text half of
/// `mailsort`'s own content, built by the same function, so that what is
/// timed and checked here is what is sent: the app's records first, the
/// sender's words last, the excerpt (the body) on one line, and no snippet.
/// `to_you` is how it was addressed -- `to`, `cc`, or anything else for
/// neither -- and is spelt the way mail sorting spells it.
pub fn message(from: &str, to_you: &str, subject: &str, body: &str, known: bool) -> String {
    let to_you = match to_you {
        "to" => "directly",
        "cc" => "cc",
        _ => crate::mail::followup::NOT_BY_NAME,
    };
    crate::mail::sort::content(from, to_you, subject, "", body, 1, known, false).text
}

/// Six messages, one for each of the starting categories but Other,
/// with the category each belongs in.
pub fn labelled() -> Vec<(&'static str, String)> {
    vec![
        (
            "Priority",
            message(
                "Petra Natarajan <petra@acme-legal.com>",
                "to",
                "Contract redlines -- need your sign-off by Thursday",
                "Hi, I've attached the final redlines. Could you review clause 7 and confirm \
                 you're happy to sign before Thursday's deadline? We can't file without it.",
                true,
            ),
        ),
        (
            "People",
            message(
                "Sam Okafor <sam.okafor@gmail.com>",
                "to",
                "Photos from the weekend",
                "Great seeing you on Saturday! Here are the photos from the hike. The one at \
                 the summit came out really well.",
                true,
            ),
        ),
        (
            "Newsletters",
            message(
                "The Morning Brew <crew@morningbrew.com>",
                "neither",
                "Markets rally as rates hold steady",
                "Good morning. Here's what you need to know today: stocks climbed, the Fed \
                 held rates, and three stories we're reading. Unsubscribe | View in browser",
                false,
            ),
        ),
        (
            "Receipts",
            message(
                "Amazon.com <auto-confirm@amazon.com>",
                "to",
                "Your order #112-4470211 has shipped",
                "Your package with 2 items is on its way. Order total: $48.17. Track your \
                 package. Arriving Tuesday.",
                false,
            ),
        ),
        (
            "Notifications",
            message(
                "GitHub <noreply@github.com>",
                "to",
                "[jatayu] CI run failed on main",
                "The workflow Check failed for commit 4f2a9c1. View the run for details. \
                 You are receiving this because you are subscribed to this repository.",
                false,
            ),
        ),
        (
            "Pitches",
            message(
                "Jordan Reeves <jordan@growthloop.io>",
                "to",
                "Quick question about your roadmap?",
                "Hi there, I came across your company and thought we could help you cut \
                 your cloud costs by 30%. Do you have 15 minutes next week for a quick \
                 call? Just following up on my note from Tuesday.",
                false,
            ),
        ),
    ]
}

pub fn messages() -> Vec<String> {
    labelled().into_iter().map(|(_, m)| m).collect()
}

/// The questions Settings times a model with.
pub fn timing() -> Timing {
    Timing { instructions: INSTRUCTIONS.to_string(), options: categories(), states: messages() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sample_category_is_one_of_the_starting_categories() {
        let names: Vec<String> = categories().into_iter().map(|c| c.name).collect();
        for (want, _) in labelled() {
            assert!(names.iter().any(|n| n == want), "{want} is not a starting category");
        }
    }
}

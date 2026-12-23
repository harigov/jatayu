//! Ready-made skills that ship with the app.
//!
//! Each is a Markdown file in `crates/jatayu-core/skills/`, compiled in with
//! `include_str!`: a front matter block with the skill's `name` and
//! `description`, then the instructions themselves.
//!
//! Every one is switched on from the start, with nothing to add. The vault
//! holds no record of one until the person switches it off or edits it:
//! [`with_ready_made`] lays the shipped ones over what the vault has saved,
//! which is what [`Vault::skills`](crate::vault::Vault::skills) answers with.
//! So a release that improves one improves it for everybody, and only a
//! person's own edit stops theirs following.
//!
//! A saved one carries the file's slug in [`Skill::from_library`], which is
//! how it is found again -- not its name, which the person may change and a
//! later release may too. It carries a [`fingerprint`] of the shipped text as
//! well, in [`Skill::shipped_text`]: while its own words still match that, the
//! person has not edited it, and it is given each release's text as it comes.
//! A ready-made skill cannot be
//! deleted, only switched off: there would be nothing left to say it was
//! ever unwanted, and it would be back the next time anybody looked.
//!
//! A skill the person wrote by hand under a shipped skill's name is theirs:
//! it is never taken for the shipped one or written over, and the shipped
//! one steps aside for it, saved or not, until one of them is renamed (two
//! skills of one name would leave `read_skill` unable to tell them apart).
//!
//! Where a file adapts a published prompt, the source and its licence are in
//! `skills/README.md` and the repository's `THIRD-PARTY-NOTICES.md`, not in
//! the file: everything after the front matter is read to the model, and a
//! credit line there would be paid for on every turn that loads it.

use std::sync::LazyLock;

use jiff::Timestamp;

use super::Skill;
use crate::error::{Error, Result};
use crate::id::SkillId;

/// One ready-made skill, as shipped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibrarySkill {
    /// The file's stem -- `decision-making` -- which is how Settings asks
    /// for one. Stable across releases even if the display name changes.
    pub slug: &'static str,
    pub name: String,
    pub description: String,
    pub instructions: String,
}

/// Every shipped file, by slug. Adding a skill is a new file plus a line
/// here; the tests below hold each one to [`Skill::validate`].
const FILES: &[(&str, &str)] = &[
    ("socratic-tutor", include_str!("../../skills/socratic-tutor.md")),
    ("decision-making", include_str!("../../skills/decision-making.md")),
    ("exercise-coaching", include_str!("../../skills/exercise-coaching.md")),
    ("health-coach", include_str!("../../skills/health-coach.md")),
    ("nutrition-coach", include_str!("../../skills/nutrition-coach.md")),
    ("meal-planning", include_str!("../../skills/meal-planning.md")),
    ("financial-coach", include_str!("../../skills/financial-coach.md")),
    ("reading-goals", include_str!("../../skills/reading-goals.md")),
    ("family-time", include_str!("../../skills/family-time.md")),
    ("planning", include_str!("../../skills/planning.md")),
];

/// The [`fingerprint`]s of every text shipped while a copy did not record
/// which one it was made from. A copy with none recorded that still says one
/// of these was never edited. Closed: nothing is ever added to it.
const BEFORE_RECORDED: &[&str] = &[
    // decision-making
    "3fbaff5e0122175e",
    // exercise-coaching
    "f77732122dc7b38b",
    "03bde24439b77255",
    "629ac89135d33b7f",
    // family-time
    "bbf18aca9c4b0d85",
    "e24dabdfdf6166a4",
    // financial-coach
    "3311e731ba859353",
    // health-coach
    "3ee7860502b4facd",
    // meal-planning
    "82cabe6cbba67a32",
    "7e102d96a90c320d",
    // nutrition-coach
    "34b7f2696bfa7ee1",
    // reading-goals
    "5c8755d2ad485b9e",
    "a71319163b5eb58e",
    // socratic-tutor
    "ecf24e8c24f054af",
];

/// The files, parsed once. One that does not parse is left out and logged
/// rather than panicking a running service -- the tests below are what keep
/// that from happening.
static LIBRARY: LazyLock<Vec<LibrarySkill>> = LazyLock::new(|| {
    FILES
        .iter()
        .filter_map(|(slug, text)| {
            parse(slug, text)
                .inspect_err(|e| tracing::error!("ready-made skill skills/{slug}.md: {e}"))
                .ok()
        })
        .collect()
});

/// Every ready-made skill, in the order Settings lists them.
pub fn library() -> &'static [LibrarySkill] {
    &LIBRARY
}

/// The ready-made skill with this slug, if there is one.
pub fn find(slug: &str) -> Option<&'static LibrarySkill> {
    library().iter().find(|s| s.slug == slug)
}

/// Whether two skill names are the same name, as the assistant's skill tools
/// judge it: case and surrounding whitespace aside, in any script.
pub fn same_name(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

impl LibrarySkill {
    /// The id this skill has in every vault: made from its slug, because a
    /// goal's plan or a proposal may name it before the vault holds any
    /// record of it, and has to find the same one afterwards.
    pub fn id(&self) -> SkillId {
        let hash = blake3::hash(format!("jatayu ready-made skill {}", self.slug).as_bytes());
        let mut bytes = [0; 16];
        bytes.copy_from_slice(&hash.as_bytes()[..16]);
        SkillId(uuid::Builder::from_custom_bytes(bytes).into_uuid())
    }

    /// This skill as everybody has it until they change something: switched
    /// on, following the shipped text, and dated to the epoch, since nobody
    /// here made it or touched it on any day -- see [`never_saved`].
    pub fn to_skill(&self) -> Skill {
        Skill {
            id: self.id(),
            name: self.name.clone(),
            description: self.description.clone(),
            instructions: self.instructions.clone(),
            enabled: true,
            from_library: Some(self.slug.to_string()),
            shipped_text: Some(fingerprint(&self.name, &self.description, &self.instructions)),
            created_at: Timestamp::UNIX_EPOCH,
            updated_at: Timestamp::UNIX_EPOCH,
        }
    }

    /// Put this skill's shipped text into `skill`, keeping its id, its
    /// switch and when it was made.
    pub fn apply_to(&self, skill: &mut Skill) {
        skill.name = self.name.clone();
        skill.description = self.description.clone();
        skill.instructions = self.instructions.clone();
    }

    /// The person's copy of this one, if it is among `skills`.
    pub fn added<'a>(&self, skills: &'a [Skill]) -> Option<&'a Skill> {
        skills.iter().find(|s| s.from_library.as_deref() == Some(self.slug))
    }

    /// Another skill already going by this one's name, which this one steps
    /// aside for.
    pub fn name_taken_by<'a>(&self, skills: &'a [Skill]) -> Option<&'a Skill> {
        skills.iter().find(|s| {
            s.from_library.as_deref() != Some(self.slug) && same_name(&s.name, &self.name)
        })
    }

    /// Whether `skill` still says exactly what this one ships with.
    pub fn unchanged(&self, skill: &Skill) -> bool {
        skill.name == self.name
            && skill.description == self.description
            && skill.instructions == self.instructions
    }
}

/// A short name for one exact text of a skill: what a copy keeps to say which
/// it was made from.
fn fingerprint(name: &str, description: &str, instructions: &str) -> String {
    let text = [name, description, instructions].join("\0");
    blake3::hash(text.as_bytes()).to_hex()[..16].to_string()
}

/// Whether nobody has edited `copy`, a saved copy of a shipped skill: it
/// still says what some release shipped, so it takes this release's text.
fn untouched(copy: &Skill) -> bool {
    let says = fingerprint(&copy.name, &copy.description, &copy.instructions);
    match &copy.shipped_text {
        Some(shipped) => *shipped == says,
        None => BEFORE_RECORDED.contains(&says.as_str()),
    }
}

/// The shipped skill `skill` is a copy of, or `None` for one the person or
/// the assistant wrote -- and for a copy of one a release has since dropped,
/// which is an ordinary skill from then on.
pub fn shipped_as(skill: &Skill) -> Option<&'static LibrarySkill> {
    skill.from_library.as_deref().and_then(find)
}

/// Whether `skill` is a ready-made one this vault holds no record of, so its
/// dates mean nothing.
pub fn never_saved(skill: &Skill) -> bool {
    skill.from_library.is_some() && skill.updated_at == Timestamp::UNIX_EPOCH
}

/// Refuse to delete a ready-made skill, in words that say what to do
/// instead. See the module docs for why.
pub fn refuse_deleting(skill: &Skill) -> Result<()> {
    if shipped_as(skill).is_some() {
        return Err(Error::Invalid(format!(
            "{:?} comes with Jatayu, so it cannot be deleted. It can be switched off in \
             Settings \u{2192} Skills.",
            skill.name
        )));
    }
    Ok(())
}

/// `skill` as it should be saved: a copy of a shipped one marked with the
/// shipped text of this release, and dated from now rather than the epoch.
pub fn to_save(skill: &Skill) -> Skill {
    let mut skill = skill.clone();
    skill.shipped_text =
        shipped_as(&skill).map(|s| fingerprint(&s.name, &s.description, &s.instructions));
    if skill.from_library.is_some() && skill.created_at == Timestamp::UNIX_EPOCH {
        skill.created_at = skill.updated_at;
    }
    skill
}

/// Every skill there is to use: `saved` -- what the vault holds -- with the
/// ready-made ones laid over it. The person's own come first, as saved, then
/// the ready-made in [`library`] order, so switching one off does not move it.
///
/// A saved copy nobody edited is given today's text; an edited one keeps the
/// person's. One with no copy saved is there anyway, switched on. Either way
/// it is left out while a skill of the person's own has its name. A second
/// copy of the same one, which earlier releases could leave behind, is an
/// ordinary skill, so that it can be deleted.
pub fn with_ready_made(saved: Vec<Skill>) -> Vec<Skill> {
    let mut copies: Vec<Skill> = Vec::new();
    let mut all: Vec<Skill> = Vec::new();
    for mut skill in saved {
        let Some(shipped) = shipped_as(&skill) else {
            all.push(skill);
            continue;
        };
        if shipped.added(&copies).is_some() {
            skill.from_library = None;
            skill.shipped_text = None;
            all.push(skill);
            continue;
        }
        if untouched(&skill) {
            let current = shipped.to_skill();
            skill = Skill {
                id: skill.id,
                enabled: skill.enabled,
                created_at: skill.created_at,
                updated_at: skill.updated_at,
                ..current
            };
        }
        copies.push(skill);
    }
    let own = all.len();
    for shipped in library() {
        let skill = shipped.added(&copies).cloned().unwrap_or_else(|| shipped.to_skill());
        let mut others = all[..own].iter().chain(copies.iter().filter(|c| c.id != skill.id));
        // Two copies with one name are left as they are: hiding both would
        // help nobody.
        let taken = others.any(|s| {
            same_name(&s.name, &skill.name) && (s.from_library.is_none() || never_saved(&skill))
        });
        if !taken {
            all.push(skill);
        }
    }
    all
}

/// The one of `skills` that `id` means: the skill with that id or, when it
/// is a ready-made one that has stepped aside, the one that took its name.
pub fn by_id(skills: &[Skill], id: SkillId) -> Option<&Skill> {
    skills.iter().find(|s| s.id == id).or_else(|| {
        let shipped = library().iter().find(|s| s.id() == id)?;
        shipped.name_taken_by(skills)
    })
}

fn parse(slug: &'static str, text: &str) -> std::result::Result<LibrarySkill, String> {
    // A checkout with `core.autocrlf` (Windows) compiles CRLF in.
    let text = text.replace("\r\n", "\n");
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let rest = text.strip_prefix("---\n").ok_or("must open with a `---` front matter line")?;
    let (head, body) =
        rest.split_once("\n---\n").ok_or("front matter must close with a `---` line")?;
    let mut name = None;
    let mut description = None;
    for line in head.lines().filter(|l| !l.trim().is_empty()) {
        let (key, value) =
            line.split_once(':').ok_or_else(|| format!("not `key: value`: {line}"))?;
        let value = value.trim().to_string();
        match key.trim() {
            "name" => name = Some(value),
            "description" => description = Some(value),
            other => return Err(format!("unknown front matter key `{other}`")),
        }
    }
    Ok(LibrarySkill {
        slug,
        name: name.ok_or("front matter has no `name`")?,
        description: description.ok_or("front matter has no `description`")?,
        instructions: body.trim().to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shipped_skill_parses_and_is_a_valid_skill() {
        for s in library() {
            s.to_skill().validate().unwrap_or_else(|e| panic!("skills/{}.md: {e}", s.slug));
        }
    }

    #[test]
    fn slugs_and_names_are_unique() {
        let all = library();
        for (i, a) in all.iter().enumerate() {
            for b in &all[i + 1..] {
                assert_ne!(a.slug, b.slug);
                assert!(!same_name(&a.name, &b.name), "two skills are called {}", a.name);
            }
        }
    }

    #[test]
    fn every_file_in_the_folder_is_listed() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("skills");
        let mut on_disk: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .filter_map(|e| {
                let p = e.unwrap().path();
                let stem = p.file_stem()?.to_str()?.to_string();
                (p.extension()? == "md" && stem != "README").then_some(stem)
            })
            .collect();
        on_disk.sort();
        let mut listed: Vec<String> = FILES.iter().map(|(s, _)| s.to_string()).collect();
        listed.sort();
        assert_eq!(on_disk, listed, "add the new file to FILES");
    }

    /// A skill that sends the model to a tool that was renamed or never
    /// existed costs a failed step every time it is followed. Anything in
    /// backticks written like a tool -- lower case, with an underscore -- has
    /// to be one, or be listed here as something else.
    #[test]
    fn every_tool_a_skill_names_exists() {
        // Declared by the service and in its core, so the catalogue here does
        // not know them.
        const SERVICE_CORE: &[&str] =
            &["web_search", "read_web_page", "get_weather", "load_tools", "read_own_journal"];
        // Arguments and fields of the tools, not tools.
        const FIELDS: &[&str] = &["avoid_loading", "due_only", "filled_from"];
        for s in library() {
            for word in s.instructions.split('`').skip(1).step_by(2) {
                let like_a_tool =
                    word.contains('_') && word.chars().all(|c| c.is_ascii_lowercase() || c == '_');
                assert!(
                    !like_a_tool
                        || crate::agent::tools::find(word).is_some()
                        || crate::agent::tools::kit_of(word).is_some()
                        || SERVICE_CORE.contains(&word)
                        || FIELDS.contains(&word),
                    "skills/{}.md names `{word}`, which is not a tool",
                    s.slug
                );
            }
        }
    }

    #[test]
    fn front_matter_is_read_and_the_body_is_the_instructions() {
        let s = parse(
            "x",
            "---\nname: Plan a trip\ndescription: Use when asked.\n---\n\n# Steps\n1. Go.\n",
        )
        .unwrap();
        assert_eq!(s.name, "Plan a trip");
        assert_eq!(s.description, "Use when asked.");
        assert_eq!(s.instructions, "# Steps\n1. Go.");
    }

    #[test]
    fn windows_line_endings_read_the_same() {
        let unix = parse("x", "---\nname: a\ndescription: b\n---\n\nline one\nline two\n").unwrap();
        let crlf =
            parse("x", "---\r\nname: a\r\ndescription: b\r\n---\r\n\r\nline one\r\nline two\r\n")
                .unwrap();
        assert_eq!(unix, crlf);
    }

    #[test]
    fn a_file_without_front_matter_or_with_an_unknown_key_is_refused() {
        assert!(parse("x", "# Steps").is_err());
        assert!(parse("x", "---\nname: a\ndescription: b\nversion: 2\n---\nbody").is_err());
        assert!(parse("x", "---\nname: a\n---\nbody").is_err());
    }

    #[test]
    fn a_copy_is_found_by_its_slug_even_renamed_and_edits_are_noticed() {
        let shipped = &library()[0];
        let mut mine = shipped.to_skill();
        mine.name = "My own name for it".into();
        let mine = [mine];
        let found = shipped.added(&mine).expect("found by slug");
        assert!(!shipped.unchanged(found), "a new name is an edit");
        assert!(shipped.name_taken_by(&mine).is_none());
        let mut edited = shipped.to_skill();
        assert!(shipped.unchanged(&edited));
        edited.instructions.push_str("\nOne more step.");
        assert!(!shipped.unchanged(&edited));
    }

    #[test]
    fn a_hand_written_skill_of_the_same_name_is_not_a_copy_but_takes_the_name() {
        let shipped = &library()[0];
        let mine = [Skill {
            description: "Mine.".into(),
            instructions: "My own process.".into(),
            ..Skill::new(format!("  {}  ", shipped.name.to_uppercase()))
        }];
        assert!(shipped.added(&mine).is_none());
        assert!(shipped.name_taken_by(&mine).is_some());
    }

    /// A saved copy as today's release would write it.
    fn saved(shipped: &LibrarySkill, change: impl FnOnce(&mut Skill)) -> Skill {
        let mut skill = shipped.to_skill();
        change(&mut skill);
        skill.updated_at = Timestamp::now();
        to_save(&skill)
    }

    #[test]
    fn every_shipped_skill_is_on_with_nothing_saved() {
        let all = with_ready_made(Vec::new());
        assert_eq!(all.len(), library().len());
        for (skill, shipped) in all.iter().zip(library()) {
            assert!(skill.enabled && never_saved(skill) && shipped.unchanged(skill));
            assert_eq!(skill.id, shipped.id());
        }
        let ids: std::collections::HashSet<_> = all.iter().map(|s| s.id).collect();
        assert_eq!(ids.len(), all.len(), "each has its own id");
        assert_eq!(all, with_ready_made(Vec::new()), "and the same one every time");
    }

    /// Plans keep this id, so it may never change.
    #[test]
    fn an_id_is_fixed_by_the_slug() {
        let id = find("socratic-tutor").unwrap().id().to_string();
        assert_eq!(id, "e8c83bfc-15d3-89d4-ab67-4226c1c71fba");
    }

    /// `skill` as the release that shipped `text` would have saved it.
    fn when_it_said(text: &str, skill: Skill) -> Skill {
        let mut skill = Skill { name: format!("Was {text}"), instructions: text.into(), ..skill };
        skill.shipped_text =
            Some(fingerprint(&skill.name, &skill.description, &skill.instructions));
        skill
    }

    #[test]
    fn one_switched_off_stays_off_in_its_place_and_follows_the_shipped_text() {
        let shipped = &library()[1];
        let off = saved(shipped, |s| s.enabled = false);
        assert!(!never_saved(&off) && off.created_at == off.updated_at);

        let all = with_ready_made(vec![when_it_said("an earlier text", off.clone())]);
        assert_eq!(all.len(), library().len());
        assert_eq!(all[1], off, "today's words, and still off");
    }

    #[test]
    fn an_edited_one_keeps_the_persons_words() {
        let shipped = &library()[0];
        for change in [
            (|s| s.instructions = "My way.".into()) as fn(&mut Skill),
            |s| s.name = "Tutor".into(),
            |s| s.description = "Use when I say so.".into(),
        ] {
            let mine = saved(shipped, change);
            let all = with_ready_made(vec![mine.clone()]);
            assert_eq!(all.len(), library().len());
            assert_eq!(all[0], mine);
            assert!(!shipped.unchanged(&all[0]), "so that Settings says it differs");
        }
    }

    /// A copy from before anything recorded which text it was made from.
    #[test]
    fn a_copy_added_by_an_earlier_release_follows_unless_it_was_edited() {
        // One whose words are still those of that release.
        let shipped = find("decision-making").unwrap();
        let old =
            Skill { shipped_text: None, enabled: false, id: SkillId::new(), ..shipped.to_skill() };
        assert!(untouched(&old), "an old copy, even one switched off since");
        assert!(!untouched(&Skill { instructions: "My way.".into(), ..old }));
    }

    #[test]
    fn a_second_copy_of_one_is_an_ordinary_skill() {
        let first = saved(&library()[3], |s| s.id = SkillId::new());
        let second = Skill { id: SkillId::new(), ..first.clone() };
        let all = with_ready_made(vec![first.clone(), second.clone()]);
        assert_eq!((all[0].id, all.len()), (second.id, library().len()));
        assert!(refuse_deleting(&all[0]).is_ok());
        // Once it is gone, the first is there again.
        assert_eq!(library()[3].added(&with_ready_made(vec![first.clone()])), Some(&first));
    }

    #[test]
    fn a_saved_copy_steps_aside_for_the_persons_own_too() {
        let shipped = &library()[2];
        let copy = saved(shipped, |s| s.instructions = "My way.".into());
        let mut own = Skill::new(shipped.name.clone());
        let all = with_ready_made(vec![copy.clone(), own.clone()]);
        assert!(shipped.added(&all).is_none());
        assert_eq!(by_id(&all, copy.id), Some(&own), "a plan that named it finds theirs");
        assert_eq!(by_id(&all, SkillId::new()), None);
        // Renamed, both are there again, the copy as it was.
        own.name = "Mine".into();
        let all = with_ready_made(vec![copy.clone(), own]);
        assert_eq!(shipped.added(&all), Some(&copy));
    }

    #[test]
    fn the_persons_own_come_first_and_one_of_the_same_name_replaces_the_shipped() {
        let shipped = &library()[2];
        let mine = Skill::new(shipped.name.to_uppercase());
        let other = Skill::new("Plan a trip");
        let all = with_ready_made(vec![mine.clone(), other.clone()]);
        assert_eq!(all[..2], [mine, other]);
        assert_eq!(all.len(), 2 + library().len() - 1);
        assert!(shipped.added(&all).is_none());
    }

    #[test]
    fn a_copy_of_one_no_longer_shipped_is_an_ordinary_skill() {
        let orphan = Skill { from_library: Some("dropped".into()), ..Skill::new("Dropped") };
        assert_eq!(with_ready_made(vec![orphan.clone()])[0], orphan);
        assert!(refuse_deleting(&orphan).is_ok());
        assert!(refuse_deleting(&library()[0].to_skill()).is_err());
        assert_eq!(to_save(&orphan).shipped_text, None);
    }

    #[test]
    fn names_compare_in_any_script() {
        assert!(same_name(" Équipe ", "équipe"));
        assert!(!same_name("Plan a trip", "Plan a trip home"));
    }
}

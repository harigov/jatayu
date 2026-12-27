//! Telling a person's name from what else is written where it belongs.

/// What installers and images leave in place of a name.
const PLACEHOLDERS: [&str; 12] = [
    "user",
    "default user",
    "root",
    "ubuntu",
    "debian",
    "admin",
    "administrator",
    "pi",
    "guest",
    "owner",
    "live user",
    "live session user",
];

/// The name in `gecos`, a `passwd` entry's comment field, whose first part
/// before a comma is the full name. `None` when it is empty, a placeholder,
/// or only `login` again, none of which is anything to call somebody.
pub fn name(gecos: &str, login: &str) -> Option<String> {
    let first = gecos.split(',').next().unwrap_or_default();
    let name = first.split_whitespace().collect::<Vec<_>>().join(" ");
    let lower = name.to_lowercase();
    let not_a_name =
        name.is_empty() || lower == login.to_lowercase() || PLACEHOLDERS.contains(&lower.as_str());
    (!not_a_name).then_some(name)
}

/// What follows a comma in a name that is already the right way round.
const SUFFIXES: [&str; 8] = ["jr", "sr", "ii", "iii", "iv", "phd", "md", "esq"];

/// A directory's "Reyes, Alma" the way the person says it. Anything that is
/// not one family name, one comma and the rest is left alone, for [`name`] to
/// cut at the comma.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn forename_first(full: &str) -> String {
    match full.split_once(',') {
        Some((family, rest)) if !rest.contains(',') => {
            let (family, rest) = (family.trim(), rest.trim());
            let suffix = rest.trim_end_matches('.').to_lowercase();
            if family.is_empty() || rest.is_empty() || SUFFIXES.contains(&suffix.as_str()) {
                full.to_string()
            } else {
                format!("{rest} {family}")
            }
        }
        _ => full.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::{forename_first, name};

    #[test]
    fn a_family_name_written_first_is_put_last() {
        assert_eq!(forename_first("Reyes, Alma"), "Alma Reyes");
        assert_eq!(forename_first("van der Berg,Anna"), "Anna van der Berg");
        for left in ["Alma Reyes", "Alma Reyes, Jr.", "Alma,Room 4,555,", "Reyes,", ", Alma"] {
            assert_eq!(forename_first(left), left);
        }
    }

    #[test]
    fn a_name_is_the_first_part_of_the_comment() {
        assert_eq!(name("Alma Reyes,Room 4,555,", "alma").as_deref(), Some("Alma Reyes"));
        assert_eq!(name("  Alma   Reyes ", "ar").as_deref(), Some("Alma Reyes"));
        assert_eq!(name("Prince", "p").as_deref(), Some("Prince"));
    }

    #[test]
    fn nothing_a_person_would_not_be_called_is_taken() {
        for gecos in ["", ",,,", "   ", "User", "root", "Ubuntu", "ADMIN", "Live session user"] {
            assert_eq!(name(gecos, "x"), None, "{gecos:?}");
        }
        assert_eq!(name("Alma,,,", "alma"), None, "the login again says nothing new");
    }
}

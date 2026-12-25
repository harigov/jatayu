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

#[cfg(test)]
mod tests {
    use super::name;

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

//! The player's profile folder left out of what is written for others (csr): crash reports, the minidump's note and the bug bundle say
//! `%USERPROFILE%` where the folder's path stood (`C:\Users\<name>` or wherever Windows keeps it), so no account name goes along.
use std::sync::OnceLock;

/// The user's profile folder as Windows gives it (`USERPROFILE`), read once.
fn own() -> Option<&'static str> {
    static PROFILE: OnceLock<Option<String>> = OnceLock::new();
    PROFILE.get_or_init(|| std::env::var("USERPROFILE").ok().map(|p| p.trim().to_owned()).filter(|p| !p.is_empty())).as_deref()
}

/// `text` with this user's profile folder written as `%USERPROFILE%`.
pub fn hidden(text: &str) -> String {
    hidden_as(text, own())
}

fn is_separator(c: char) -> bool {
    c == '\\' || c == '/'
}

/// Whether a path component can end where `rest` begins: at the end of the text, at a separator, or at a character that closes a path in
/// a log line (as the bug bundle's `ends_component`). A letter, a digit or another character of a name means a longer name.
fn ends(rest: &str) -> bool {
    let mut chars = rest.chars();
    match chars.next() {
        None => true,
        Some('.') => chars.next().is_none_or(char::is_whitespace),
        Some(c) => c.is_whitespace() || matches!(c, '/' | '\\' | '"' | '\'' | '\0' | ':' | ',' | ';' | ')' | ']' | '}' | '<' | '>' | '|' | '?' | '*'),
    }
}

/// The length of `part` at the start of `text`, compared without case; none where it is not there.
fn part_at(text: &str, part: &str) -> Option<usize> {
    let mut chars = text.char_indices();
    for want in part.chars() {
        let (_, got) = chars.next()?;
        if !got.to_lowercase().eq(want.to_lowercase()) {
            return None;
        }
    }
    Some(chars.next().map_or(text.len(), |(at, _)| at))
}

/// `text` with `profile`'s path written as `%USERPROFILE%`: in any case, with either separator, and with separators doubled as an
/// escaped path has them; never inside a longer name (`C:\Users\Alice2`). A profile of one component (`C:`) is left alone.
pub fn hidden_as(text: &str, profile: Option<&str>) -> String {
    let Some(profile) = profile else { return text.to_owned() };
    let parts: Vec<&str> = profile.split(is_separator).filter(|p| !p.is_empty()).collect();
    if parts.len() < 2 {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut copied = 0;
    for (start, _) in text.char_indices() {
        if start < copied || text[..start].ends_with(|c: char| c.is_alphanumeric()) {
            continue;
        }
        let mut at = start;
        let mut found = true;
        for (i, part) in parts.iter().enumerate() {
            if i > 0 {
                let after = text[at..].trim_start_matches(is_separator);
                if after.len() == text.len() - at {
                    found = false;
                    break;
                }
                at = text.len() - after.len();
            }
            match part_at(&text[at..], part) {
                Some(len) => at += len,
                None => {
                    found = false;
                    break;
                }
            }
        }
        if found && ends(&text[at..]) {
            out.push_str(&text[copied..start]);
            out.push_str("%USERPROFILE%");
            copied = at;
        }
    }
    out.push_str(&text[copied..]);
    out
}

#[cfg(test)]
mod tests {
    use super::hidden_as;

    #[test]
    fn the_profile_is_written_as_its_variable_whatever_its_case_and_separators() {
        let me = Some(r"C:\Users\Alice");
        assert_eq!(hidden_as(r"dump at C:\Users\Alice\AppData\Local\csr\x.dmp", me), r"dump at %USERPROFILE%\AppData\Local\csr\x.dmp");
        assert_eq!(hidden_as(r"c:/users/ALICE/x and C:\\Users\\Alice\\y", me), r"%USERPROFILE%/x and %USERPROFILE%\\y");
        assert_eq!(hidden_as(r#""C:\Users\Alice""#, me), r#""%USERPROFILE%""#);
        // Not a longer name, not inside another word, nothing else.
        assert_eq!(hidden_as(r"C:\Users\Alice2\x XC:\Users\Alice\y", me), r"C:\Users\Alice2\x XC:\Users\Alice\y");
        assert_eq!(hidden_as(r"D:\Games\csr", me), r"D:\Games\csr");
        // Anywhere Windows keeps it, and nothing for a profile of one part or none.
        assert_eq!(hidden_as(r"D:\Profiles\Zoë\logs", Some(r"D:\Profiles\Zoë")), r"%USERPROFILE%\logs");
        assert_eq!(hidden_as(r"C:\x", Some("C:")), r"C:\x");
        assert_eq!(hidden_as(r"C:\Users\Alice", None), r"C:\Users\Alice");
    }
}

//! System-wide default applications (`/etc/xdg/mimeapps.list`). TillyOS adds
//! a default only for a type that has none: an administrator's choice stays,
//! and each user's own `~/.config/mimeapps.list` overrides this file anyway.

use std::collections::BTreeSet;

pub(crate) const PATH: &str = "/etc/xdg/mimeapps.list";
const SECTION: &str = "[Default Applications]";

/// `current` with `defaults` (type, desktop file) added for each type it
/// does not set yet, keeping every other line. None if nothing changes.
pub(crate) fn with_defaults(current: &str, defaults: &[(&str, &str)]) -> Option<String> {
    let lines: Vec<&str> = current.lines().collect();
    let start = lines.iter().position(|line| line.trim() == SECTION);
    let set: BTreeSet<&str> = start
        .map(|start| {
            lines[start + 1..]
                .iter()
                .take_while(|line| !line.trim_start().starts_with('['))
                .filter_map(|line| line.split_once('=').map(|(mime, _)| mime.trim()))
                .collect()
        })
        .unwrap_or_default();
    let mut added: Vec<String> = Vec::new();
    for (mime, desktop) in defaults {
        let line = format!("{mime}={desktop};");
        if !set.contains(mime) && !added.contains(&line) {
            added.push(line);
        }
    }
    if added.is_empty() {
        return None;
    }
    let mut out: Vec<String> = lines.iter().map(|line| (*line).to_owned()).collect();
    match start {
        Some(start) => {
            out.splice(start + 1..start + 1, added);
        }
        None => {
            if out.last().is_some_and(|line| !line.trim().is_empty()) {
                out.push(String::new());
            }
            out.push(SECTION.to_owned());
            out.extend(added);
        }
    }
    Some(out.join("\n") + "\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn existing_choices_are_kept() {
        let current = "# Keep me\n[Default Applications]\ntext/plain=existing.desktop;\n\n[Added Associations]\nx=y;\n";
        let defaults = [
            ("text/plain", "geany.desktop"),
            ("video/mp4", "vlc.desktop"),
            ("video/mp4", "vlc.desktop"),
        ];
        let Some(once) = with_defaults(current, &defaults) else {
            panic!("video/mp4 has no default yet");
        };
        assert_eq!(
            once,
            "# Keep me\n[Default Applications]\nvideo/mp4=vlc.desktop;\ntext/plain=existing.desktop;\n\n[Added Associations]\nx=y;\n"
        );
        assert_eq!(
            with_defaults(&once, &defaults),
            None,
            "a second run changes nothing"
        );
    }

    #[test]
    fn a_missing_file_gets_the_section() {
        assert_eq!(
            with_defaults("", &[("text/plain", "geany.desktop")]).as_deref(),
            Some("[Default Applications]\ntext/plain=geany.desktop;\n")
        );
    }
}

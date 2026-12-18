//! Per-user GNOME settings through the `gsettings` tool, for settings that
//! need no root (the top-bar extension, light or dark style). Values cross
//! as GVariant text, as `gsettings get` prints them.

use tillyos::error::{Error, Result};
use tillyos::process::Cmd;

/// True when `schema` has `key` and this user may change it. False outside
/// GNOME, or where the schema is not installed.
pub(crate) fn is_writable(schema: &str, key: &str) -> bool {
    Cmd::new("gsettings")
        .args(["writable", schema, key])
        .text()
        .is_ok_and(|answer| answer.trim() == "true")
}

/// The value of `schema` `key`, as GVariant text.
pub(crate) fn get(schema: &str, key: &str) -> Result<String> {
    Ok(Cmd::new("gsettings")
        .args(["get", schema, key])
        .text()?
        .trim()
        .to_owned())
}

/// Set `schema` `key` to `value`, given as GVariant text.
pub(crate) fn set(schema: &str, key: &str, value: &str) -> Result<()> {
    Cmd::new("gsettings")
        .args(["set", schema, key, value])
        .run()
}

/// A string setting's value. Settings with closed sets of values (enums)
/// print as a quoted string too.
pub(crate) fn get_string(schema: &str, key: &str) -> Result<String> {
    let text = get(schema, key)?;
    parse_string(&text)
        .map(str::to_owned)
        .ok_or_else(|| Error::invalid(format!("{schema} {key}: unexpected value {text:?}")))
}

/// A boolean setting's value.
pub(crate) fn get_bool(schema: &str, key: &str) -> Result<bool> {
    let text = get(schema, key)?;
    text.parse()
        .map_err(|_| Error::invalid(format!("{schema} {key}: unexpected value {text:?}")))
}

/// A string array setting's value.
pub(crate) fn get_string_array(schema: &str, key: &str) -> Result<Vec<String>> {
    let text = get(schema, key)?;
    parse_string_array(&text)
        .ok_or_else(|| Error::invalid(format!("{schema} {key}: unexpected value {text:?}")))
}

/// Format `items` as a GVariant string array. The items come from closed
/// sets or from `parse_string_array`, so they never need escaping.
pub(crate) fn format_string_array(items: &[String]) -> String {
    let quoted: Vec<String> = items.iter().map(|item| format!("'{item}'")).collect();
    format!("[{}]", quoted.join(", "))
}

/// Parse a GVariant string (`'a'` or `"a"`). `None` for anything else,
/// including strings with quotes or escapes, which this program never needs.
fn parse_string(text: &str) -> Option<&str> {
    let text = text.trim();
    text.strip_prefix('\'')
        .and_then(|text| text.strip_suffix('\''))
        .or_else(|| {
            text.strip_prefix('"')
                .and_then(|text| text.strip_suffix('"'))
        })
        .filter(|text| !text.contains(['\'', '"', '\\']))
}

/// Parse a GVariant string array (`@as []` or `['a', 'b']`). `None` for
/// anything else.
fn parse_string_array(text: &str) -> Option<Vec<String>> {
    let text = text.trim();
    let text = text.strip_prefix("@as ").unwrap_or(text);
    let inner = text.strip_prefix('[')?.strip_suffix(']')?.trim();
    if inner.is_empty() {
        return Some(Vec::new());
    }
    inner
        .split(',')
        .map(|item| parse_string(item).map(str::to_owned))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_strings() {
        assert_eq!(parse_string("'prefer-dark'\n"), Some("prefer-dark"));
        assert_eq!(parse_string("\"default\""), Some("default"));
        assert_eq!(parse_string("default"), None);
        assert_eq!(parse_string("'it\\'s'"), None);
    }

    #[test]
    fn parses_string_arrays() {
        assert_eq!(parse_string_array("@as []\n"), Some(vec![]));
        assert_eq!(parse_string_array("[]"), Some(vec![]));
        assert_eq!(
            parse_string_array("['a@b.org', 'tillyos-settings@tillyos.org']\n"),
            Some(vec![
                "a@b.org".to_owned(),
                "tillyos-settings@tillyos.org".to_owned()
            ])
        );
        assert_eq!(parse_string_array("nothing"), None);
        assert_eq!(parse_string_array("['it\\'s']"), None);
        assert_eq!(parse_string_array("[a]"), None);
    }

    #[test]
    fn formats_string_arrays() {
        let items = vec!["a@b.org".to_owned(), "c@d.org".to_owned()];
        assert_eq!(format_string_array(&items), "['a@b.org', 'c@d.org']");
        assert_eq!(
            parse_string_array(&format_string_array(&items)),
            Some(items)
        );
        assert_eq!(format_string_array(&[]), "[]");
    }
}

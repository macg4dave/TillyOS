//! Light or dark, as the desktop prefers. GNOME, KDE Plasma and Xfce publish
//! the preference through the XDG settings portal (`color-scheme`, 1 for
//! dark) and announce changes. Without a portal, Slint's own detection
//! decides (see `Theme` in ui/theme.slint).

use zbus::blocking::{Connection, MessageIterator};
use zbus::zvariant::{OwnedValue, Value};

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const SETTINGS: &str = "org.freedesktop.portal.Settings";
const NAMESPACE: &str = "org.freedesktop.appearance";
const KEY: &str = "color-scheme";

/// Call `changed` with whether the desktop prefers dark, now and after each
/// change, from a background thread. Without a session bus or portal it
/// never calls.
pub(crate) fn watch(changed: impl Fn(bool) + Send + 'static) {
    std::thread::spawn(move || {
        let Ok(bus) = Connection::session() else {
            return;
        };
        let rule =
            format!("type='signal',interface='{SETTINGS}',member='SettingChanged',path='{PATH}'");
        // Subscribe before reading, so a change in between is not lost.
        let Ok(signals) = MessageIterator::for_match_rule(rule.as_str(), &bus, Some(8)) else {
            return;
        };
        let Some(dark) = read(&bus) else { return };
        changed(dark);
        for signal in signals.map_while(Result::ok) {
            let Ok((namespace, key, value)) =
                signal.body().deserialize::<(String, String, OwnedValue)>()
            else {
                continue;
            };
            if namespace == NAMESPACE
                && key == KEY
                && let Some(scheme) = scheme(&value)
            {
                changed(scheme == 1);
            }
        }
    });
}

fn read(bus: &Connection) -> Option<bool> {
    let call = |method: &str| {
        bus.call_method(
            Some(PORTAL),
            PATH,
            Some(SETTINGS),
            method,
            &(NAMESPACE, KEY),
        )
        .ok()?
        .body()
        .deserialize::<OwnedValue>()
        .ok()
    };
    // Version 1 portals have only Read, which wraps the value once more.
    let value = call("ReadOne").or_else(|| call("Read"))?;
    scheme(&value).map(|scheme| scheme == 1)
}

fn scheme(value: &Value<'_>) -> Option<u32> {
    match value {
        Value::U32(scheme) => Some(*scheme),
        Value::Value(inner) => scheme(inner),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portal_values_however_wrapped() {
        assert_eq!(scheme(&Value::U32(1)), Some(1));
        assert_eq!(scheme(&Value::Value(Box::new(Value::U32(2)))), Some(2));
        assert_eq!(scheme(&Value::from("dark")), None);
    }
}

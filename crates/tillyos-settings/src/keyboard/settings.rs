//! The keyboard settings TillyOS Settings can change, as closed sets.

/// What the top row sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TopRowMode {
    /// Back, refresh, brightness, volume and the rest, as printed on the keys.
    Media,
    /// F1 to Fn, left to right.
    Function,
}

/// What the Search key (the Chromebook key where Caps Lock usually is) sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SearchKeyMode {
    /// Its firmware default, Super (`KEY_LEFTMETA`): opens the Activities overview.
    Search,
    /// Caps Lock.
    CapsLock,
}

/// Every keyboard setting; the udev rule always holds all of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct KeyboardSettings {
    pub(crate) top_row: TopRowMode,
    pub(crate) search_key: SearchKeyMode,
}

/// One setting the user changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KeyboardChange {
    TopRow(TopRowMode),
    SearchKey(SearchKeyMode),
}

impl KeyboardSettings {
    /// The settings a keyboard has with no TillyOS rule: the firmware keymap.
    pub(crate) const DEFAULT: Self = KeyboardSettings {
        top_row: TopRowMode::Media,
        search_key: SearchKeyMode::Search,
    };

    pub(crate) fn with(self, change: KeyboardChange) -> Self {
        match change {
            KeyboardChange::TopRow(top_row) => KeyboardSettings { top_row, ..self },
            KeyboardChange::SearchKey(search_key) => KeyboardSettings { search_key, ..self },
        }
    }
}

impl KeyboardChange {
    /// The setting and value the root side names this change by.
    pub(crate) fn as_args(self) -> [&'static str; 2] {
        match self {
            KeyboardChange::TopRow(TopRowMode::Media) => ["top-row", "media"],
            KeyboardChange::TopRow(TopRowMode::Function) => ["top-row", "function"],
            KeyboardChange::SearchKey(SearchKeyMode::Search) => ["search-key", "search"],
            KeyboardChange::SearchKey(SearchKeyMode::CapsLock) => ["search-key", "caps-lock"],
        }
    }

    /// The change named by a setting and value; `None` for anything else.
    pub(crate) fn from_args(setting: &str, value: &str) -> Option<Self> {
        [
            KeyboardChange::TopRow(TopRowMode::Media),
            KeyboardChange::TopRow(TopRowMode::Function),
            KeyboardChange::SearchKey(SearchKeyMode::Search),
            KeyboardChange::SearchKey(SearchKeyMode::CapsLock),
        ]
        .into_iter()
        .find(|change| change.as_args() == [setting, value])
    }
}

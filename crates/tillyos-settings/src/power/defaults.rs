//! Device-wide Automatic choices. The power transaction lock protects edits.
use super::{
    Profile,
    engine::{Store, ensure_parent},
};
use tillyos::{error::Result, fsutil};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Defaults {
    pub(crate) charging: Profile,
    pub(crate) battery: Profile,
    pub(crate) quiet: Profile,
    pub(crate) playback: Profile,
    pub(crate) busy: Profile,
}

impl Default for Defaults {
    fn default() -> Self {
        Self {
            charging: Profile::Normal,
            battery: Profile::Balanced,
            quiet: Profile::Extreme,
            playback: Profile::Balanced,
            busy: Profile::Normal,
        }
    }
}

impl Defaults {
    pub(crate) fn current() -> Self {
        Self::load(&Store::system())
    }

    pub(super) fn load(store: &Store) -> Self {
        let mut choices = Self::default();
        if let Ok(text) = fsutil::read_text(&store.saved.with_file_name("power-defaults")) {
            for (key, value) in text.lines().filter_map(|line| line.split_once('=')) {
                if let (Some(slot), Some(profile)) = (choices.slot(key), Profile::parse(value))
                    && profile != Profile::Turbo
                {
                    *slot = profile;
                }
            }
        }
        choices
    }

    fn slot(&mut self, key: &str) -> Option<&mut Profile> {
        match key {
            "charging" => Some(&mut self.charging),
            "battery" => Some(&mut self.battery),
            "quiet" => Some(&mut self.quiet),
            "playback" => Some(&mut self.playback),
            "busy" => Some(&mut self.busy),
            _ => None,
        }
    }

    pub(super) fn update(store: &Store, key: &str, value: &str) -> Result<()> {
        let mut choices = Self::default();
        if (key, value) != ("reset", "all") {
            choices = Self::load(store);
            *choices.slot(key).ok_or_else(super::usage)? = Profile::parse(value)
                .filter(|p| *p != Profile::Turbo)
                .ok_or_else(super::usage)?;
        }
        let path = store.saved.with_file_name("power-defaults");
        ensure_parent(&path)?;
        let mut text = String::new();
        for key in ["charging", "battery", "quiet", "playback", "busy"] {
            let profile = choices.slot(key).ok_or_else(super::usage)?;
            text.push_str(&format!("{key}={}\n", profile.as_str()));
        }
        fsutil::replace_file(&path, text)
    }
}

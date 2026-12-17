//! Browsing the catalogue: which apps this computer is offered, which are
//! installed, and which the window shows now. The window renders this; it
//! holds no state of its own.

use std::collections::BTreeSet;

use tillyos::apps::{App, Catalogue};

/// Which apps the window shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum View {
    /// Every app, under its category's heading.
    All,
    Installed,
    /// The category at this index in the catalogue.
    Category(usize),
}

/// A run of apps under a heading: a category's index, or none.
pub(crate) struct Section<'a> {
    pub(crate) category: Option<usize>,
    pub(crate) apps: Vec<&'a App>,
}

pub(crate) struct Browser {
    pub(crate) catalogue: Catalogue,
    /// This computer's Debian architecture.
    arch: String,
    installed: BTreeSet<String>,
    view: View,
    /// Lower-case search text; while it is not empty it replaces the view.
    query: String,
}

impl Browser {
    pub(crate) fn new(catalogue: Catalogue, arch: &str, installed: BTreeSet<String>) -> Self {
        Browser {
            catalogue,
            arch: arch.to_owned(),
            installed,
            view: View::All,
            query: String::new(),
        }
    }

    pub(crate) fn view(&self) -> View {
        self.view
    }

    pub(crate) fn query(&self) -> &str {
        &self.query
    }

    pub(crate) fn show(&mut self, view: View) {
        let valid = match view {
            View::Category(index) => index < self.catalogue.categories.len(),
            View::All | View::Installed => true,
        };
        self.view = if valid { view } else { View::All };
        self.query.clear();
    }

    pub(crate) fn search(&mut self, text: &str) {
        self.query = text.trim().to_lowercase();
    }

    pub(crate) fn set_installed(&mut self, installed: BTreeSet<String>) {
        self.installed = installed;
    }

    pub(crate) fn is_installed(&self, app: &App) -> bool {
        app.is_installed(&self.installed)
    }

    /// The apps this computer is offered, in catalogue order.
    pub(crate) fn offered(&self) -> impl Iterator<Item = &App> {
        self.catalogue
            .apps
            .iter()
            .filter(|app| app.supports(&self.arch))
    }

    /// The offered app with this id.
    pub(crate) fn app(&self, id: &str) -> Option<&App> {
        self.offered().find(|app| app.id == id)
    }

    pub(crate) fn category_index(&self, app: &App) -> usize {
        self.catalogue
            .categories
            .iter()
            .position(|category| category.id == app.category)
            .unwrap_or_default()
    }

    pub(crate) fn installed_count(&self) -> usize {
        self.offered().filter(|app| self.is_installed(app)).count()
    }

    /// What the window shows now.
    pub(crate) fn sections(&self) -> Vec<Section<'_>> {
        if !self.query.is_empty() {
            let apps = self
                .offered()
                .filter(|app| {
                    let category = self
                        .catalogue
                        .category(&app.category)
                        .map_or("", |category| category.name.as_str());
                    app.search_text(category).contains(&self.query)
                })
                .collect();
            return vec![Section {
                category: None,
                apps,
            }];
        }
        match self.view {
            View::All => (0..self.catalogue.categories.len())
                .map(|index| self.category_section(index, true))
                .filter(|section| !section.apps.is_empty())
                .collect(),
            View::Installed => vec![Section {
                category: None,
                apps: self
                    .offered()
                    .filter(|app| self.is_installed(app))
                    .collect(),
            }],
            View::Category(index) => vec![self.category_section(index, false)],
        }
    }

    fn category_section(&self, index: usize, heading: bool) -> Section<'_> {
        let id = self
            .catalogue
            .categories
            .get(index)
            .map_or("", |category| category.id.as_str());
        Section {
            category: heading.then_some(index),
            apps: self.offered().filter(|app| app.category == id).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use tillyos::error::Result;

    use super::*;

    fn browser(arch: &str, installed: &[&str]) -> Result<Browser> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/catalogue.toml");
        let installed = installed.iter().map(|name| (*name).to_owned()).collect();
        Ok(Browser::new(Catalogue::load(&path)?, arch, installed))
    }

    fn ids(sections: &[Section<'_>]) -> Vec<String> {
        sections
            .iter()
            .flat_map(|section| section.apps.iter().map(|app| app.id.clone()))
            .collect()
    }

    #[test]
    fn views_and_search() -> Result<()> {
        let mut browser = browser("arm64", &["vlc"])?;
        let all = browser.sections();
        assert_eq!(all.len(), browser.catalogue.categories.len());
        assert_eq!(all[0].category, Some(0));
        assert_eq!(ids(&all).len(), browser.catalogue.apps.len());
        let games = browser
            .catalogue
            .categories
            .iter()
            .position(|category| category.id == "games")
            .unwrap_or_default();
        browser.show(View::Category(games));
        assert_eq!(
            ids(&browser.sections()),
            ["supertuxkart", "luanti", "classic", "retro"]
        );
        // Search covers every category, and package names too.
        browser.search("  RipGrep ");
        assert_eq!(ids(&browser.sections()), ["tools"]);
        browser.show(View::Installed);
        assert_eq!(browser.query(), "");
        assert_eq!(ids(&browser.sections()), ["media"]);
        assert_eq!(browser.installed_count(), 1);
        browser.show(View::Category(99));
        assert_eq!(browser.view(), View::All);
        Ok(())
    }

    #[test]
    fn only_apps_for_this_computer() -> Result<()> {
        let browser = browser("amd64", &[])?;
        // LocalSend and Mailspring are pinned arm64 release files.
        assert!(browser.app("localsend").is_none());
        assert!(browser.app("mailspring").is_none());
        assert!(browser.app("chrome").is_some());
        assert!(!ids(&browser.sections()).contains(&"localsend".to_owned()));
        Ok(())
    }
}

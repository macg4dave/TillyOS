//! Browsing the catalogue: which apps this computer is offered, which are
//! installed, and which the window shows now. The window renders this; it
//! holds no state of its own.

use std::collections::BTreeSet;

use tillyos::apps::{App, Catalogue};

/// Which apps the window shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum View {
    Recommended,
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
    excluded: BTreeSet<String>,
    view: View,
    /// Lower-case search text; while it is not empty it replaces the view.
    query: String,
    /// Matching catalogue rows, in display order. Progress updates redraw
    /// the window but don't change which apps match.
    matches: Vec<usize>,
}

impl Browser {
    pub(crate) fn new(catalogue: Catalogue, arch: &str, installed: BTreeSet<String>) -> Self {
        Browser {
            catalogue,
            arch: arch.to_owned(),
            installed,
            excluded: BTreeSet::new(),
            view: View::Recommended,
            query: String::new(),
            matches: Vec::new(),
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
            View::Recommended | View::All | View::Installed => true,
        };
        self.view = if valid { view } else { View::All };
        self.query.clear();
        self.matches.clear();
    }

    pub(crate) fn search(&mut self, text: &str) {
        self.query = text.trim().to_lowercase();
        self.update_matches();
    }

    fn update_matches(&mut self) {
        self.matches.clear();
        if self.query.is_empty() {
            return;
        }
        let terms: Vec<_> = self.query.split_whitespace().collect();
        for (index, app) in self.catalogue.apps.iter().enumerate() {
            if !app.supports(&self.arch) {
                continue;
            }
            let category = self
                .catalogue
                .category(&app.category)
                .map_or("", |category| category.name.as_str());
            let mut text = app.search_text(category);
            if !app.desktop.is_empty() {
                // Include the active desktop's alternative or extra packages.
                for package in app.packages_for(&self.installed) {
                    if !app.packages.contains(&package) {
                        text.push(' ');
                        text.push_str(&package);
                    }
                }
            }
            if terms.iter().all(|term| text.contains(term)) {
                self.matches.push(index);
            }
        }
    }

    pub(crate) fn set_installed(&mut self, installed: BTreeSet<String>) {
        self.installed = installed;
        self.update_matches();
    }

    pub(crate) fn is_installed(&self, app: &App) -> bool {
        self.is_installed_with(app, &self.installed)
    }

    pub(crate) fn is_installed_with(&self, app: &App, installed: &BTreeSet<String>) -> bool {
        crate::components(&self.catalogue, app).all(|part| part.is_installed(installed))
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

    pub(crate) fn toggle(&mut self, id: &str) {
        if !self.excluded.remove(id) {
            self.excluded.insert(id.to_owned());
        }
    }

    pub(crate) fn selected(&self, app: &App) -> bool {
        app.recommended && !self.excluded.contains(&app.id)
    }

    pub(crate) fn missing(&self, all: bool) -> impl Iterator<Item = &App> {
        self.offered().filter(move |app| {
            app.recommended && !self.is_installed(app) && (all || self.selected(app))
        })
    }

    pub(crate) fn packages(&self, all: bool) -> BTreeSet<String> {
        self.missing(all)
            .flat_map(|app| crate::components(&self.catalogue, app))
            .flat_map(|part| part.packages_for(&self.installed))
            .filter(|name| !self.installed.contains(name))
            .collect()
    }

    /// Include installed recommendations so removing one doesn't leave
    /// its reinstall estimate unavailable until the next launch.
    pub(crate) fn packages_for_estimates(&self) -> BTreeSet<String> {
        self.offered()
            .filter(|app| app.recommended)
            .flat_map(|app| crate::components(&self.catalogue, app))
            .flat_map(|part| part.packages_for(&self.installed))
            .filter(|name| self.catalogue.release(name).is_none())
            .collect()
    }

    /// What the window shows now.
    pub(crate) fn sections(&self) -> Vec<Section<'_>> {
        if !self.query.is_empty() {
            return vec![Section {
                category: None,
                apps: self
                    .matches
                    .iter()
                    .map(|&index| &self.catalogue.apps[index])
                    .collect(),
            }];
        }
        match self.view {
            View::Recommended => vec![Section {
                category: None,
                apps: self.offered().filter(|app| app.recommended).collect(),
            }],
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
        assert_eq!(
            ids(&browser.sections()),
            [
                "chrome",
                "mailspring",
                "localsend",
                "editor",
                "media",
                "drawing",
                "vscode",
                "tools",
                "files",
                "monitor"
            ]
        );
        assert!(!browser.packages(true).contains("vlc"));
        let estimates = browser.packages_for_estimates();
        assert!(estimates.contains("vlc"));
        assert!(!estimates.contains("localsend"));
        browser.toggle("chrome");
        assert!(!browser.packages(false).contains("google-chrome-stable"));
        assert_eq!(browser.missing(false).count(), 8);
        assert_eq!(browser.missing(true).count(), 9);
        assert!(
            browser
                .missing(false)
                .all(|app| app.id != "media" && app.id != "chrome")
        );
        browser.toggle("chrome");
        assert_eq!(browser.missing(false).count(), 9);
        browser.show(View::All);
        let all = browser.sections();
        assert_eq!(all.len(), browser.catalogue.categories.len());
        assert_eq!(all[0].category, Some(0));
        assert_eq!(ids(&all).len(), browser.catalogue.apps.len());
        let graphics = browser
            .catalogue
            .categories
            .iter()
            .position(|category| category.id == "graphics")
            .unwrap_or_default();
        browser.show(View::Category(graphics));
        assert_eq!(
            ids(&browser.sections()),
            [
                "flameshot",
                "drawing",
                "photo",
                "vector",
                "painting",
                "raw",
                "publishing"
            ]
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
    fn search_combines_terms_and_tracks_desktop_changes() -> Result<()> {
        let mut browser = browser("arm64", &[])?;
        browser.search("  video   VLC ");
        assert_eq!(ids(&browser.sections()), ["media"]);
        browser.search("VLC nonexistent-term");
        assert!(ids(&browser.sections()).is_empty());
        browser.search("GSConnect");
        assert!(ids(&browser.sections()).is_empty());
        browser.set_installed(BTreeSet::from(["gnome-shell".into()]));
        assert_eq!(ids(&browser.sections()), ["phone"]);
        browser.set_installed(BTreeSet::new());
        assert!(ids(&browser.sections()).is_empty());
        Ok(())
    }

    #[test]
    fn build_tools_require_the_included_collections() -> Result<()> {
        let mut browser = browser("arm64", &[])?;
        let dev = browser
            .app("dev")
            .ok_or_else(|| tillyos::error::Error::invalid("missing build tools"))?;
        let mut packages = browser.catalogue.all_packages(dev);
        packages.remove("git");
        browser.set_installed(packages.clone());
        browser.show(View::Installed);
        assert!(!ids(&browser.sections()).contains(&"dev".to_owned()));
        packages.insert("git".into());
        browser.set_installed(packages);
        assert!(ids(&browser.sections()).contains(&"dev".to_owned()));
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

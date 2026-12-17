//! Browsing the catalogue: what is selected, which groups are shown, and
//! what the selection would download. The window renders this; it holds no
//! state of its own.

use std::collections::BTreeSet;

use tillyos::apps::{Catalogue, Group};

/// Which groups the list shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum View {
    All,
    Selected,
    /// The subject at this index in the catalogue.
    Subject(usize),
}

pub(crate) struct Browser {
    pub(crate) catalogue: Catalogue,
    installed: BTreeSet<String>,
    selected: BTreeSet<String>,
    view: View,
    /// Lower-case search text; while it is not empty it replaces the view.
    query: String,
}

impl Browser {
    pub(crate) fn new(catalogue: Catalogue, installed: BTreeSet<String>) -> Self {
        Browser {
            catalogue,
            installed,
            selected: BTreeSet::new(),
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
            View::Subject(index) => index < self.catalogue.subjects.len(),
            View::All | View::Selected => true,
        };
        self.view = if valid { view } else { View::All };
        self.query.clear();
    }

    pub(crate) fn search(&mut self, text: &str) {
        self.query = text.trim().to_lowercase();
    }

    pub(crate) fn toggle(&mut self, id: &str) {
        if self.catalogue.group(id).is_some() && !self.selected.remove(id) {
            self.selected.insert(id.to_owned());
        }
    }

    pub(crate) fn choose_recommended(&mut self) {
        self.selected = self
            .catalogue
            .groups
            .iter()
            .filter(|group| group.recommended)
            .map(|group| group.id.clone())
            .collect();
        self.show(View::Selected);
    }

    pub(crate) fn clear(&mut self) {
        self.selected.clear();
        self.show(View::All);
    }

    pub(crate) fn is_selected(&self, group: &Group) -> bool {
        self.selected.contains(&group.id)
    }

    pub(crate) fn is_installed(&self, group: &Group) -> bool {
        group.is_installed(&self.installed)
    }

    /// The selected group ids, in catalogue order.
    pub(crate) fn selection(&self) -> Vec<String> {
        self.catalogue
            .groups
            .iter()
            .filter(|group| self.is_selected(group))
            .map(|group| group.id.clone())
            .collect()
    }

    /// The groups the list shows now.
    pub(crate) fn visible(&self) -> Vec<&Group> {
        self.catalogue
            .groups
            .iter()
            .filter(|group| {
                if !self.query.is_empty() {
                    let subject = self
                        .catalogue
                        .subject(&group.subject)
                        .map_or("", |subject| subject.name.as_str());
                    return group.search_text(subject).contains(&self.query);
                }
                match self.view {
                    View::All => true,
                    View::Selected => self.is_selected(group),
                    View::Subject(index) => self
                        .catalogue
                        .subjects
                        .get(index)
                        .is_some_and(|subject| subject.id == group.subject),
                }
            })
            .collect()
    }

    /// Bytes the selection downloads, leaving out installed groups.
    pub(crate) fn download(&self) -> u64 {
        self.catalogue
            .groups
            .iter()
            .filter(|group| self.is_selected(group) && !self.is_installed(group))
            .map(|group| group.download)
            .sum()
    }

    pub(crate) fn selected_count(&self) -> usize {
        self.selected.len()
    }

    /// After an installation: the system's packages now, and the groups that
    /// are still incomplete, which stay selected to try again.
    pub(crate) fn installed_now(&mut self, installed: BTreeSet<String>, incomplete: &[String]) {
        self.installed = installed;
        self.selected = incomplete.iter().cloned().collect();
        self.show(if self.selected.is_empty() {
            View::All
        } else {
            View::Selected
        });
    }
}

/// Whole megabytes for the window, at least 1.
pub(crate) fn megabytes(bytes: u64) -> i32 {
    i32::try_from((bytes.saturating_add(500_000) / 1_000_000).max(1)).unwrap_or(i32::MAX)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use tillyos::error::Result;

    use super::*;

    fn browser(installed: &[&str]) -> Result<Browser> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/catalogue.toml");
        let installed = installed.iter().map(|name| (*name).to_owned()).collect();
        Ok(Browser::new(Catalogue::load(&path)?, installed))
    }

    fn ids(groups: &[&Group]) -> Vec<String> {
        groups.iter().map(|group| group.id.clone()).collect()
    }

    #[test]
    fn views_and_search() -> Result<()> {
        let mut browser = browser(&[])?;
        assert_eq!(browser.visible().len(), browser.catalogue.groups.len());
        browser.show(View::Subject(7));
        assert_eq!(ids(&browser.visible()), ["classic", "retro", "games"]);
        // Search covers every subject, and package names too.
        browser.search("  RipGrep ");
        assert_eq!(ids(&browser.visible()), ["tools"]);
        browser.show(View::Selected);
        assert_eq!(browser.query(), "");
        assert!(browser.visible().is_empty());
        browser.show(View::Subject(99));
        assert_eq!(browser.view(), View::All);
        Ok(())
    }

    #[test]
    fn selection_and_download() -> Result<()> {
        let mut browser = browser(&["vlc"])?;
        browser.choose_recommended();
        assert_eq!(browser.view(), View::Selected);
        assert_eq!(
            browser.selection().first().map(String::as_str),
            Some("essentials")
        );
        let media = browser
            .catalogue
            .group("media")
            .map(|group| group.download)
            .unwrap_or_default();
        let all: u64 = browser
            .catalogue
            .groups
            .iter()
            .filter(|group| group.recommended)
            .map(|group| group.download)
            .sum();
        assert_eq!(browser.download(), all - media, "VLC is already installed");
        browser.toggle("media");
        browser.toggle("no-such-group");
        assert!(!browser.selection().contains(&"media".to_owned()));
        assert!(!browser.selection().contains(&"no-such-group".to_owned()));
        browser.installed_now(BTreeSet::new(), &["tools".to_owned()]);
        assert_eq!(browser.selection(), ["tools"]);
        browser.clear();
        assert_eq!((browser.selected_count(), browser.view()), (0, View::All));
        Ok(())
    }

    #[test]
    fn sizes() {
        assert_eq!(megabytes(331_372_604), 331);
        assert_eq!(megabytes(1_512), 1);
    }
}

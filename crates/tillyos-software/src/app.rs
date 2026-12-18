//! The window: shows the catalogue through [`Browser`], and installs and
//! removes apps one [`Job`] at a time.
//!
//! Each Install or Remove click queues the app. Single installs wait briefly
//! for more clicks. A job takes every app queued for the first action,
//! so one password prompt covers them all: `pkexec tillyos-software
//! install|remove --report APP...` on a worker thread. The worker follows
//! the installer's events into the shared [`Job`] and asks the window to
//! show it when an app starts or ends, or at most ten times a second. The
//! window stays open while a job runs: APT must not be interrupted.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use slint::{
    CloseRequestResponse, ComponentHandle, Image, Model, ModelRc, SharedString, VecModel, Weak,
};
use tillyos::apps::{self, App, CATALOGUE, Catalogue};
use tillyos::process::Cmd;

use crate::browse::{Browser, View};
use crate::icons::Finder;
use crate::install::Action;
use crate::problem::Problem;
use crate::progress::{Ending, ItemState, Job};
use crate::protocol::{Event, Step};
use crate::system::installed_packages;
use crate::ui;

/// The desktop file's name, so the desktop matches the window to it.
const APP_ID: &str = "tillyos-software";
/// How often a running job refreshes the window, at most.
const REFRESH: Duration = Duration::from_millis(100);

/// What the worker and the window share while a job runs.
struct Running {
    job: Job,
    /// Set by the worker when the installer has exited: how it ended, and
    /// the packages installed now.
    ended: Option<(Ending, Snapshot)>,
}

type Shared = Arc<Mutex<Running>>;

struct Controller {
    browser: Browser,
    watcher: Watcher,
    sizes: BTreeMap<String, (u64, u64)>,
    icons: Icons,
    /// Apps waiting for a job, in the order they were asked for.
    queue: Vec<(Action, String)>,
    queue_timer: slint::Timer,
    /// A mirror may drop a version while the local lists still look fresh.
    refresh_next_install: bool,
    running: Option<Shared>,
    /// The running job as last shown.
    job: Option<Job>,
    /// Why each app's last install or removal did not finish.
    problems: BTreeMap<String, Problem>,
    log: String,
    rendered: Rendered,
}

pub(crate) fn run() -> Result<(), String> {
    let catalogue =
        Catalogue::load(&apps::share_dir().join(CATALOGUE)).map_err(|e| e.to_string())?;
    // Creating the window starts the platform, which set_xdg_app_id needs;
    // the ID still takes effect because the window is not shown yet.
    let window = ui::AppWindow::new().map_err(|e| e.to_string())?;
    slint::set_xdg_app_id(APP_ID).map_err(|e| e.to_string())?;
    let browser = Browser::new(catalogue, &architecture(), BTreeSet::new());
    let controller = Rc::new(RefCell::new(Controller::new(browser)));
    let packages = controller.borrow().browser.packages_for_estimates();
    let weak = window.as_weak();
    thread::spawn(move || {
        if packages.is_empty() {
            return;
        }
        if let Ok(data) = Cmd::new("apt-cache")
            .args(["--no-all-versions", "show"])
            .args(packages)
            .text()
        {
            let _ = weak.upgrade_in_event_loop(move |window| {
                window.global::<ui::Store>().invoke_sizes(data.into())
            });
        }
    });
    if let Some(dest) = crate::icons::cache_path() {
        if dest.is_dir() {
            controller.borrow_mut().icons.pack = Some(dest);
        } else {
            let weak = window.as_weak();
            thread::spawn(move || {
                if let Some(path) = crate::icons::prepare(dest) {
                    let _ = weak.upgrade_in_event_loop(move |window| {
                        window
                            .global::<ui::Store>()
                            .invoke_icons_ready(path.to_string_lossy().as_ref().into());
                    });
                }
            });
        }
    }
    follow_appearance(&window);
    connect(&window, &controller);
    {
        let controller = Rc::clone(&controller);
        window.window().on_close_requested(move || {
            if controller.borrow().running.is_some() {
                CloseRequestResponse::KeepWindowShown
            } else {
                CloseRequestResponse::HideWindow
            }
        });
    }
    {
        let mut controller = controller.borrow_mut();
        let state = window.global::<ui::Store>();
        let names: Vec<SharedString> = controller
            .browser
            .catalogue
            .categories
            .iter()
            .map(|category| category.name.as_str().into())
            .collect();
        state.set_categories(ModelRc::new(VecModel::from(names)));
        controller.render(&window);
    }
    let _watch = watch_dpkg(&window, &controller);
    window.run().map_err(|e| e.to_string())
}

/// dpkg's record of what is installed; it changes with every installation.
const DPKG_STATUS: &str = "/var/lib/dpkg/status";
/// How often to look for changes made outside the window.
const WATCH: Duration = Duration::from_secs(3);

fn modified() -> Option<SystemTime> {
    std::fs::metadata(DPKG_STATUS)
        .and_then(|m| m.modified())
        .ok()
}

struct Snapshot {
    stamp: Option<SystemTime>,
    packages: Option<BTreeSet<String>>,
}

impl Snapshot {
    fn read() -> Self {
        // A change during the query must trigger another read.
        Self {
            stamp: modified(),
            packages: installed_packages().ok(),
        }
    }
}

#[derive(Default)]
struct Watcher {
    status: ui::PackageStatus,
    seen: Option<SystemTime>,
    pending: Option<std::sync::mpsc::Receiver<Snapshot>>,
}

impl Watcher {
    fn accept(&mut self, snapshot: Snapshot) -> Option<BTreeSet<String>> {
        // Keep the last known list during a transient refresh failure.
        // On startup an empty list is only valid after a successful query.
        if snapshot.packages.is_some() {
            self.status = ui::PackageStatus::Ready;
        } else if self.status != ui::PackageStatus::Ready {
            self.status = ui::PackageStatus::Retrying;
        }
        self.seen = snapshot.stamp.filter(|_| snapshot.packages.is_some());
        snapshot.packages
    }

    fn poll(&mut self) -> Option<BTreeSet<String>> {
        let snapshot = self.pending.as_ref()?.try_recv().ok()?;
        self.pending = None;
        self.accept(snapshot)
    }
}

fn watch_dpkg(window: &ui::AppWindow, controller: &Rc<RefCell<Controller>>) -> slint::Timer {
    let weak = window.as_weak();
    let controller = Rc::clone(controller);
    let timer = slint::Timer::default();
    let check = move || {
        let mut c = controller.borrow_mut();
        if c.running.is_some()
            || c.watcher.pending.is_some()
            || (c.watcher.seen.is_some() && c.watcher.seen == modified())
        {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        c.watcher.pending = Some(rx);
        let weak = weak.clone();
        thread::spawn(move || {
            if tx.send(Snapshot::read()).is_ok() {
                let _ = weak
                    .upgrade_in_event_loop(|window| window.global::<ui::Store>().invoke_changed());
            }
        });
    };
    check();
    timer.start(slint::TimerMode::Repeated, WATCH, check);
    timer
}

/// This computer's Debian architecture.
fn architecture() -> String {
    Cmd::new("dpkg")
        .arg("--print-architecture")
        .text()
        .map(|text| text.trim().to_owned())
        .ok()
        .filter(|arch| !arch.is_empty())
        .unwrap_or_else(|| {
            match std::env::consts::ARCH {
                "aarch64" => "arm64",
                "x86_64" => "amd64",
                other => other,
            }
            .to_owned()
        })
}

#[cfg(not(target_os = "linux"))]
fn follow_appearance(_window: &ui::AppWindow) {}

#[cfg(target_os = "linux")]
fn follow_appearance(window: &ui::AppWindow) {
    let weak = window.as_weak();
    crate::appearance::watch(move |dark| {
        let _ = weak.upgrade_in_event_loop(move |window| {
            let state = window.global::<ui::AppearanceState>();
            state.set_known(true);
            state.set_dark(dark);
        });
    });
}

/// A callback that runs `change` on the controller, then shows the result.
fn handler<T: 'static>(
    window: &ui::AppWindow,
    controller: &Rc<RefCell<Controller>>,
    change: impl Fn(&mut Controller, &ui::AppWindow, T) + 'static,
) -> impl Fn(T) + 'static {
    let weak = window.as_weak();
    let controller = Rc::clone(controller);
    move |value| {
        let Some(window) = weak.upgrade() else { return };
        let mut controller = controller.borrow_mut();
        change(&mut controller, &window, value);
        controller.render(&window);
    }
}

fn connect(window: &ui::AppWindow, controller: &Rc<RefCell<Controller>>) {
    let state = window.global::<ui::Store>();
    state.on_show({
        let show = handler(
            window,
            controller,
            |c, _, (view, index): (ui::View, i32)| {
                c.browser.show(match view {
                    ui::View::Recommended => View::Recommended,
                    ui::View::All => View::All,
                    ui::View::Installed => View::Installed,
                    ui::View::Category => {
                        View::Category(usize::try_from(index).unwrap_or(usize::MAX))
                    }
                });
            },
        );
        move |view, index| show((view, index))
    });
    state.on_search(handler(window, controller, |c, _, text: SharedString| {
        c.browser.search(&text);
    }));
    state.on_icons_ready(handler(window, controller, |c, _, path: SharedString| {
        c.icons.pack = Some(std::path::PathBuf::from(path.as_str()));
        c.icons.images.get_mut().clear();
    }));
    state.on_sizes(handler(window, controller, |c, _, data: SharedString| {
        c.sizes = package_sizes(&data);
    }));
    state.on_toggle(handler(window, controller, |c, _, id: SharedString| {
        c.browser.toggle(&id)
    }));
    state.on_batch(handler(window, controller, |c, w, all| {
        if c.running.is_some()
            || !c.queue.is_empty()
            || c.watcher.status != ui::PackageStatus::Ready
        {
            return;
        }
        for app in c.browser.missing(all) {
            c.queue.push((Action::Install, app.id.clone()));
        }
        c.start_next(w);
    }));
    state.on_install(handler(window, controller, |c, w, id: SharedString| {
        c.enqueue(Action::Install, &id);
        // Give quick Install clicks one authorisation. A fixed window
        // from the first click bounds the delay even if more keep coming.
        if c.running.is_none() && !c.queue.is_empty() && !c.queue_timer.running() {
            let weak = w.as_weak();
            c.queue_timer.start(
                slint::TimerMode::SingleShot,
                Duration::from_millis(500),
                move || {
                    if let Some(window) = weak.upgrade() {
                        window.global::<ui::Store>().invoke_start_queued();
                    }
                },
            );
        }
    }));
    state.on_remove(handler(window, controller, |c, w, id: SharedString| {
        c.enqueue(Action::Remove, &id);
        c.start_next(w);
    }));
    state.on_start_queued({
        let start = handler(window, controller, |c, w, ()| c.start_next(w));
        move || start(())
    });
    state.on_cancel(handler(window, controller, |c, _, id: SharedString| {
        c.queue.retain(|(_, queued)| queued != id.as_str());
        if c.queue.is_empty() {
            c.queue_timer.stop();
        }
    }));
    state.on_dismiss({
        let dismiss = handler(window, controller, |c, w, ()| {
            w.global::<ui::Store>().set_notice(ui::Notice::None);
            c.log.clear();
            c.problems.clear();
        });
        move || dismiss(())
    });
    // The worker's news.
    state.on_changed({
        let changed = handler(window, controller, |c, w, ()| c.update(w));
        move || changed(())
    });
}

impl Controller {
    fn new(browser: Browser) -> Self {
        Self {
            browser,
            watcher: Watcher::default(),
            sizes: BTreeMap::new(),
            icons: Icons::new(Path::new("/")),
            queue: Vec::new(),
            queue_timer: slint::Timer::default(),
            refresh_next_install: false,
            running: None,
            job: None,
            problems: BTreeMap::new(),
            log: String::new(),
            rendered: Rendered::default(),
        }
    }

    fn enqueue(&mut self, action: Action, id: &str) {
        // An app the running job has not finished yet.
        let busy = self
            .job
            .as_ref()
            .and_then(|job| job.item(id))
            .is_some_and(|item| matches!(item.state, ItemState::Waiting | ItemState::Working));
        if self.watcher.status != ui::PackageStatus::Ready
            || self.browser.app(id).is_none()
            || busy
            || self.queue.iter().any(|(_, queued)| queued == id)
        {
            return;
        }
        self.queue.push((action, id.to_owned()));
    }

    // Only local queue entries can still be cancelled. Once handed to
    // pkexec the entire batch belongs to the helper.
    fn take_batch(&mut self) -> Option<Job> {
        let action = self.queue.first()?.0;
        self.queue_timer.stop();
        let (now, later): (Vec<_>, Vec<_>) = self
            .queue
            .drain(..)
            .partition(|(queued, _)| *queued == action);
        self.queue = later;
        let ids: Vec<String> = now.into_iter().map(|(_, id)| id).collect();
        for id in &ids {
            self.problems.remove(id);
        }
        if self.problems.is_empty() {
            self.log.clear();
        }
        Some(Job::new(action, &ids))
    }

    fn start_next(&mut self, window: &ui::AppWindow) {
        if self.running.is_some() {
            return;
        }
        let Some(job) = self.take_batch() else {
            return;
        };
        let action = job.action;
        let ids: Vec<_> = job.items.iter().map(|item| item.id.clone()).collect();
        let shared = Arc::new(Mutex::new(Running {
            job: job.clone(),
            ended: None,
        }));
        // Discard any pre-job query, even if its notification arrives later.
        self.watcher.pending = None;
        self.job = Some(job);
        self.running = Some(Arc::clone(&shared));
        let store = window.global::<ui::Store>();
        store.set_notice(ui::Notice::None);
        let weak = window.as_weak();
        let refresh = self.refresh_next_install;
        thread::spawn(move || follow(&weak, &shared, action, &ids, refresh));
    }

    fn refresh_installed(&mut self, installed: BTreeSet<String>) {
        // A terminal or a later job can resolve a previous failure.
        self.problems.retain(|id, _| {
            self.browser.app(id).is_some_and(|app| {
                self.browser.is_installed(app) == self.browser.is_installed_with(app, &installed)
            })
        });
        self.browser.set_installed(installed);
        self.icons.forget_missing();
    }

    fn record_result(&mut self, mut job: Job, ending: &Ending) -> ui::Notice {
        // Keep earlier failure details out of pkexec's startup diagnostics.
        if !self.problems.is_empty() && !self.log.is_empty() {
            job.prepend_log(std::mem::take(&mut self.log));
        }
        self.log = job.log;
        // Don't prompt again for waiting requests after a dismissal or
        // authorisation failure.
        match ending {
            Ending::Cancelled => {
                self.queue.clear();
                return ui::Notice::Cancelled;
            }
            Ending::NotStarted(_) => {
                self.queue.clear();
                return ui::Notice::Failed;
            }
            Ending::Ran => {}
        }
        if job.action == Action::Install {
            self.refresh_next_install = job
                .items
                .iter()
                .any(|item| item.problem == Some(Problem::Unavailable));
        }
        for item in job.items {
            if let Some(problem) = item.problem {
                self.problems.insert(item.id, problem);
            }
        }
        if self.problems.is_empty() {
            ui::Notice::None
        } else {
            ui::Notice::Problems
        }
    }

    /// The worker has news: show it, and once the job has ended, take its
    /// results and start the next.
    fn update(&mut self, window: &ui::AppWindow) {
        let Some(shared) = &self.running else {
            if let Some(installed) = self.watcher.poll() {
                self.refresh_installed(installed);
                let store = window.global::<ui::Store>();
                if self.problems.is_empty() && store.get_notice() == ui::Notice::Problems {
                    store.set_notice(ui::Notice::None);
                    self.log.clear();
                }
            }
            return;
        };
        let (job, ended) = {
            let mut running = shared.lock().unwrap_or_else(PoisonError::into_inner);
            (running.job.clone(), running.ended.take())
        };
        let Some((ending, installed)) = ended else {
            self.job = Some(job);
            return;
        };
        self.running = None;
        self.job = None;
        if let Some(installed) = self.watcher.accept(installed) {
            self.refresh_installed(installed);
        }
        let store = window.global::<ui::Store>();
        store.set_notice(self.record_result(job, &ending));
        if let Ending::NotStarted(detail) = ending {
            store.set_notice_detail(detail.into());
        }
        self.start_next(window);
    }

    fn render(&mut self, window: &ui::AppWindow) {
        let store = window.global::<ui::Store>();
        let (view, category) = match self.browser.view() {
            View::Recommended => (ui::View::Recommended, 0),
            View::All => (ui::View::All, 0),
            View::Installed => (ui::View::Installed, 0),
            View::Category(index) => (ui::View::Category, count(index)),
        };
        store.set_view(view);
        store.set_category(category);
        if self.browser.query().is_empty() && !store.get_query().is_empty() {
            store.set_query(SharedString::new());
        }
        store.set_package_status(self.watcher.status);
        if self.watcher.status != ui::PackageStatus::Ready {
            return;
        }
        if self.running.is_none() {
            store.set_selected_sizes(self.estimate(false));
            store.set_all_sizes(self.estimate(true));
        }
        store.set_missing(count(self.browser.missing(true).count()));
        store.set_selected_count(count(self.browser.missing(false).count()));
        store.set_installed_count(count(self.browser.installed_count()));
        let sections: Vec<(String, Vec<ui::AppItem>)> = self
            .browser
            .sections()
            .iter()
            .map(|section| {
                let title = section
                    .category
                    .and_then(|index| self.browser.catalogue.categories.get(index))
                    .map(|category| category.name.clone())
                    .unwrap_or_default();
                let apps = section.apps.iter().map(|app| self.item(app)).collect();
                (title, apps)
            })
            .collect();
        self.rendered.show(&store, sections);
        self.render_activity(&store);
    }

    fn estimate(&self, all: bool) -> ui::Estimate {
        let mut result = ui::Estimate::default();
        let mut download = 0u64;
        let mut disk = 0u64;
        for name in self.browser.packages(all) {
            if let Some(release) = self.browser.catalogue.release(&name) {
                // Pinned downloads have a known file size, but no installed
                // size in the catalogue. APT may list a different version.
                download = download.saturating_add(release.bytes);
                result.unknown += 1;
            } else if let Some((bytes, kib)) = self.sizes.get(&name) {
                download = download.saturating_add(*bytes);
                disk = disk.saturating_add(*kib);
            } else {
                result.unknown += 1;
            }
        }
        result.download = i32::try_from(download.div_ceil(1_000_000)).unwrap_or(i32::MAX);
        result.disk =
            i32::try_from(disk.saturating_mul(1024).div_ceil(1_000_000)).unwrap_or(i32::MAX);
        result
    }

    fn render_activity(&self, store: &ui::Store<'_>) {
        let activity = match &self.job {
            None if !self.queue.is_empty() => ui::Activity::Queued,
            None => ui::Activity::Idle,
            Some(job) if !job.started => ui::Activity::Authorising,
            Some(job) if job.step == Some(Step::RefreshLists) => ui::Activity::Refreshing,
            Some(job) if matches!(job.step, Some(Step::AddRepository(_))) => {
                ui::Activity::Repository
            }
            Some(job) => match job.action {
                Action::Install => ui::Activity::Installing,
                Action::Remove => ui::Activity::Removing,
            },
        };
        store.set_activity(activity);
        store.set_transfers(
            self.job
                .as_ref()
                .map(Job::transfers)
                .unwrap_or_default()
                .into(),
        );
        let current = self.job.as_ref().and_then(Job::current);
        let name = current
            .and_then(|item| self.browser.catalogue.app(&item.id))
            .map_or("", |app| app.name.as_str());
        store.set_activity_name(name.into());
        let left_in_job = self.job.as_ref().map_or(0, |job| {
            job.items
                .iter()
                .filter(|item| item.state == ItemState::Waiting)
                .count()
        });
        store.set_waiting_count(count(left_in_job + self.queue.len()));
        let log = self.job.as_ref().map_or(&self.log, |job| &job.log);
        if store.get_log().as_str() != log {
            store.set_log(log.as_str().into());
        }
    }

    fn problem_item(&self, problem: &Problem) -> (ui::Problem, String) {
        let simple = |problem| (problem, String::new());
        match problem {
            Problem::Network => simple(ui::Problem::Network),
            Problem::Integrity => simple(ui::Problem::Integrity),
            Problem::Busy => simple(ui::Problem::Busy),
            Problem::Space => simple(ui::Problem::Space),
            Problem::Interrupted => simple(ui::Problem::Interrupted),
            Problem::Unavailable => simple(ui::Problem::Unavailable),
            Problem::Conflict => simple(ui::Problem::Conflict),
            Problem::Needed(packages) => (ui::Problem::Needed, self.software_names(packages)),
            Problem::System => simple(ui::Problem::System),
            Problem::Unknown => simple(ui::Problem::Unknown),
        }
    }

    /// Packages as people know them: a catalogue app's name for its
    /// packages, otherwise the package name.
    fn software_names(&self, packages: &[String]) -> String {
        let catalogue = &self.browser.catalogue;
        let mut names: Vec<&str> = Vec::new();
        for package in packages {
            let name = package
                .strip_prefix("tillyos-apps-")
                .and_then(|id| catalogue.app(id))
                .or_else(|| {
                    catalogue
                        .apps
                        .iter()
                        .find(|app| app.packages.contains(package))
                })
                .map_or(package.as_str(), |app| app.name.as_str());
            if !names.contains(&name) {
                names.push(name);
            }
        }
        names.join(", ")
    }

    /// An app as its card shows it.
    fn item(&self, app: &App) -> ui::AppItem {
        // dpkg is asked again when the job ends; until then an app the job
        // has finished counts as done.
        let finished = self.job.as_ref().and_then(|job| {
            job.item(&app.id)
                .filter(|item| item.state == ItemState::Complete)
                .map(|_| job.action == Action::Install)
        });
        let installed = finished.unwrap_or_else(|| self.browser.is_installed(app));
        let in_job = self.job.as_ref().and_then(|job| {
            job.item(&app.id)
                .filter(|item| matches!(item.state, ItemState::Waiting | ItemState::Working))
                .map(|item| (job.action, item))
        });
        let queued = self.queue.iter().find(|(_, id)| *id == app.id);
        let (state, fraction) = match (in_job, queued) {
            (Some((Action::Install, item)), _) if item.state == ItemState::Working => {
                (ui::AppState::Installing, item.fraction)
            }
            (Some((Action::Remove, item)), _) if item.state == ItemState::Working => {
                (ui::AppState::Removing, item.fraction)
            }
            (Some((Action::Install, _)), _) | (None, Some((Action::Install, _))) => {
                (ui::AppState::WaitingToInstall, 0.0)
            }
            (Some((Action::Remove, _)), _) | (None, Some((Action::Remove, _))) => {
                (ui::AppState::WaitingToRemove, 0.0)
            }
            (None, None) if installed => (ui::AppState::Installed, 0.0),
            (None, None) => (ui::AppState::Available, 0.0),
        };
        let (problem, detail) = match self.problems.get(&app.id) {
            None => (ui::Problem::None, String::new()),
            Some(problem) => self.problem_item(problem),
        };
        let icon = self.icons.image(app);
        ui::AppItem {
            selected: self.browser.selected(app),
            id: app.id.as_str().into(),
            name: app.name.as_str().into(),
            summary: app.summary.as_str().into(),
            has_icon: icon.is_some(),
            icon: icon.unwrap_or_default(),
            initial: app
                .name
                .chars()
                .next()
                .map(|letter| letter.to_uppercase().collect::<String>())
                .unwrap_or_default()
                .into(),
            tint: count(self.browser.category_index(app)),
            state,
            can_cancel: queued.is_some() && in_job.is_none(),
            fraction,
            problem,
            problem_detail: detail.into(),
        }
    }
}

/// The worker: run the installer and keep the shared job up to date.
fn follow(
    weak: &Weak<ui::AppWindow>,
    shared: &Shared,
    action: Action,
    ids: &[String],
    refresh: bool,
) {
    let notify = || {
        let _ = weak.upgrade_in_event_loop(|window| window.global::<ui::Store>().invoke_changed());
    };
    let lock = || shared.lock().unwrap_or_else(PoisonError::into_inner);
    let command = match action {
        Action::Install => "install",
        Action::Remove => "remove",
    };
    let mut last = Instant::now();
    let outcome = std::env::current_exe()
        .map_err(|error| error.to_string())
        .and_then(|exe| {
            Cmd::new("pkexec")
                .arg(exe)
                .args([command, "--report"])
                .args((action == Action::Install && refresh).then_some("--refresh"))
                .args(ids)
                .lines(|line| {
                    let changed = lock().job.apply(Event::from_line(line));
                    if changed || last.elapsed() >= REFRESH {
                        notify();
                        last = Instant::now();
                    }
                })
                .map_err(|error| error.to_string())
        });
    // Asked before taking the lock, which the window waits for.
    let installed = Snapshot::read();
    {
        let mut running = lock();
        let ending = match outcome {
            Ok(code) => running.job.exited(code, None),
            Err(error) => running.job.exited(None, Some(error)),
        };
        running.ended = Some((ending, installed));
    }
    notify();
}

/// Icons, loaded once each. An app whose icon was missing is looked up
/// again after a job, since installing it may have brought one.
struct Icons {
    pack: Option<std::path::PathBuf>,
    finder: Finder,
    images: RefCell<HashMap<String, Option<Image>>>,
}

impl Icons {
    fn new(root: &Path) -> Self {
        Icons {
            pack: None,
            finder: Finder::new(root),
            images: RefCell::new(HashMap::new()),
        }
    }

    fn image(&self, app: &App) -> Option<Image> {
        let mut images = self.images.borrow_mut();
        images
            .entry(app.id.clone())
            .or_insert_with(|| {
                if let Some(dir) = &self.pack
                    && let Ok(icon) = Image::load_from_path(&dir.join(format!("{}.png", app.id)))
                {
                    return Some(icon);
                }
                let package = app.packages.first().map_or("", String::as_str);
                self.finder
                    .find(app.icon.as_deref(), package)
                    .and_then(|path| Image::load_from_path(&path).ok())
            })
            .clone()
    }

    fn forget_missing(&mut self) {
        self.images.get_mut().retain(|_, image| image.is_some());
    }
}

/// The models the window shows, kept between renders: when the same apps
/// are shown again, only the cards that changed are updated, so a running
/// job does not rebuild the grid ten times a second.
#[derive(Default)]
struct Rendered {
    layout: Vec<(String, Vec<SharedString>)>,
    sections: Vec<Rc<VecModel<ui::AppItem>>>,
}

impl Rendered {
    fn show(&mut self, store: &ui::Store<'_>, sections: Vec<(String, Vec<ui::AppItem>)>) {
        let layout: Vec<(String, Vec<SharedString>)> = sections
            .iter()
            .map(|(title, apps)| {
                (
                    title.clone(),
                    apps.iter().map(|app| app.id.clone()).collect(),
                )
            })
            .collect();
        if layout == self.layout {
            for (model, (_, apps)) in self.sections.iter().zip(sections) {
                for (row, app) in apps.into_iter().enumerate() {
                    if model.row_data(row).as_ref() != Some(&app) {
                        model.set_row_data(row, app);
                    }
                }
            }
            return;
        }
        self.layout = layout;
        self.sections.clear();
        let mut shown = Vec::new();
        for (title, apps) in sections {
            let model = Rc::new(VecModel::from(apps));
            self.sections.push(Rc::clone(&model));
            shown.push(ui::Section {
                title: title.into(),
                apps: ModelRc::from(model),
            });
        }
        store.set_sections(ModelRc::new(VecModel::from(shown)));
    }
}

// APT records Size in bytes and Installed-Size in KiB.
fn package_sizes(data: &str) -> BTreeMap<String, (u64, u64)> {
    data.split("\n\n")
        .filter_map(|record| {
            let field = |key: &str| record.lines().find_map(|line| line.strip_prefix(key));
            Some((
                field("Package: ")?.to_owned(),
                (
                    field("Size: ")?.parse().ok()?,
                    field("Installed-Size: ")?.parse().ok()?,
                ),
            ))
        })
        .collect()
}

fn count(value: usize) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

#[test]
fn missing_metadata_is_not_a_zero_size() {
    let sizes =
        package_sizes("Package: vlc\nSize: 120\nInstalled-Size: 5\n\nPackage: code\nSize: 10");
    assert_eq!(sizes.get("vlc"), Some(&(120, 5)));
    assert!(!sizes.contains_key("code"));
}

#[test]
fn watcher_only_acknowledges_successful_reads() {
    let stamp = Some(SystemTime::now());
    let mut watcher = Watcher::default();
    use ui::PackageStatus::{Checking, Ready, Retrying};
    assert_eq!(watcher.status, Checking);
    for (packages, status) in [
        (None, Retrying),
        (Some(BTreeSet::new()), Ready),
        (None, Ready),
    ] {
        let (tx, rx) = std::sync::mpsc::channel();
        watcher.pending = Some(rx);
        assert!(watcher.poll().is_none());
        assert!(
            tx.send(Snapshot {
                stamp,
                packages: packages.clone()
            })
            .is_ok()
        );
        assert_eq!(watcher.poll(), packages);
        assert_eq!(watcher.status, status);
        assert_eq!(watcher.seen, packages.and(stamp));
        assert!(watcher.pending.is_none());
    }
}

#[cfg(test)]
fn test_controller() -> tillyos::error::Result<Controller> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/catalogue.toml");
    let browser = Browser::new(Catalogue::load(&path)?, "arm64", BTreeSet::new());
    Ok(Controller::new(browser))
}

#[test]
fn quick_installs_share_a_handoff_and_cancel_can_prevent_it()
-> Result<(), Box<dyn std::error::Error>> {
    let clock = crate::ui_tests::Headless::default();
    slint::platform::set_platform(Box::new(clock.clone()))?;
    let window = ui::AppWindow::new()?;
    let mut c = test_controller()?;
    c.watcher.status = ui::PackageStatus::Ready;
    let controller = Rc::new(RefCell::new(c));
    connect(&window, &controller);
    let store = window.global::<ui::Store>();
    let batches = Rc::new(RefCell::new(Vec::new()));
    // Intercept the handoff so the real controls and timer run without pkexec.
    store.on_start_queued({
        let batches = batches.clone();
        let start = handler(&window, &controller, move |c, _, ()| {
            batches.borrow_mut().push(c.take_batch());
        });
        move || start(())
    });
    window.show()?;
    store.invoke_install("media".into());
    clock.advance(100);
    store.invoke_cancel("media".into());
    clock.advance(600);
    assert!(batches.borrow().is_empty());
    store.invoke_install("media".into());
    clock.advance(150);
    store.invoke_install("editor".into());
    assert_eq!(store.get_activity(), ui::Activity::Queued);
    assert!(batches.borrow().is_empty());
    clock.advance(400);
    assert_eq!(batches.borrow().len(), 1);
    clock.advance(600);
    assert_eq!(batches.borrow().len(), 1);
    let batch = batches.borrow_mut().pop().flatten().ok_or("no job")?;
    assert_eq!(batch.action, Action::Install);
    assert_eq!(
        batch
            .items
            .iter()
            .map(|item| item.id.as_str())
            .collect::<Vec<_>>(),
        ["media", "editor"]
    );
    window.hide()?;
    Ok(())
}

#[test]
fn estimates_include_pinned_downloads_and_follow_selection() -> tillyos::error::Result<()> {
    let mut c = test_controller()?;
    let ids: Vec<_> = c
        .browser
        .missing(true)
        .filter(|app| app.id != "localsend")
        .map(|app| app.id.clone())
        .collect();
    for id in ids {
        c.browser.toggle(&id);
    }
    let bytes = c
        .browser
        .catalogue
        .release("localsend")
        .ok_or_else(|| tillyos::error::Error::invalid("missing release"))?
        .bytes;
    c.sizes.insert("localsend".into(), (1, 1));
    let selected = c.estimate(false);
    assert_eq!(selected.download as u64, bytes.div_ceil(1_000_000));
    assert_eq!(selected.unknown, 1);
    assert!(c.estimate(true).download > selected.download);
    c.browser
        .set_installed(BTreeSet::from(["localsend".into()]));
    assert_eq!(c.estimate(false).download, 0);
    Ok(())
}

#[test]
fn only_local_requests_can_be_cancelled_and_retries_clear_old_errors() -> tillyos::error::Result<()>
{
    let mut c = test_controller()?;
    let card = |c: &Controller| c.browser.app("media").map(|app| c.item(app));
    c.queue = vec![
        (Action::Install, "tools".into()),
        (Action::Install, "media".into()),
        (Action::Remove, "editor".into()),
    ];
    assert!(card(&c).is_some_and(|item| item.can_cancel));
    c.problems.insert("media".into(), Problem::Network);
    let batch = c
        .take_batch()
        .ok_or_else(|| tillyos::error::Error::invalid("missing batch"))?;
    assert_eq!(batch.items.len(), 2);
    assert_eq!(batch.items[0].id, "tools");
    assert_eq!(c.queue, [(Action::Remove, "editor".to_owned())]);
    c.job = Some(batch);
    assert!(card(&c).is_some_and(|item| !item.can_cancel
        && item.state == ui::AppState::WaitingToInstall
        && item.problem == ui::Problem::None));
    Ok(())
}

#[test]
fn dismissal_stops_the_queue_without_losing_an_earlier_failure() -> tillyos::error::Result<()> {
    let mut c = test_controller()?;
    c.problems.insert("media".into(), Problem::Network);
    c.log = "vlc failed".into();
    c.queue = vec![
        (Action::Install, "tools".into()),
        (Action::Remove, "editor".into()),
    ];
    let mut job = c
        .take_batch()
        .ok_or_else(|| tillyos::error::Error::invalid("missing batch"))?;
    assert!(job.log.is_empty());
    let ending = job.exited(Some(126), None);
    assert_eq!(c.record_result(job, &ending), ui::Notice::Cancelled);
    assert!(c.queue.is_empty());
    assert_eq!(c.log, "vlc failed");
    Ok(())
}

#[test]
fn a_successful_followup_keeps_the_failed_apps_details() -> tillyos::error::Result<()> {
    let mut c = test_controller()?;
    c.queue = vec![
        (Action::Install, "media".into()),
        (Action::Remove, "editor".into()),
    ];
    for complete in [false, true] {
        let mut job = c
            .take_batch()
            .ok_or_else(|| tillyos::error::Error::invalid("missing batch"))?;
        job.apply(Event::App { index: 0 });
        job.apply(Event::Output {
            line: if complete { "removed" } else { "vlc failed" }.into(),
        });
        job.apply(Event::Finished { index: 0, complete });
        assert_eq!(c.record_result(job, &Ending::Ran), ui::Notice::Problems);
    }
    assert!(c.log.contains("vlc failed") && c.log.contains("removed"));
    c.refresh_installed(BTreeSet::from(["geany".into()]));
    assert!(c.problems.contains_key("media"));
    c.refresh_installed(BTreeSet::from(["vlc".into()]));
    assert!(c.problems.is_empty());
    Ok(())
}

#[test]
fn missing_archive_requests_a_refresh_on_the_next_install() -> tillyos::error::Result<()> {
    let mut c = test_controller()?;
    let mut job = Job::new(Action::Install, &["chat".into()]);
    job.apply(Event::App { index: 0 });
    for line in ["E: Failed to fetch chat.deb", "  404  Not Found"] {
        job.apply(Event::Output { line: line.into() });
    }
    job.apply(Event::Finished {
        index: 0,
        complete: false,
    });
    c.record_result(job, &Ending::Ran);
    assert!(c.refresh_next_install);
    let mut retry = Job::new(Action::Install, &["chat".into()]);
    retry.apply(Event::Finished {
        index: 0,
        complete: true,
    });
    c.record_result(retry, &Ending::Ran);
    assert!(!c.refresh_next_install);
    Ok(())
}

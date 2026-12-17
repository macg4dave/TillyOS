//! The window: connects [`Browser`] and [`Installation`] to the UI.
//!
//! Installing runs `pkexec tillyos-software install --report GROUP...` on a
//! worker thread, which follows the events into an [`Installation`] and
//! sends the window a snapshot when a group starts or ends, or at most ten
//! times a second. When the installer exits, the worker hands its result
//! over a channel and raises `InstallState.exited` on the UI thread. The
//! window stays open while it runs: APT must not be interrupted.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use slint::{CloseRequestResponse, ComponentHandle, ModelRc, SharedString, VecModel, Weak};
use tillyos::apps::{self, CATALOGUE, Catalogue};
use tillyos::process::Cmd;

use crate::browse::{self, Browser, View};
use crate::progress::{Ending, GroupState, Installation};
use crate::protocol::{Event, Step};
use crate::system::installed_packages;
use crate::ui;

/// The desktop file's name, so the desktop matches the window to it.
const APP_ID: &str = "tillyos-software";
/// How often a running installation refreshes the window, at most.
const REFRESH: Duration = Duration::from_millis(100);

/// What the worker hands back when the installer has exited.
struct Finished {
    installation: Installation,
    ending: Ending,
    installed: BTreeSet<String>,
}

struct Controller {
    browser: Browser,
    /// While installing: where the worker hands back the result.
    running: Option<mpsc::Receiver<Finished>>,
    /// The installation the install page shows, once it has ended.
    finished: Option<Finished>,
}

pub(crate) fn run() -> Result<(), String> {
    let catalogue =
        Catalogue::load(&apps::share_dir().join(CATALOGUE)).map_err(|e| e.to_string())?;
    // Without dpkg's answer nothing shows as installed; installing still works.
    let installed = installed_packages().unwrap_or_default();
    // Creating the window starts the platform, which set_xdg_app_id needs;
    // the ID still takes effect because the window is not shown yet.
    let window = ui::AppWindow::new().map_err(|e| e.to_string())?;
    slint::set_xdg_app_id(APP_ID).map_err(|e| e.to_string())?;
    let controller = Rc::new(RefCell::new(Controller {
        browser: Browser::new(catalogue, installed),
        running: None,
        finished: None,
    }));
    follow_appearance(&window);
    connect_browsing(&window, &controller);
    connect_installing(&window, &controller);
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
    show_browser(&window, &controller.borrow().browser);
    window.run().map_err(|e| e.to_string())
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

/// Run `change` on the browser, then show the result.
fn browsing(
    window: &ui::AppWindow,
    controller: &Rc<RefCell<Controller>>,
    change: impl Fn(&mut Browser) + 'static,
) -> impl Fn() + 'static {
    let weak = window.as_weak();
    let controller = Rc::clone(controller);
    move || {
        let Some(window) = weak.upgrade() else { return };
        let mut controller = controller.borrow_mut();
        change(&mut controller.browser);
        window
            .global::<ui::BrowseState>()
            .set_notice(ui::Notice::None);
        show_browser(&window, &controller.browser);
    }
}

fn connect_browsing(window: &ui::AppWindow, controller: &Rc<RefCell<Controller>>) {
    let state = window.global::<ui::BrowseState>();
    let weak = window.as_weak();
    let shared = Rc::clone(controller);
    state.on_show(move |view, subject| {
        let view = match view {
            ui::View::All => View::All,
            ui::View::Selected => View::Selected,
            ui::View::Subject => View::Subject(usize::try_from(subject).unwrap_or(usize::MAX)),
        };
        if let Some(window) = weak.upgrade() {
            let mut controller = shared.borrow_mut();
            controller.browser.show(view);
            show_browser(&window, &controller.browser);
        }
    });
    let weak = window.as_weak();
    let shared = Rc::clone(controller);
    state.on_search(move |text| {
        if let Some(window) = weak.upgrade() {
            let mut controller = shared.borrow_mut();
            controller.browser.search(&text);
            show_browser(&window, &controller.browser);
        }
    });
    let weak = window.as_weak();
    let shared = Rc::clone(controller);
    state.on_toggle(move |id| {
        if let Some(window) = weak.upgrade() {
            let mut controller = shared.borrow_mut();
            controller.browser.toggle(&id);
            window
                .global::<ui::BrowseState>()
                .set_notice(ui::Notice::None);
            show_browser(&window, &controller.browser);
        }
    });
    state.on_choose_recommended(browsing(window, controller, Browser::choose_recommended));
    state.on_clear(browsing(window, controller, Browser::clear));
}

fn connect_installing(window: &ui::AppWindow, controller: &Rc<RefCell<Controller>>) {
    let weak = window.as_weak();
    let shared = Rc::clone(controller);
    window.global::<ui::BrowseState>().on_install(move || {
        let ids = shared.borrow().browser.selection();
        start(&weak, &shared, ids);
    });

    let weak = window.as_weak();
    let shared = Rc::clone(controller);
    window.global::<ui::InstallState>().on_retry(move || {
        let ids = shared
            .borrow()
            .finished
            .as_ref()
            .map(|finished| finished.installation.incomplete())
            .unwrap_or_default();
        start(&weak, &shared, ids);
    });

    let weak = window.as_weak();
    let shared = Rc::clone(controller);
    window.global::<ui::InstallState>().on_exited(move || {
        let Some(window) = weak.upgrade() else { return };
        let mut controller = shared.borrow_mut();
        let Some(finished) = controller
            .running
            .take()
            .and_then(|result| result.recv().ok())
        else {
            return;
        };
        let browse = window.global::<ui::BrowseState>();
        match &finished.ending {
            Ending::Ran => {
                let complete = finished.installation.incomplete().is_empty();
                window.global::<ui::InstallState>().set_phase(if complete {
                    ui::Phase::Complete
                } else {
                    ui::Phase::Incomplete
                });
                controller.finished = Some(finished);
                return;
            }
            Ending::Cancelled => browse.set_notice(ui::Notice::Cancelled),
            Ending::NotStarted(detail) => {
                browse.set_notice(ui::Notice::Failed);
                browse.set_notice_detail(detail.as_str().into());
            }
        }
        window.global::<ui::Navigation>().set_page(ui::Page::Browse);
        show_browser(&window, &controller.browser);
    });

    let weak = window.as_weak();
    let shared = Rc::clone(controller);
    window.global::<ui::InstallState>().on_done(move || {
        let Some(window) = weak.upgrade() else { return };
        let mut controller = shared.borrow_mut();
        let Some(finished) = controller.finished.take() else {
            return;
        };
        let incomplete = finished.installation.incomplete();
        controller
            .browser
            .installed_now(finished.installed, &incomplete);
        let browse = window.global::<ui::BrowseState>();
        browse.set_notice(if incomplete.is_empty() {
            ui::Notice::Complete
        } else {
            ui::Notice::Incomplete
        });
        browse.set_notice_complete(count(finished.installation.complete_count()));
        browse.set_notice_remaining(count(incomplete.len()));
        window.global::<ui::Navigation>().set_page(ui::Page::Browse);
        show_browser(&window, &controller.browser);
    });
}

/// Install `ids` through pkexec, showing the install page.
fn start(weak: &Weak<ui::AppWindow>, controller: &Rc<RefCell<Controller>>, ids: Vec<String>) {
    let Some(window) = weak.upgrade() else { return };
    let mut controller = controller.borrow_mut();
    if ids.is_empty() || controller.running.is_some() {
        return;
    }
    let labels: Vec<(String, String)> = ids
        .iter()
        .filter_map(|id| controller.browser.catalogue.group(id))
        .map(|group| (group.purpose.clone(), group.software.clone()))
        .collect();
    let installation = Installation::new(&ids);
    let state = window.global::<ui::InstallState>();
    state.set_phase(ui::Phase::Authorising);
    state.set_log(SharedString::new());
    show_progress(&window, &installation, &labels);
    window
        .global::<ui::Navigation>()
        .set_page(ui::Page::Install);

    let (sender, receiver) = mpsc::channel();
    controller.running = Some(receiver);
    controller.finished = None;
    let weak = weak.clone();
    thread::spawn(move || follow(&weak, &sender, installation, &labels, &ids));
}

/// The worker: run the installer and keep the window up to date.
fn follow(
    weak: &Weak<ui::AppWindow>,
    result: &mpsc::Sender<Finished>,
    mut installation: Installation,
    labels: &[(String, String)],
    ids: &[String],
) {
    let post = |installation: &Installation, log: bool| {
        let snapshot = installation.clone();
        let labels = labels.to_vec();
        let _ = weak.upgrade_in_event_loop(move |window| {
            show_progress(&window, &snapshot, &labels);
            if log {
                window
                    .global::<ui::InstallState>()
                    .set_log(snapshot.log.as_str().into());
            }
        });
    };
    let mut last = Instant::now();
    let mut log_shown = 0;
    let outcome = std::env::current_exe()
        .map_err(|error| error.to_string())
        .and_then(|exe| {
            Cmd::new("pkexec")
                .arg(exe)
                .args(["install", "--report"])
                .args(ids)
                .lines(|line| {
                    let started = installation.started;
                    let changed = installation.apply(Event::from_line(line));
                    if changed || last.elapsed() >= REFRESH {
                        let log = installation.log.len() != log_shown;
                        log_shown = installation.log.len();
                        post(&installation, log);
                        last = Instant::now();
                    }
                    if !started && installation.started {
                        let _ = weak.upgrade_in_event_loop(|window| {
                            window
                                .global::<ui::InstallState>()
                                .set_phase(ui::Phase::Installing);
                        });
                    }
                })
                .map_err(|error| error.to_string())
        });
    let ending = match outcome {
        Ok(code) => installation.exited(code, None),
        Err(error) => installation.exited(None, Some(error)),
    };
    post(&installation, true);
    let installed = installed_packages().unwrap_or_default();
    // The window is gone if the receiver is: nothing left to tell.
    let _ = result.send(Finished {
        installation,
        ending,
        installed,
    });
    let _ =
        weak.upgrade_in_event_loop(|window| window.global::<ui::InstallState>().invoke_exited());
}

fn show_browser(window: &ui::AppWindow, browser: &Browser) {
    let state = window.global::<ui::BrowseState>();
    let catalogue = &browser.catalogue;
    let subjects: Vec<ui::SubjectItem> = catalogue
        .subjects
        .iter()
        .map(|subject| ui::SubjectItem {
            name: subject.name.as_str().into(),
            count: count(catalogue.groups_in(&subject.id).count()),
        })
        .collect();
    state.set_subjects(ModelRc::new(VecModel::from(subjects)));
    state.set_group_count(count(catalogue.groups.len()));
    let (view, subject) = match browser.view() {
        View::All => (ui::View::All, 0),
        View::Selected => (ui::View::Selected, 0),
        View::Subject(index) => (ui::View::Subject, count(index)),
    };
    state.set_view(view);
    state.set_subject(subject);
    if browser.query().is_empty() && !state.get_query().is_empty() {
        state.set_query(SharedString::new());
    }
    let groups: Vec<ui::GroupItem> = browser
        .visible()
        .into_iter()
        .map(|group| ui::GroupItem {
            id: group.id.as_str().into(),
            purpose: group.purpose.as_str().into(),
            software: group.software.as_str().into(),
            megabytes: browse::megabytes(group.download),
            installed: browser.is_installed(group),
            selected: browser.is_selected(group),
        })
        .collect();
    state.set_groups(ModelRc::new(VecModel::from(groups)));
    state.set_selected_count(count(browser.selected_count()));
    state.set_download_megabytes(browse::megabytes(browser.download()));
}

fn show_progress(window: &ui::AppWindow, installation: &Installation, labels: &[(String, String)]) {
    let state = window.global::<ui::InstallState>();
    let groups: Vec<ui::ProgressItem> = installation
        .groups
        .iter()
        .zip(labels)
        .map(|(group, (purpose, software))| ui::ProgressItem {
            purpose: purpose.as_str().into(),
            software: software.as_str().into(),
            state: match group.state {
                GroupState::Waiting => ui::GroupState::Waiting,
                GroupState::Working => ui::GroupState::Working,
                GroupState::Complete => ui::GroupState::Complete,
                GroupState::Incomplete => ui::GroupState::Incomplete,
            },
            fraction: group.fraction,
        })
        .collect();
    state.set_groups(ModelRc::new(VecModel::from(groups)));
    state.set_fraction(installation.fraction());
    state.set_complete_count(count(installation.complete_count()));
    let (step, subject) = match &installation.step {
        None => (ui::Step::None, ""),
        Some(Step::RefreshLists) => (ui::Step::RefreshLists, ""),
        Some(Step::AddRepository(name)) => (ui::Step::AddRepository, name.as_str()),
        Some(Step::DownloadRelease(package)) => (ui::Step::DownloadRelease, package.as_str()),
        Some(Step::InstallPackages) => (ui::Step::InstallPackages, ""),
        Some(Step::Configure) => (ui::Step::Configure, ""),
    };
    state.set_step(step);
    state.set_step_subject(subject.into());
    state.set_activity(installation.activity.as_str().into());
}

fn count(value: usize) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

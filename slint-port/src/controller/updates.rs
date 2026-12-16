//! Event-driven Slint adapter for the existing verified update backend.
use super::{Controller, IMAGES, MainWindow, t};
use crate::updater_core::{self, Offer, Package, VERSION};
use slint::ComponentHandle;
use std::{cell::RefCell, rc::Rc, sync::mpsc};

pub(super) const DEVELOPMENT: bool = cfg!(feature = "development-candidate");

#[derive(Default)]
enum State {
    #[default]
    Idle,
    Checking,
    Current,
    Available(Offer),
    Downloading,
    Ready(Package),
    Error(String),
}

#[derive(Default)]
pub(super) struct Updates {
    state: State,
    receiver: Option<mpsc::Receiver<State>>,
    started: bool,
}

pub(super) fn attach(ui: &MainWindow, controller: &Rc<RefCell<Controller>>) {
    let state = controller.clone();
    ui.on_ui_ready(move || {
        updater_core::acknowledge_start();
        let mut state = state.borrow_mut();
        if !state.updates.started {
            state.updates.started = true;
            if state.prefs.auto_update && state.prefs_writable {
                state.check_updates();
            }
        }
    });
    let state = controller.clone();
    ui.on_update_check(move || state.borrow_mut().check_updates());
    let state = controller.clone();
    ui.on_update_download(move || state.borrow_mut().download_update());
    let state = controller.clone();
    ui.on_update_finished(move || state.borrow_mut().finish_update());
    let state = controller.clone();
    ui.on_update_discard(move || {
        let mut state = state.borrow_mut();
        if state.updates.receiver.is_none() && matches!(state.updates.state, State::Ready(_)) {
            state.updates.state = State::Idle;
            state.render_updates();
        }
    });
    let state = controller.clone();
    ui.on_update_automatic(move |value| {
        let mut state = state.borrow_mut();
        let previous = state.prefs.auto_update;
        state.prefs.auto_update = value;
        if let Err(error) = state.persist_preferences() {
            state.prefs.auto_update = previous;
            state.status(error.to_string());
        }
        state.render_updates();
    });
    let state = controller.clone();
    ui.on_update_install(move || state.borrow_mut().install_update());
}

impl Controller {
    pub(super) fn render_updates(&self) {
        let Some(ui) = self.ui.upgrade() else { return; };
        let en = self.prefs.english;
        let (phase, message) = match &self.updates.state {
            State::Idle => (0, t(en, "Noch nicht geprüft", "Not checked").into()),
            State::Checking => (1, t(en, "Suche läuft …", "Checking …").into()),
            State::Current => (2, t(en, "Aktuell", "Up to date").into()),
            State::Available(offer) => (3, format!("{} {}", t(en, "Verfügbar:", "Available:"), offer.tag)),
            State::Downloading => (4, t(en, "Download und Prüfung …", "Downloading and verifying …").into()),
            State::Ready(package) => (5, format!("{} {}", t(en, "Geprüft:", "Verified:"), package.offer.tag)),
            State::Error(error) => (6, error.clone()),
        };
        ui.set_update_phase(phase);
        ui.set_update_text(message.into());
        ui.set_update_version(VERSION.into());
        ui.set_update_auto(self.prefs.auto_update);
        ui.set_update_auto_allowed(self.prefs_writable);
        ui.set_update_candidate(DEVELOPMENT);
    }

    pub(super) fn persist_preferences(&self) -> imagexar::processing::Result<()> {
        if !self.prefs_writable {
            return Err(t(self.prefs.english, "Einstellungen konnten nicht geladen werden – Speichern gesperrt.", "Settings could not be loaded – saving blocked.").into());
        }
        if DEVELOPMENT {
            self.prefs.save_development()
        } else {
            self.prefs.save()
        }
    }

    fn run_update(&mut self, phase: State, task: impl FnOnce() -> State + Send + 'static) {
        if self.updates.receiver.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let weak = self.ui.clone();
        let spawn = std::thread::Builder::new().name("imagexar-update".into()).spawn(move || {
            let state = std::panic::catch_unwind(std::panic::AssertUnwindSafe(task))
                .unwrap_or_else(|_| State::Error("Update worker stopped".into()));
            let _ = tx.send(state);
            let _ = weak.upgrade_in_event_loop(|ui| ui.invoke_update_finished());
        });
        match spawn {
            Ok(_) => {
                self.updates.receiver = Some(rx);
                self.updates.state = phase;
            }
            Err(error) => self.updates.state = State::Error(error.to_string()),
        }
        self.render_updates();
    }

    fn check_updates(&mut self) {
        if self.updates.receiver.is_some() || matches!(self.updates.state, State::Ready(_)) {
            return;
        }
        self.run_update(State::Checking, || match updater_core::check() {
            Ok(Some(offer)) => State::Available(offer),
            Ok(None) => State::Current,
            Err(error) => State::Error(error.to_string()),
        });
    }

    fn download_update(&mut self) {
        let State::Available(offer) = &self.updates.state else { return; };
        let offer = offer.clone();
        self.run_update(State::Downloading, move || match updater_core::download(offer) {
            Ok(package) => State::Ready(package),
            Err(error) => State::Error(error.to_string()),
        });
    }

    fn finish_update(&mut self) {
        let Some(receiver) = self.updates.receiver.take() else { return; };
        self.updates.state = receiver.try_recv().unwrap_or_else(|error| State::Error(error.to_string()));
        self.render_updates();
    }

    fn install_update(&mut self) {
        let Some(ui) = self.ui.upgrade() else { return; };
        // A transitional package must never replace itself with the published
        // legacy binary. The same backend can be exercised on isolated copies
        // by the existing recovery harness, without a live installation.
        if DEVELOPMENT || !cfg!(windows) || !ui.get_settings_open() || ui.get_busy()
            || ui.get_page() != IMAGES || !self.files.is_empty() || self.report.is_some()
            || self.updates.receiver.is_some() || self.draft.is_some() {
            return;
        }
        let State::Ready(package) = &self.updates.state else { return; };
        match self.persist_preferences().and_then(|()| updater_core::stage(package, self.prefs.english)) {
            Ok(()) => { let _ = slint::quit_event_loop(); }
            Err(error) => {
                self.updates.state = State::Error(error.to_string());
                self.render_updates();
            }
        }
    }
}

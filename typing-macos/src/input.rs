//! Shared Session and lifecycle coordinator; each enabled runtime owns fresh input workers.
use crate::{capture, inputsim::InputSim, lifecycle::PauseReason, native, output::Output};
use std::{
    collections::BTreeSet,
    path::PathBuf,
    sync::{
        Arc, Condvar, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};
use typing_core::{Action, Key, Outcome};
use typing_core::{Message, msg};
use typing_host::{Lifecycle, Session, Work};

struct Recovery {
    next_at: Instant,
    attempts: usize,
}
impl Recovery {
    fn delay(attempts: usize) -> Duration {
        Duration::from_millis(match attempts {
            0 => 100,
            1 => 300,
            2 => 1000,
            _ => 5000,
        })
    }
    fn new(now: Instant) -> Self {
        Self {
            next_at: now + Self::delay(0),
            attempts: 0,
        }
    }
    fn defer(&mut self, now: Instant) {
        self.next_at = now + Self::delay(self.attempts);
    }
}
fn recoverable(error: &Message) -> bool {
    [
        "mac.caps.control",
        "mac.caps.physical",
        "mac.input_monitoring.restore",
        "mac.caps.changed",
        "mac.caps.release",
        "mac.access.required",
        "mac.access.posting",
        "mac.inputsim.post",
        "mac.output.unicode_failed",
        "mac.cleanup.physical",
        "mac.output.text_release_blocked",
        "mac.output.cleanup_pending",
        "mac.ui.keyboard_capture_was_disabled_choose_enable_to_retry",
        "mac.ui.cannot_create_an_active_keyboard_tap_check_accessibility_and_input",
        "mac.ui.cannot_create_the_keyboard_run_loop_source",
    ]
    .iter()
    .any(|id| error.has_id(id))
}

pub struct State {
    pub session: Session,
    pub active_profile: Option<typing_host::profiles::Document>,
    pub pending_profile: Option<typing_host::profiles::Candidate>,
    pub profile_result: Option<Result<typing_host::profiles::Document, Message>>,
    pub profile_valid: bool,
    pub diagnostics: crate::diagnostics::History,
    pub pauses: BTreeSet<PauseReason>,
    pub physical: BTreeSet<u16>,
    pub suppressed: BTreeSet<u16>,
    pub visible: BTreeSet<u16>,
    pub generation: u64,
    pub capture_attempt: u64,
    pub capture_requested: bool,
    pub capture_ready: bool,
    pub capture_failed: bool,
    pub error: Option<Message>,
    cleanup_needed: bool,
    recovery: Option<Recovery>,
    pub quit_done: bool,
    pub release_pending: bool,
    pub runtime_live: bool,
    pub turnover: bool,
    workspace_epoch: u64,
    shell_managed: bool,
    shell_ready: bool,
    shell_error: Option<Message>,
}
impl State {
    pub fn new() -> Self {
        let profile = typing_host::profiles::Profile::parse(
            include_str!("../resources/prototype.typing.ini"),
            None,
        )
        .expect("the bundled prototype profile must be valid");
        crate::plan::validate(&profile.config).expect("the bundled Mac profile must be supported");
        let mut session = Session::new(profile.config);
        session.core.pause();
        Self {
            session,
            active_profile: None,
            pending_profile: None,
            profile_result: None,
            profile_valid: true,
            diagnostics: crate::diagnostics::History::default(),
            pauses: BTreeSet::new(),
            physical: BTreeSet::new(),
            suppressed: BTreeSet::new(),
            visible: BTreeSet::new(),
            generation: 0,
            capture_attempt: 0,
            capture_requested: false,
            capture_ready: false,
            capture_failed: false,
            error: None,
            cleanup_needed: false,
            recovery: None,
            quit_done: false,
            release_pending: false,
            runtime_live: false,
            turnover: false,
            workspace_epoch: 0,
            shell_managed: false,
            shell_ready: false,
            shell_error: None,
        }
    }
    pub fn tray_target(&self) -> Lifecycle {
        if self.session.target == Lifecycle::Quit {
            Lifecycle::Quit
        } else if self.session.failed && self.recovery.is_none() {
            Lifecycle::Enable
        } else {
            self.session.toggle_target()
        }
    }
    fn physical_conflict(&self, key: u16, held: bool) -> bool {
        held && (crate::plan::modifier(key) != 0 || !self.suppressed.contains(&key))
    }
    pub fn request(&mut self, next: Lifecycle) {
        if !self.session.request(next) {
            return;
        }
        if matches!(
            next,
            Lifecycle::Enable | Lifecycle::Disable | Lifecycle::Quit
        ) {
            self.workspace_epoch = self.workspace_epoch.wrapping_add(1);
        }
        // Disable must complete teardown even when the shared Session is paused.
        // Enable still observes Session's existing pause/readiness gate.
        if next == Lifecycle::Disable {
            self.session.desired = Some(Lifecycle::Disable);
        }
        self.turnover = self.runtime_live && matches!(next, Lifecycle::Enable | Lifecycle::Disable);
        self.finish_recovery("recovery_cancelled");
        if self.pending_profile.take().is_some() {
            self.profile_result = Some(Err(msg!(
                "mac.message.activation_cancelled_by_a_lifecycle_request_use_set_as_active",
                "Activation cancelled by a lifecycle request. Use Set as active to retry."
            )));
        }
        if next == Lifecycle::Enable && !self.profile_valid {
            self.generation += 1;
            self.session.desired = if self.runtime_live {
                Some(Lifecycle::Disable)
            } else {
                None
            };
            self.session.failed = true;
            self.error = Some(msg!(
                "mac.message.select_a_valid_profile_before_enabling_keyboard_handling",
                "Select a valid profile before enabling keyboard handling."
            ));
            return;
        }
        self.generation += 1;
        self.error = None;
        self.prepare_capture();
    }
    fn finish_recovery(&mut self, outcome: &'static str) {
        if self.recovery.take().is_some() {
            crate::failure_log::recovery(outcome);
        }
    }
    fn recovery_deadline(&self) -> Option<Instant> {
        self.recovery
            .as_ref()
            .filter(|_| {
                self.session.target == Lifecycle::Enable
                    && self.profile_valid
                    && !self.session.paused
                    && !self.session.transitioning
                    && self.session.desired.is_none()
                    && !self.cleanup_needed
            })
            .map(|r| r.next_at)
    }
    fn retry_due(&self, now: Instant) -> bool {
        self.recovery_deadline()
            .is_some_and(|deadline| now >= deadline)
    }
    fn retry(&mut self, now: Instant, access: Result<(), Message>) {
        if !self.retry_due(now) {
            return;
        }
        let recovery = self.recovery.as_mut().unwrap();
        recovery.attempts = recovery.attempts.saturating_add(1);
        if let Err(error) = access {
            recovery.defer(now);
            self.error = Some(error);
            return;
        }
        // Retain the episode while using Session's existing request/generation boundary.
        self.session.request(Lifecycle::Enable);
        self.generation += 1;
        self.prepare_capture();
    }
    fn prepare_capture(&mut self) {
        if self.session.desired == Some(Lifecycle::Enable) {
            self.capture_attempt += 1;
            self.capture_ready = false;
            self.capture_failed = false;
        }
        self.capture_requested = false;
    }
    pub fn observe(&mut self, reason: PauseReason, unavailable: bool, new_cycle: bool) {
        if self.session.target == Lifecycle::Quit {
            return;
        }
        if unavailable {
            self.pauses.insert(reason);
        } else {
            self.pauses.remove(&reason);
        }
        if self.session.recover(!self.pauses.is_empty(), new_cycle) {
            if self.pending_profile.take().is_some() {
                self.profile_result = Some(Err(msg!(
                    "mac.message.activation_cancelled_by_desktop_interruption",
                    "Activation cancelled by desktop interruption."
                )));
            }
            self.generation += 1;
            self.prepare_capture();
        }
    }
    fn cleaned(
        &mut self,
        generation: u64,
        next: Lifecycle,
        result: Result<(), Message>,
        release_pending: bool,
    ) -> bool {
        self.release_pending = release_pending;
        // A stale transition cannot hide a failed release or override a newer target.
        if let Err(error) = result {
            self.fail(error, false);
            self.session.finish_transition(true);
            if next == Lifecycle::Quit {
                self.quit_done = true;
            }
            return false;
        }
        if generation != self.generation {
            self.session.finish_transition(self.session.failed);
            return false;
        }
        true
    }
    pub fn fail(&mut self, error: Message, capture: bool) {
        // Terminal output cleanup must not be invalidated by a late tap callback.
        if capture && self.session.target == Lifecycle::Quit {
            return;
        }
        if self.session.target == Lifecycle::Enable && self.profile_valid && recoverable(&error) {
            if let Some(recovery) = self.recovery.as_mut() {
                recovery.defer(Instant::now());
            } else {
                self.recovery = Some(Recovery::new(Instant::now()));
                crate::failure_log::recovery_started(&error);
            }
        } else {
            self.finish_recovery("recovery_cancelled");
        }
        self.generation += 1;
        self.cleanup_needed = capture && !self.session.failed;
        self.session.close_admission();
        self.session.failed = true;
        // Only the scheduled worker path or an explicit request may retry cleanup.
        if self.session.desired != Some(Lifecycle::Quit) {
            self.session.desired = None;
        }
        if self.pending_profile.take().is_some() {
            self.profile_result = Some(Err(error.clone()));
        }
        self.error = Some(error);
        if capture {
            self.capture_ready = false;
            self.capture_failed = true;
        }
    }
}
// Bounded delivery observations; neither owns session state or command results.
#[derive(PartialEq, Eq)]
struct Observation {
    control: (u64, bool, bool, bool, bool, Option<Lifecycle>, bool, bool),
    presentation: PresentationObservation,
}
#[derive(PartialEq, Eq)]
struct PresentationObservation {
    generation: u64,
    target: Lifecycle,
    admission: bool,
    failed: bool,
    transitioning: bool,
    command_mode: bool,
    profile_result: bool,
    quit_done: bool,
    recovery_attempt: Option<usize>,
    error: Option<Message>,
    diagnostics_revision: Option<u64>,
    pauses: u8,
    resources: (bool, bool, bool),
    shell_error: Option<Message>,
}

impl Observation {
    fn read(s: &State, diagnostics: bool) -> Self {
        Self {
            control: (
                s.capture_attempt,
                s.capture_requested,
                s.capture_failed,
                s.session.paused,
                s.session.transitioning,
                s.session.desired,
                s.session.admission,
                s.physical.contains(&57),
            ),
            presentation: PresentationObservation {
                resources: (s.runtime_live, s.turnover, s.shell_ready),
                shell_error: s.shell_error.clone(),
                generation: s.generation,
                target: s.session.target,
                admission: s.session.admission,
                failed: s.session.failed,
                transitioning: s.session.transitioning,
                command_mode: s.session.core.command_mode(),
                profile_result: s.profile_result.is_some(),
                quit_done: s.quit_done,
                recovery_attempt: s.recovery.as_ref().map(|r| r.attempts),
                error: s.error.clone(),
                diagnostics_revision: diagnostics.then(|| s.diagnostics.revision()),
                pauses: s
                    .pauses
                    .iter()
                    .fold(0, |bits, reason| bits | (1 << (*reason as u8))),
            },
        }
    }
}
pub struct StateGuard<'a> {
    state: Option<MutexGuard<'a, State>>,
    shared: &'a Shared,
    before: Observation,
    changed: bool,
}
impl std::ops::Deref for StateGuard<'_> {
    type Target = State;
    fn deref(&self) -> &State {
        self.state.as_ref().unwrap()
    }
}
impl std::ops::DerefMut for StateGuard<'_> {
    fn deref_mut(&mut self) -> &mut State {
        self.changed = true;
        self.state.as_mut().unwrap()
    }
}
impl StateGuard<'_> {
    fn publish(&mut self) {
        if !self.changed {
            return;
        }
        let after = Observation::read(
            self.state.as_ref().unwrap(),
            self.shared.diagnostic_interest(),
        );
        if self.before.control != after.control {
            Shared::signal(&self.shared.capture_wake);
        }
        if self.before.presentation != after.presentation {
            Shared::signal(&self.shared.presentation_wake);
        }
        self.shared.wake.notify_all();
        self.changed = false;
    }
}
impl Drop for StateGuard<'_> {
    fn drop(&mut self) {
        if self.state.is_some() {
            self.publish();
        }
    }
}

pub struct Shared {
    state: Mutex<State>,
    capture_wake: Mutex<Option<native::RunLoopWake>>,
    presentation_wake: Mutex<Option<native::RunLoopWake>>,
    pub wake: Condvar,
    active: AtomicBool,
    menu_tracking: AtomicBool,
    diagnostic_view: AtomicBool,
    exit: AtomicBool,
    running: AtomicBool,
    pub started: Instant,
    pub tag: usize,
    pub caps: Arc<native::caps::Control>,
}
impl Shared {
    pub fn lock(&self) -> StateGuard<'_> {
        self.guard(self.state.lock().unwrap_or_else(|e| e.into_inner()))
    }
    fn guard<'a>(&'a self, state: MutexGuard<'a, State>) -> StateGuard<'a> {
        StateGuard {
            before: Observation::read(&state, self.diagnostic_interest()),
            state: Some(state),
            shared: self,
            changed: false,
        }
    }
    fn wait<'a>(&'a self, mut state: StateGuard<'a>, timeout: Option<Duration>) -> StateGuard<'a> {
        state.publish();
        let guard = state.state.take().unwrap();
        let guard = match timeout {
            Some(timeout) => {
                self.wake
                    .wait_timeout(guard, timeout)
                    .unwrap_or_else(|e| e.into_inner())
                    .0
            }
            None => self.wake.wait(guard).unwrap_or_else(|e| e.into_inner()),
        };
        self.guard(guard)
    }
    pub fn capture_signal(&self, signal: Option<native::RunLoopWake>) {
        *self.capture_wake.lock().unwrap() = signal;
    }
    pub fn presentation_signal(&self, signal: Option<native::RunLoopWake>) {
        *self.presentation_wake.lock().unwrap() = signal;
    }
    fn signal(slot: &Mutex<Option<native::RunLoopWake>>) {
        if let Some(signal) = slot.lock().unwrap().as_ref() {
            signal.signal();
        }
    }
    fn exit_now(&self) {
        let _state = self.lock();
        self.exit.store(true, Ordering::Release);
        self.wake.notify_all();
        Self::signal(&self.capture_wake);
    }
    pub fn self_active(&self) -> bool {
        self.active.load(Ordering::Acquire) || self.menu_tracking.load(Ordering::Acquire)
    }
    pub fn diagnostic_interest(&self) -> bool {
        self.active.load(Ordering::Acquire)
            && self.diagnostic_view.load(Ordering::Acquire)
            && !self.menu_tracking.load(Ordering::Acquire)
            && !self.exit()
    }
    pub fn running(&self) -> bool {
        self.running.load(Ordering::Acquire) && !self.exit()
    }
    fn stop_workers(&self) {
        self.running.store(false, Ordering::Release);
        Self::signal(&self.capture_wake);
        self.wake.notify_all();
    }
    pub fn exit(&self) -> bool {
        self.exit.load(Ordering::Acquire)
    }
    pub fn workspace_epoch(&self) -> u64 {
        self.lock().workspace_epoch
    }
    pub fn workspace_event(&self, epoch: u64, active: &AtomicBool, name: &str) -> bool {
        let mut state = self.lock();
        if !active.load(Ordering::Acquire)
            || state.workspace_epoch != epoch
            || state.session.target != Lifecycle::Enable
            || state.turnover
            || self.exit()
        {
            return false;
        }
        if name == "NSWorkspaceScreensDidWakeNotification" {
            crate::failure_log::wake();
        }
        if let Some((reason, unavailable, cycle)) = crate::lifecycle::workspace_event(name) {
            crate::failure_log::observe(reason, unavailable, cycle);
            if state.pauses.contains(&reason) != unavailable || cycle {
                state.observe(reason, unavailable, cycle);
            }
        }
        true
    }
    pub fn observe(&self, reason: PauseReason, unavailable: bool, new_cycle: bool) {
        crate::failure_log::observe(reason, unavailable, new_cycle);
        let mut state = self.lock();
        if state.pauses.contains(&reason) == unavailable && !new_cycle {
            return;
        }
        state.observe(reason, unavailable, new_cycle);
    }
    pub fn fail(&self, error: impl Into<Message>) {
        self.lock().fail(error.into(), true);
        self.wake.notify_all();
    }
}
pub struct Runtime {
    shared: Arc<Shared>,
    threads: Vec<JoinHandle<()>>,
}
impl Runtime {
    pub fn new(library: PathBuf) -> Self {
        let shared = Arc::new(Shared {
            state: Mutex::new(State::new()),
            capture_wake: Mutex::new(None),
            presentation_wake: Mutex::new(None),
            wake: Condvar::new(),
            active: AtomicBool::new(true),
            menu_tracking: AtomicBool::new(false),
            diagnostic_view: AtomicBool::new(false),
            exit: AtomicBool::new(false),
            running: AtomicBool::new(false),
            started: Instant::now(),
            caps: Arc::new(native::caps::Control::new(library.clone())),
            tag: 0x5459_504d_0000_0000usize | std::process::id() as usize,
        });
        let coordinator = shared.clone();
        let threads = vec![std::thread::spawn(move || supervise(coordinator, library))];
        Self { shared, threads }
    }
    // The main-thread shell acknowledges its own registrations before input admission.
    pub fn manage_shell(&self) {
        self.shared.lock().shell_managed = true;
    }
    pub fn resources_wanted(&self) -> bool {
        let state = self.shared.lock();
        state.runtime_live && !state.turnover && state.session.target == Lifecycle::Enable
    }
    pub fn shell_ready(&self, ready: bool, error: Option<Message>) {
        let mut state = self.shared.lock();
        if let Some(error) = error {
            state.shell_error = Some(error);
            state.session.failed = true;
        } else {
            state.shell_error = None;
            state.shell_ready = ready;
        }
    }
    pub fn request(&self, next: Lifecycle) {
        self.shared.lock().request(next);
        self.shared.wake.notify_all();
    }
    pub fn observe(&self, reason: PauseReason, unavailable: bool, new_cycle: bool) {
        self.shared.observe(reason, unavailable, new_cycle);
    }
    pub fn load_profile(
        &self,
        document: Option<typing_host::profiles::Document>,
        settings: &typing_core::Config,
    ) -> Result<(), Message> {
        let mut s = self.shared.lock();
        if s.session.admission || s.session.processing {
            return Err(msg!(
                "mac.message.startup_profile_can_only_load_before_enabling",
                "Startup profile can only load before enabling."
            ));
        }
        s.profile_valid = false;
        if let Some(document) = document {
            let profile =
                typing_host::profiles::Profile::parse(&document.text, settings.global_hotkey)?;
            crate::profiles::validate_native(&profile)?;
            s.session.core = typing_core::Core::new(settings.with_bindings(&profile.config));
            s.session.core.pause();
            s.active_profile = Some(document);
            s.profile_valid = true;
        }
        Ok(())
    }
    pub fn activate(
        &self,
        document: typing_host::profiles::Document,
        settings: &typing_core::Config,
    ) -> Result<(), Message> {
        if document.dirty() || document.path.is_none() {
            return Err(msg!(
                "mac.message.save_the_profile_before_activation",
                "Save the profile before activation."
            ));
        }
        let mut profile =
            typing_host::profiles::Profile::parse(&document.text, settings.global_hotkey)?;
        crate::profiles::validate_native(&profile)?;
        profile.config = settings.with_bindings(&profile.config);
        let mut s = self.shared.lock();
        if s.session.target == Lifecycle::Quit || s.session.paused {
            return Err(msg!(
                "mac.message.desktop_unavailable_retry_set_as_active_later",
                "Desktop unavailable; retry Set as active later."
            ));
        }
        if s.pending_profile.is_some() {
            return Err(msg!(
                "mac.message.activation_already_in_progress",
                "Activation already in progress."
            ));
        }
        let target = s.session.target;
        s.session.request(target);
        s.generation += 1;
        s.error = None;
        s.prepare_capture();
        s.pending_profile = Some(typing_host::profiles::Candidate {
            document,
            profile,
            replace_editor: false,
        });
        drop(s);
        self.shared.wake.notify_all();
        Ok(())
    }
    pub fn toggle(&self) {
        let mut state = self.shared.lock();
        let next = state.session.toggle_target();
        state.request(next);
        drop(state);
        self.shared.wake.notify_all();
    }
    pub fn tray_toggle(&self) {
        let mut state = self.shared.lock();
        let next = state.tray_target();
        state.request(next);
        drop(state);
        self.shared.wake.notify_all();
    }
    pub fn set_auto_exit(&self, enabled: bool, seconds: i32) {
        let mut state = self.shared.lock();
        state.session.core.set_auto_exit(enabled, seconds);
        if let Some(candidate) = state.pending_profile.as_mut() {
            candidate.profile.config.auto_exit = enabled;
            candidate.profile.config.auto_exit_seconds = seconds;
        }
        drop(state);
        self.shared.wake.notify_all();
    }
    pub fn menu_tracking(&self, tracking: bool) {
        let _state = self.shared.lock();
        if self.shared.menu_tracking.swap(tracking, Ordering::AcqRel) != tracking {
            Shared::signal(&self.shared.presentation_wake);
        }
        self.shared.wake.notify_all();
    }
    pub fn diagnostic_view(&self, visible: bool) {
        self.shared
            .diagnostic_view
            .store(visible, Ordering::Release);
    }
    pub fn show_diagnostics(&self, enabled: bool) {
        self.shared.lock().diagnostics.enable(enabled);
    }
    pub fn clear_diagnostics(&self) {
        self.shared.lock().diagnostics.clear();
    }
    pub fn diagnostic_snapshot(
        &self,
        previous: Option<u64>,
    ) -> Option<crate::diagnostics::Snapshot> {
        self.shared.lock().diagnostics.snapshot(previous)
    }
    pub fn observations(&self) -> Arc<Shared> {
        self.shared.clone()
    }
    pub fn active(&self, active: bool) {
        let _state = self.shared.lock();
        if self.shared.active.swap(active, Ordering::AcqRel) != active {
            Shared::signal(&self.shared.presentation_wake);
        }
    }
    #[cfg(test)]
    pub fn status(&self) -> String {
        self.status_message().to_string()
    }
    pub fn cursor_feedback_active(&self) -> bool {
        if self.shared.self_active() {
            return false;
        }
        let state = self.shared.lock();
        state.session.admission && state.session.core.command_mode()
    }
    pub fn status_message(&self) -> Message {
        let state = self.shared.lock();
        if state.recovery.is_some() {
            return msg!(
                "mac.keyboard.recovering",
                "Keyboard: Recovering keyboard access…\n{error}",
                error = Message::join(
                    state
                        .shell_error
                        .iter()
                        .chain(state.error.iter())
                        .cloned()
                        .chain(state.pauses.iter().map(|reason| reason.message())),
                    "\n"
                )
            );
        }
        if let Some(error) = state.shell_error.as_ref().or(state.error.as_ref()) {
            return msg!(
                "mac.keyboard.error",
                "Keyboard: {error}",
                error = error.clone()
            );
        }
        if state.session.paused {
            let reasons = Message::join(state.pauses.iter().map(|r| r.message()), ", ");
            let target = if state.session.target == Lifecycle::Enable {
                msg!("mac.keyboard.request_enabled", "enabled")
            } else {
                msg!("mac.keyboard.request_disabled", "disabled")
            };
            return msg!(
                "mac.keyboard.paused",
                "Keyboard: Paused — {reasons} (requested {target})",
                reasons = reasons,
                target = target
            );
        }
        if state.session.admission {
            if state.session.core.command_mode() {
                msg!("mac.keyboard.command", "Keyboard: Command mode")
            } else {
                msg!("mac.keyboard.typing", "Keyboard: Enabled — typing mode")
            }
        } else if state.session.desired.is_some()
            || state.session.transitioning
            || state.runtime_live
            || (state.shell_managed && state.shell_ready)
        {
            msg!("mac.keyboard.changing", "Keyboard: Changing state…")
        } else {
            msg!("mac.keyboard.disabled", "Keyboard: Disabled")
        }
    }
    pub fn quit_result(&self) -> Option<Option<Message>> {
        let state = self.shared.lock();
        if state.shell_managed && state.shell_ready && state.shell_error.is_none() {
            return None; // Main-thread registration teardown has not acknowledged yet.
        }
        state.quit_done.then(|| {
            if let Some(error) = &state.shell_error {
                Some(error.clone())
            } else if state.release_pending {
                Some(state.error.clone().unwrap_or_else(|| {
                    msg!(
                        "mac.message.a_posted_key_release_remains_unresolved",
                        "A posted key release remains unresolved."
                    )
                }))
            } else {
                None
            }
        })
    }
    pub fn acknowledge_exit(&self) {
        self.shared.exit_now();
    }
}
impl Drop for Runtime {
    fn drop(&mut self) {
        // Normal AppKit Quit has already completed/acknowledged output cleanup.
        self.shared.exit_now();
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}

fn physical_conflict(shared: &Shared, key: u16) -> bool {
    let state = shared.lock();
    let held = if key == 57 {
        shared.caps.held.load(Ordering::Acquire)
    } else {
        native::physical_down(key)
    };
    state.physical_conflict(key, held)
}
fn cleanup(
    output: &mut Output,
    backend: Option<&InputSim>,
    shared: &Shared,
) -> Result<(), Message> {
    output.cleanup_text(
        &mut |character, down| {
            backend
                .ok_or_else(|| Message::from("InputSim is unavailable"))?
                .unicode(character, down, shared.tag)
        },
        || physical_conflict(shared, 0),
    )?;
    output.cleanup(
        &mut |key, down, flags| {
            backend
                .ok_or(msg!(
                    "mac.message.inputsim_is_unavailable",
                    "InputSim is unavailable"
                ))
                .and_then(|b| {
                    if key == 57 {
                        if down { shared.caps.toggle() } else { Ok(()) }
                    } else {
                        shared.caps.post(b, key, down, flags, shared.tag)
                    }
                })
        },
        &|key| physical_conflict(shared, key),
        &native::physical_flags,
    )?;
    if shared.caps.recording_active() {
        return Err(msg!(
            "mac.recording.cleanup",
            "Shortcut recording is stopping. Retry Enable or Disable after it finishes."
        ));
    }
    shared.caps.cleanup()
}

// This coordinator owns worker lifetimes. While disabled it only waits for an
// explicit lifecycle request; no native registration or periodic deadline remains.
fn supervise(shared: Arc<Shared>, path: PathBuf) {
    loop {
        let mut state = shared.lock();
        while !shared.exit()
            && (state.session.target != Lifecycle::Enable
                || (!state.profile_valid && state.pending_profile.is_none())
                || (state.session.failed && state.session.desired.is_none()))
        {
            if state.session.target == Lifecycle::Quit {
                state.quit_done = true;
            } else if state.session.desired == Some(Lifecycle::Disable) {
                state.pauses.clear();
                state.session.paused = false;
                if let Some(candidate) = state.pending_profile.take() {
                    state.session.core = typing_core::Core::new(candidate.profile.config);
                    state.session.core.pause();
                    state.active_profile = Some(candidate.document.clone());
                    state.profile_valid = true;
                    state.profile_result = Some(Ok(candidate.document));
                }
                state.session.desired = None;
                state.session.finish_transition(false);
            }
            state = shared.wait(state, None);
        }
        if shared.exit() {
            break;
        }
        // A failed unregistration remains with the main-thread owner. A new
        // Enable cannot run alongside the preceding native registrations.
        while state.shell_managed && state.shell_ready && !shared.exit() {
            state = shared.wait(state, None);
        }
        if shared.exit() {
            break;
        }
        if state.session.target != Lifecycle::Enable {
            continue;
        }
        state.turnover = false;
        state.runtime_live = true;
        shared.running.store(true, Ordering::Release);
        drop(state);
        let capture_shared = shared.clone();
        let capture = std::thread::spawn(move || capture::run(capture_shared));
        let worker_shared = shared.clone();
        let worker_path = path.clone();
        let worker = std::thread::spawn(move || work(worker_shared, worker_path));
        let worker_result = worker.join();
        shared.stop_workers();
        let capture_result = capture.join();
        let mut state = shared.lock();
        state.runtime_live = false;
        state.turnover = false;
        state.capture_requested = false;
        state.capture_ready = false;
        if worker_result.is_err() || capture_result.is_err() {
            state.fail(
                Message::from("Keyboard worker terminated unexpectedly."),
                false,
            );
        }
        if !state.release_pending {
            shared.caps.reset();
            state.physical.clear();
            state.suppressed.clear();
            state.visible.clear();
            let config = state.session.core.config().clone();
            state.session.core = typing_core::Core::new(config);
            state.session.core.pause();
        }
        if state.session.target == Lifecycle::Disable {
            state.pauses.clear();
            state.session.paused = false;
            state.session.desired = None;
            state.session.finish_transition(false);
        }
        // The shell removes its own registrations in response to runtime_live.
        while state.shell_managed && state.shell_ready && !shared.exit() {
            state = shared.wait(state, None);
        }
        if shared.exit() {
            break;
        }
    }
}

fn work(shared: Arc<Shared>, path: PathBuf) {
    let mut backend: Option<InputSim> = None;
    let mut output = Output::default();
    while shared.running() {
        let mut state = shared.lock();
        if state.quit_done {
            if shared.exit() {
                break;
            }
            drop(shared.wait(state, None));
            continue;
        }
        if state.retry_due(Instant::now()) {
            let generation = state.generation;
            let needs_caps = state
                .session
                .core
                .config()
                .mode_keys()
                .contains(&Key::CAPS_LOCK);
            drop(state);
            let access = native::readiness().and_then(|()| {
                if needs_caps && !native::caps::physical_access() {
                    Err(msg!(
                        "mac.input_monitoring.restore",
                        "Allow Input Monitoring to restore keyboard access."
                    ))
                } else {
                    Ok(())
                }
            });
            state = shared.lock();
            if state.generation == generation {
                state.retry(Instant::now(), access);
            }
            shared.wake.notify_all();
        }
        if state.turnover {
            if state.session.failed && state.session.desired.is_none() {
                let timeout = state
                    .recovery_deadline()
                    .map(|deadline| deadline.saturating_duration_since(Instant::now()));
                drop(shared.wait(state, timeout));
                continue;
            }
            let generation = state.generation;
            drop(state);
            let result = cleanup(&mut output, backend.as_ref(), &shared);
            state = shared.lock();
            state.release_pending =
                output.pending() || shared.caps.pending() || shared.caps.recording_active();
            if let Err(error) = result {
                state.fail(error, false);
                continue;
            }
            if generation != state.generation {
                continue;
            }
            drop(state);
            shared.stop_workers();
            return;
        }
        if state.shell_managed
            && !state.shell_ready
            && !state.turnover
            && state.session.target == Lifecycle::Enable
        {
            drop(shared.wait(state, None));
            continue;
        }
        if let Some(next) = state.session.take_transition() {
            let generation = state.generation;
            drop(state);
            if backend.is_none() && next == Lifecycle::Enable {
                match InputSim::load(&path) {
                    Ok(value) => backend = Some(value),
                    Err(error) => {
                        let mut state = shared.lock();
                        state.fail(error, false);
                        state.session.finish_transition(true);
                        continue;
                    }
                }
            }
            let cleanup = cleanup(&mut output, backend.as_ref(), &shared);
            state = shared.lock();
            if !state.cleaned(
                generation,
                next,
                cleanup,
                output.pending() || shared.caps.pending() || shared.caps.recording_active(),
            ) {
                continue;
            }
            if next == Lifecycle::Quit {
                state.quit_done = true;
                state.session.finish_transition(false);
                continue;
            }
            if next == Lifecycle::Enable {
                state.capture_requested = true;
                while !state.capture_ready
                    && !state.capture_failed
                    && state.generation == generation
                    && !shared.exit()
                {
                    state = shared.wait(state, None);
                }
                if state.generation != generation {
                    let failed = state.session.failed;
                    state.session.finish_transition(failed);
                    continue;
                }
                if !state.capture_ready {
                    state.fail(
                        msg!(
                            "mac.message.keyboard_capture_did_not_become_ready",
                            "Keyboard capture did not become ready."
                        ),
                        false,
                    );
                    state.session.finish_transition(true);
                    continue;
                }
                if shared.caps.held.load(Ordering::Acquire) {
                    state.physical.insert(57);
                } else {
                    state.physical.remove(&57);
                }
                capture::sample(&mut state);
                let baseline = state
                    .physical
                    .iter()
                    .map(|&code| capture::key(code))
                    .filter(|key| *key != Key::NONE)
                    .collect::<Vec<_>>();
                let restart = if let Some(candidate) = state.pending_profile.as_ref() {
                    let mut core = typing_core::Core::new(candidate.profile.config.clone());
                    core.restart(baseline).map(|()| {
                        state.session.core = core;
                    })
                } else {
                    state.session.core.restart(baseline)
                };
                if let Err(error) = restart {
                    state.fail(error.diagnostic(), false);
                    state.session.finish_transition(true);
                    continue;
                }
                state.session.admission = true;
                state.error = None;
                state.finish_recovery("recovered");
            }
            if let Some(candidate) = state.pending_profile.take() {
                if next != Lifecycle::Enable {
                    state.session.core = typing_core::Core::new(candidate.profile.config);
                    state.session.core.pause();
                }
                state.active_profile = Some(candidate.document.clone());
                state.profile_valid = true;
                state.profile_result = Some(Ok(candidate.document));
            }
            state.session.finish_transition(false);
            continue;
        }
        if state.cleanup_needed {
            state.cleanup_needed = false;
            drop(state);
            let cleanup = cleanup(&mut output, backend.as_ref(), &shared);
            state = shared.lock();
            state.release_pending =
                output.pending() || shared.caps.pending() || shared.caps.recording_active();
            if let Err(error) = cleanup {
                state.error = Some(error);
            }
            continue;
        }
        if state.session.queue.is_empty() {
            state.session.check_inactivity(shared.started.elapsed());
        }
        if let Some(Work::Command(request)) = state.session.queue.pop_front() {
            let generation = state.generation;
            let clock = native::Clock::now();
            let execution = match state.session.resolve(request, clock.local()) {
                Ok(value) => value,
                Err(error) => {
                    state.fail(error.diagnostic(), false);
                    continue;
                }
            };
            let action = execution.action().clone();
            let navigation = execution.navigation();
            state.session.processing = true;
            drop(state);
            let cancelled = || {
                let state = shared.lock();
                state.generation != generation || !state.session.admission || shared.self_active()
            };
            let result = match action {
                Action::None => Ok(Outcome::Success),
                Action::Text(ref text) => output.execute_text(
                    text,
                    &mut |character, down| {
                        backend
                            .as_ref()
                            .ok_or_else(|| Message::from("InputSim is unavailable"))?
                            .unicode(character, down, shared.tag)
                    },
                    cancelled,
                    || physical_conflict(&shared, 0),
                    native::physical_flags,
                ),
                Action::Keys { .. } => match crate::plan::Plan::new(&action, navigation) {
                    Ok(plan) => output.execute(
                        &plan,
                        &mut |k, d, f| {
                            backend
                                .as_ref()
                                .ok_or(msg!(
                                    "mac.message.inputsim_is_unavailable",
                                    "InputSim is unavailable"
                                ))
                                .and_then(|b| {
                                    if k == 57 {
                                        if d { shared.caps.toggle() } else { Ok(()) }
                                    } else {
                                        shared.caps.post(b, k, d, f, shared.tag)
                                    }
                                })
                        },
                        cancelled,
                        |key| physical_conflict(&shared, key),
                        native::physical_flags,
                    ),
                    Err(error) => Err(error),
                },
                _ => Err(msg!(
                    "mac.message.this_mac_milestone_supports_navigation_and_key_editing_actions_only",
                    "This Mac milestone supports navigation and key editing actions only."
                )),
            };
            state = shared.lock();
            state.release_pending =
                output.pending() || shared.caps.pending() || shared.caps.recording_active();
            state.session.processing = false;
            let outcome = result.as_ref().copied().unwrap_or(Outcome::Failed);
            if let Err(error) = state.session.core.complete(execution, outcome) {
                state.fail(error.diagnostic(), false);
            }
            if let Err(error) = result {
                state.fail(error, false);
            }
            continue;
        }
        if shared.exit() {
            break;
        }
        let inactivity = state
            .session
            .admission
            .then(|| state.session.core.inactivity_deadline())
            .flatten()
            .map(|deadline| deadline.saturating_sub(shared.started.elapsed()));
        let recovery = state
            .recovery_deadline()
            .map(|deadline| deadline.saturating_duration_since(Instant::now()));
        let timeout = match (inactivity, recovery) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        drop(shared.wait(state, timeout));
    }
}

#[cfg(test)]
#[path = "input_tests.rs"]
mod tests;

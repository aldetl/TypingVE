#![cfg_attr(not(test), windows_subsystem = "windows")]
#[cfg(not(all(
    target_os = "windows",
    any(target_arch = "x86_64", target_arch = "x86")
)))]
compile_error!("The Windows host requires Windows x86 or x64.");

mod compatibility;
mod desktop;
mod distribution;
mod inputsim;
mod language;
mod logging;
mod output;
mod startup;
mod store;
mod store_instance;
mod ui;
mod update_network;
use typing_core::{JoinMessages, Message, MessageValue, msg};

use inputsim::{Character, DOWN, Event, InputSim, UP};
use output::{Backend, Output};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    sync::{
        Arc, Condvar, Mutex, OnceLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use typing_core::{
    Action, Chord, Config, Direction, HostControl, Key, KeyEvent, LocalDateTime, Modifiers, Outcome,
};
use typing_host::{DiagnosticOutput, Lifecycle, Session, Work as HostWork};
use windows_sys::Win32::{
    Foundation::*,
    Globalization::*,
    System::{LibraryLoader::GetModuleHandleW, SystemInformation::GetLocalTime},
    UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};

const WM_RPC: u32 = WM_APP + 1;
const WM_STATUS: u32 = WM_APP + 2;
const WM_TRAY: u32 = WM_APP + 3;
const WM_HOOK_HOTKEY: u32 = WM_APP + 6;
const ENABLE: usize = 1001;
const DISABLE: usize = 1002;
const QUIT: usize = 1003;
const SHOW: usize = 1004;
const TOGGLE: usize = 1005;
const WM_DESKTOP: u32 = WM_APP + 5;
const WM_STORE_SHOW: u32 = WM_APP + 86;
static INSTALL_QUIT_FAILED: AtomicBool = AtomicBool::new(false);
const MODIFIER_CODES: [u16; 8] = [160, 161, 162, 163, 164, 165, 91, 92];
fn modifier_keys() -> [Key; 8] {
    MODIFIER_CODES.map(|code| Key::from_code(code).unwrap())
}

fn wide(text: &(impl MessageValue + ?Sized)) -> Vec<u16> {
    language::render(&Message::value(text))
        .encode_utf16()
        .chain(Some(0))
        .collect()
}
fn modifier(key: Key) -> bool {
    MODIFIER_CODES.contains(&key.code())
}

// Native registration ownership and shortcut dispatch fencing stay together.
// Failed removals remain owned and block dispatch until checked reconciliation.
#[derive(Default)]
struct Hotkeys {
    owned: BTreeMap<i32, Chord>,
    active: Option<i32>,
    next_id: i32,
    epoch: u64,
    native_required: bool,
    blocked: bool,
}
trait HotkeyApi {
    fn register(&mut self, id: i32, chord: Chord) -> Result<(), Message>;
    fn unregister(&mut self, id: i32) -> Result<(), Message>;
}
struct NativeHotkeys(HWND);
impl HotkeyApi for NativeHotkeys {
    fn register(&mut self, id: i32, chord: Chord) -> Result<(), Message> {
        let ok = unsafe {
            RegisterHotKey(
                self.0,
                id,
                hotkey_modifiers(chord) | MOD_NOREPEAT,
                chord.key.code() as u32,
            )
        };
        native_hotkey_result(ok).map_err(|error| {
            msg!(
                "main.detail",
                "{text}\r\n{error}",
                text = msg!("settings.register", "Register shortcut"),
                error = error
            )
        })
    }
    fn unregister(&mut self, id: i32) -> Result<(), Message> {
        native_hotkey_result(unsafe { UnregisterHotKey(self.0, id) }).map_err(|error| {
            msg!(
                "main.detail",
                "{text}\r\n{error}",
                text = msg!(
                    "settings.unregister",
                    "Remove shortcut registration {arg0}",
                    arg0 = id
                ),
                error = error
            )
        })
    }
}
fn native_hotkey_result(ok: BOOL) -> Result<(), Message> {
    if ok != 0 {
        Ok(())
    } else {
        Err(msg!(
            "main.global_hotkey_update_failed",
            "global hotkey update failed: {arg0}",
            arg0 = std::io::Error::last_os_error()
        ))
    }
}
impl Hotkeys {
    fn failure(&self, error: Message) -> Message {
        if self.blocked {
            msg!(
                "settings.shortcut_recovery_failed",
                "Shortcut cleanup or restoration is incomplete. Shortcut input is suspended: {arg0}",
                arg0 = error
            )
        } else {
            error
        }
    }
    fn invalidate(&mut self) {
        // Saturation blocks dispatch rather than ever accepting a wrapped token.
        if let Some(epoch) = self.epoch.checked_add(1) {
            self.epoch = epoch;
        } else {
            self.blocked = true;
        }
    }
    fn acquire(&mut self, api: &mut impl HotkeyApi, chord: Chord) -> Result<i32, Message> {
        if self.next_id > 0xbfff {
            return Err(msg!(
                "settings.shortcut_ids_exhausted",
                "Shortcut registration identities exhausted; restart TypingVE."
            ));
        }
        let id = self.next_id;
        self.next_id += 1;
        api.register(id, chord)?;
        self.owned.insert(id, chord);
        Ok(id)
    }
    fn retire(&mut self, api: &mut impl HotkeyApi, id: i32) -> Result<(), Message> {
        if self.active == Some(id) {
            self.active = None;
        }
        match api.unregister(id) {
            Ok(()) => {
                self.owned.remove(&id);
                Ok(())
            }
            Err(error) => {
                self.blocked = true;
                Err(error)
            }
        }
    }
    fn cleanup(&mut self, api: &mut impl HotkeyApi) -> Result<(), Message> {
        let mut errors = Vec::new();
        for id in self.owned.keys().copied().collect::<Vec<_>>() {
            if let Err(error) = self.retire(api, id) {
                errors.push(error);
            }
        }
        self.blocked = !errors.is_empty() || self.epoch == u64::MAX;
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors.join("\r\n"))
        }
    }
    fn configure(
        &mut self,
        api: &mut impl HotkeyApi,
        chord: Option<Chord>,
        native_required: bool,
    ) -> Result<(), Message> {
        // The lifecycle route survives an empty chord and failed native calls.
        self.native_required = native_required;
        if !self.blocked
            && self.active.and_then(|id| self.owned.get(&id).copied())
                == chord.filter(|_| native_required)
        {
            return Ok(());
        }
        self.invalidate();
        self.cleanup(api)?;
        if let Some(chord) = chord.filter(|_| native_required) {
            match self.acquire(api, chord) {
                Ok(id) => self.active = Some(id),
                Err(error) => {
                    self.blocked = true;
                    return Err(error);
                }
            }
        }
        Ok(())
    }
    fn replace(
        &mut self,
        api: &mut impl HotkeyApi,
        old: Option<Chord>,
        new: Option<Chord>,
        save: impl FnOnce() -> Result<(), Message>,
    ) -> Result<(), Message> {
        // Reconcile retained ownership without reacquiring the obsolete chord.
        // Clear/replacement must remain possible when restoration was rejected.
        self.invalidate();
        if self.blocked {
            self.cleanup(api)?;
        }
        let prepared = new.map(|chord| self.acquire(api, chord)).transpose()?;
        if let Some(id) = self.active
            && let Err(error) = self.retire(api, id)
        {
            let mut errors = vec![error];
            if let Some(candidate) = prepared
                && let Err(error) = self.retire(api, candidate)
            {
                errors.push(error);
            }
            return Err(errors.join("\r\n"));
        }
        // Validation-only registrations must be gone before a hook-mode save.
        let preparation = if !self.native_required {
            prepared
                .map(|id| self.retire(api, id))
                .transpose()
                .map(|_| ())
        } else {
            Ok(())
        };
        let result = preparation.and_then(|()| save());
        if let Err(error) = result {
            let mut errors = vec![error];
            // A failed removal remains unresolved; do not retry it in this transaction.
            if !self.blocked {
                if let Err(error) = self.cleanup(api) {
                    errors.push(error);
                }
                if !self.blocked
                    && self.native_required
                    && let Some(chord) = old
                {
                    match self.acquire(api, chord) {
                        Ok(id) => self.active = Some(id),
                        Err(error) => {
                            self.blocked = true;
                            errors.push(error);
                        }
                    }
                }
            }
            return Err(errors.join("\r\n"));
        }
        self.active = prepared.filter(|_| self.native_required);
        Ok(())
    }
    fn accepts_native(&self, id: usize, packed: isize) -> bool {
        !self.blocked
            && self.active.is_some_and(|active| {
                active as usize == id
                    && self.owned.get(&active).is_some_and(|chord| {
                        (packed as u32 & 0xffff) == hotkey_modifiers(*chord)
                            && ((packed as u32 >> 16) & 0xffff) == chord.key.code() as u32
                    })
            })
    }
    fn accepts_hook(&self, epoch: u64) -> bool {
        !self.blocked && self.epoch != u64::MAX && self.active.is_none() && self.epoch == epoch
    }
}

struct State {
    host: Session,
    profiles: typing_host::profiles::Activation,
    hotkeys: Hotkeys,
    physical: BTreeSet<Key>,
    visible: BTreeSet<Key>,
    effective: BTreeSet<Key>,
    command_modifiers: BTreeSet<Key>,
    modifier_events: BTreeMap<Key, Event>,
    physical_version: u64,
    left_shift_pending: bool,
    caps_on: bool,
    caps_down: bool,
    caps_restore: Option<bool>,
    hook: HHOOK,
    reset_after: Option<(u64, ui::keyboard_state::Snapshot)>,
    reset_error: Option<Message>,
}

impl std::ops::Deref for State {
    type Target = Session;
    fn deref(&self) -> &Session {
        &self.host
    }
}
impl std::ops::DerefMut for State {
    fn deref_mut(&mut self) -> &mut Session {
        &mut self.host
    }
}

#[derive(Clone, Debug)]
struct DiagnosticEvent {
    key: u16,
    down: bool,
    shift: bool,
    alt: bool,
    control: bool,
}

struct Shared {
    state: Mutex<State>,
    ready: Condvar,
    generation: AtomicU64,
    started: Instant,
    tag: usize,
    main_window: AtomicU64,
    hook_window: AtomicU64,
    diagnostic_events: std::sync::mpsc::SyncSender<DiagnosticEvent>,
}

impl Shared {
    fn reset_keyboard(&self) -> Result<u64, Message> {
        if !ui::desktop_ready() {
            return Err(msg!(
                "keyboard.desktop_unavailable",
                "Reset unavailable: input desktop is unavailable."
            ));
        }
        let mut state = self.state.lock().unwrap();
        if state.profiles.pending.is_some()
            || (state.target == Lifecycle::Enable && !state.profiles.valid)
        {
            return Err(msg!(
                "keyboard.reset_blocked",
                "Reset unavailable during profile activation or without a valid active profile."
            ));
        }
        let id = state.host.request_keyboard_reset().ok_or_else(|| {
            msg!(
                "keyboard.reset_busy",
                "Reset unavailable while keyboard handling is changing, paused or exiting."
            )
        })?;
        state.reset_after = None;
        state.reset_error = None;
        let target = state.target;
        self.generation.fetch_add(1, Ordering::SeqCst);
        self.ready.notify_one();
        drop(state);
        logging::info(
            "lifecycle",
            format_args!("keyboard reset requested id={id} target={target:?}"),
        );
        Ok(id)
    }
    fn finish_keyboard_reset(&self, id: Option<u64>, error: Option<&Message>) {
        let Some(id) = id else { return };
        {
            let mut state = self.state.lock().unwrap();
            if !state.host.keyboard_reset.is_some_and(|reset| {
                reset.id == id && reset.outcome == typing_host::ResetOutcome::Pending
            }) {
                return;
            }
            state.host.finish_keyboard_reset(id, error.is_some());
            if state
                .host
                .keyboard_reset
                .is_some_and(|reset| reset.id == id)
            {
                state.reset_error = error.cloned();
            }
        }
        let sample = ui::keyboard_state::capture(self);
        logging::info(
            "lifecycle",
            format_args!(
                "keyboard reset completed id={id} failed={}",
                error.is_some()
            ),
        );
        let mut state = self.state.lock().unwrap();
        if state
            .host
            .keyboard_reset
            .is_some_and(|reset| reset.id == id)
        {
            state.reset_after = Some((id, sample));
        }
    }
    fn lifecycle(&self, next: Lifecycle) {
        let mut state = self.state.lock().unwrap();
        if next == Lifecycle::Quit {
            state.profiles.cancel(msg!(
                "main.profile_activation_cancelled_by_quit",
                "Profile activation cancelled by Quit"
            ));
        }
        if next == Lifecycle::Enable && !state.profiles.valid && state.profiles.pending.is_none() {
            drop(state);
            self.status(
                &msg!(
                    "main.open_or_create_a_valid_profile",
                    "Open or create a valid profile before enabling keyboard commands"
                ),
                false,
                true,
            );
            return;
        }
        if !state.host.request(next) {
            return;
        }
        self.generation.fetch_add(1, Ordering::SeqCst);
        self.ready.notify_one();
        drop(state);
        logging::info("lifecycle", format_args!("requested {next:?}"));
    }
    fn pause(&self, paused: bool) {
        self.recover(paused, false);
    }
    fn recover(&self, paused: bool, new_cycle: bool) {
        let mut state = self.state.lock().unwrap();
        let changed = state.host.recover(paused, new_cycle);
        if paused || changed {
            state.profiles.cancel(msg!(
                "main.profile_activation_cancelled_by_desktop_pause",
                "Profile activation cancelled by desktop pause"
            ));
        }
        if changed {
            self.generation.fetch_add(1, Ordering::SeqCst);
            self.ready.notify_one();
            logging::info(
                "lifecycle",
                format_args!("recovery paused={paused} new_cycle={new_cycle}"),
            );
        }
    }
    fn status(&self, text: &(impl MessageValue + ?Sized), quit: bool, failed: bool) {
        let text = Message::value(text);
        if failed {
            logging::error("lifecycle", format_args!("{text}"));
        } else {
            logging::info("lifecycle", format_args!("{text}"));
        }
        let notice = Box::into_raw(Box::new((text, quit, failed)));
        if unsafe {
            PostMessageW(
                self.main_window.load(Ordering::SeqCst) as HWND,
                WM_STATUS,
                0,
                notice as LPARAM,
            )
        } == 0
        {
            unsafe {
                drop(Box::from_raw(notice));
            }
        }
    }
}

static SHARED: OnceLock<Arc<Shared>> = OnceLock::new();

type Work = Box<dyn FnOnce() -> Result<(), Message> + Send>;
struct Call {
    work: Option<Work>,
    result: Option<Result<(), Message>>,
}

fn on_window_thread(
    window: HWND,
    work: impl FnOnce() -> Result<(), Message> + Send + 'static,
) -> Result<(), Message> {
    let mut call = Call {
        work: Some(Box::new(work)),
        result: None,
    };
    unsafe {
        SendMessageW(window, WM_RPC, 0, &mut call as *mut Call as LPARAM);
    }
    call.result.unwrap_or_else(|| {
        Err(msg!(
            "main.native_window_dispatcher_unavailable",
            "native window dispatcher unavailable"
        ))
    })
}

unsafe fn dispatch_call(l: LPARAM) -> LRESULT {
    let call = unsafe { &mut *(l as *mut Call) };
    call.result = Some(call.work.take().unwrap()());
    0
}

unsafe extern "system" fn hook_window(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if message == WM_RPC {
        return unsafe { dispatch_call(l) };
    }
    unsafe { DefWindowProcW(window, message, w, l) }
}

fn normalize_native(event: &KBDLLHOOKSTRUCT) -> Option<Key> {
    // Native virtual keys are 1..=254. Reject shared sentinels and invalid
    // values before narrowing so they cannot enter held-key tracking.
    if !(1..=254).contains(&event.vkCode) {
        return None;
    }
    let key = match event.vkCode as u16 {
        VK_SHIFT => {
            if event.scanCode == 0x36 {
                VK_RSHIFT
            } else {
                VK_LSHIFT
            }
        }
        VK_CONTROL => {
            if event.flags & LLKHF_EXTENDED != 0 {
                VK_RCONTROL
            } else {
                VK_LCONTROL
            }
        }
        VK_MENU => {
            if event.flags & LLKHF_EXTENDED != 0 {
                VK_RMENU
            } else {
                VK_LMENU
            }
        }
        key => key,
    };
    Key::from_code(key)
}

fn hotkey_modifiers(chord: Chord) -> u32 {
    let mut flags = 0;
    for (generic, left, right, native) in [
        (
            Modifiers::CONTROL,
            Modifiers::LEFT_CONTROL,
            Modifiers::RIGHT_CONTROL,
            MOD_CONTROL,
        ),
        (
            Modifiers::ALT,
            Modifiers::LEFT_ALT,
            Modifiers::RIGHT_ALT,
            MOD_ALT,
        ),
        (
            Modifiers::SHIFT,
            Modifiers::LEFT_SHIFT,
            Modifiers::RIGHT_SHIFT,
            MOD_SHIFT,
        ),
    ] {
        if chord.modifiers.contains(generic)
            || chord.modifiers.contains(left)
            || chord.modifiers.contains(right)
        {
            flags |= native;
        }
    }
    flags
}

fn held_hotkey(state: &State, key: Key) -> bool {
    let Some(chord) = state.core.config().global_hotkey else {
        return false;
    };
    if key != chord.key {
        return false;
    }
    let held = &state.physical;
    let mut flags = 0;
    if held.contains(&Key::LEFT_CONTROL) || held.contains(&Key::RIGHT_CONTROL) {
        flags |= MOD_CONTROL;
    }
    if held.contains(&Key::LEFT_ALT) || held.contains(&Key::RIGHT_ALT) {
        flags |= MOD_ALT;
    }
    if held.contains(&Key::LEFT_SHIFT) || held.contains(&Key::RIGHT_SHIFT) {
        flags |= MOD_SHIFT;
    }
    flags == hotkey_modifiers(chord)
}

fn visible_caps(state: &mut State, key: Key, down: bool, own: bool) {
    if key != Key::CAPS_LOCK {
        return;
    }
    if down && !state.caps_down {
        state.caps_on = !state.caps_on;
        if !own && let Some(target) = state.caps_restore.as_mut() {
            *target = !*target;
        }
    }
    state.caps_down = down;
}
unsafe extern "system" fn keyboard_hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code != HC_ACTION as i32 {
        return unsafe { CallNextHookEx(0, code, w, l) };
    }
    let event = unsafe { &*(l as *const KBDLLHOOKSTRUCT) };
    let Some(key) = normalize_native(event) else {
        return unsafe { CallNextHookEx(0, code, w, l) };
    };
    let shared = SHARED.get().unwrap();
    let down = event.flags & LLKHF_UP == 0;
    let mut state = shared.state.lock().unwrap();
    if event.flags & LLKHF_INJECTED != 0 && event.dwExtraInfo == shared.tag {
        visible_caps(&mut state, key, down, true);
        if modifier(key) {
            if down {
                state.effective.insert(key);
                if state.processing {
                    state.command_modifiers.insert(key);
                }
            } else {
                state.effective.remove(&key);
                state.command_modifiers.remove(&key);
            }
        }
        drop(state);
        return unsafe { CallNextHookEx(0, code, w, l) };
    }
    let repeated = state.physical.contains(&key);
    state.physical_version += 1;
    if down {
        state.physical.insert(key);
    } else {
        state.physical.remove(&key);
    }
    let was_visible = state.visible.contains(&key);
    let mut consume = false;
    if down && held_hotkey(&state, key) {
        if !repeated && !state.hotkeys.blocked {
            unsafe {
                PostMessageW(
                    shared.main_window.load(Ordering::SeqCst) as HWND,
                    WM_HOOK_HOTKEY,
                    state.hotkeys.epoch as u32 as usize,
                    (state.hotkeys.epoch >> 32) as u32 as isize,
                );
            }
        }
        consume = true;
    } else if state.admission {
        let (handled, admitted) = state.host.input(
            KeyEvent {
                key,
                direction: if down { Direction::Down } else { Direction::Up },
            },
            shared.started.elapsed(),
        );
        consume = handled;
        if admitted {
            shared.ready.notify_one();
        }
    }
    if modifier(key) {
        if down && !consume {
            state.visible.insert(key);
        }
        if !down {
            state.visible.remove(&key);
        }
        if state.processing {
            let hardware_left_release = !down
                && key == Key::LEFT_SHIFT
                && event.flags & LLKHF_INJECTED == 0
                && was_visible
                && !state.command_modifiers.contains(&key)
                && !state.left_shift_pending;
            consume = !hardware_left_release;
        } else if !down && !was_visible {
            consume = true;
        }
        if !consume {
            if down {
                state.effective.insert(key);
            } else {
                state.effective.remove(&key);
            }
        }
    }
    if !consume {
        visible_caps(&mut state, key, down, false);
    }
    let _ = shared.diagnostic_events.try_send(DiagnosticEvent {
        key: key.code(),
        down,
        shift: state.physical.contains(&Key::LEFT_SHIFT)
            || state.physical.contains(&Key::RIGHT_SHIFT),
        alt: state.physical.contains(&Key::LEFT_ALT) || state.physical.contains(&Key::RIGHT_ALT),
        control: state.physical.contains(&Key::LEFT_CONTROL)
            || state.physical.contains(&Key::RIGHT_CONTROL),
    });
    drop(state);
    if consume {
        1
    } else {
        unsafe { CallNextHookEx(0, code, w, l) }
    }
}

#[derive(Clone)]
struct WindowsBackend {
    window: HWND,
    api: Arc<InputSim>,
    shared: Arc<Shared>,
}

impl Backend for WindowsBackend {
    fn key(&mut self, key: Key) -> Result<Event, Message> {
        self.api.key(key.code())
    }
    fn character(&mut self, character: char) -> Result<Character, Message> {
        self.api.character(character)
    }
    fn submit(&mut self, event: Event, direction: u32) -> Result<(), Message> {
        let shared = &self.shared;
        let (version, logical) = {
            let mut state = shared.state.lock().unwrap();
            let logical = state
                .modifier_events
                .iter()
                .find(|(_, value)| **value == event)
                .map(|(key, _)| *key);
            state.left_shift_pending = direction == DOWN && logical == Some(Key::LEFT_SHIFT);
            (state.physical_version, logical)
        };
        // Native submission runs on the worker while capture keeps pumping.
        let result = self.api.submit(event, direction, shared.tag);
        let mut state = shared.state.lock().unwrap();
        state.left_shift_pending = false;
        if result.is_ok()
            && version == state.physical_version
            && let Some(key) = logical
        {
            if direction == DOWN {
                state.effective.insert(key);
            } else {
                state.effective.remove(&key);
            }
        }
        result
    }
}

fn begin_output(output: &mut Output<WindowsBackend>) -> Result<(), Message> {
    output.begin()?;
    let backend = &mut output.backend;
    let mut identities = BTreeMap::new();
    for key in modifier_keys() {
        identities.insert(key, backend.key(key)?);
    }
    let suppress = {
        let mut state = backend.shared.state.lock().unwrap();
        state.processing = true;
        state.modifier_events = identities.clone();
        state.command_modifiers.clear();
        state.effective.iter().copied().collect::<Vec<_>>()
    };
    for key in suppress {
        if let Some(event) = identities.get(&key) {
            backend.submit(*event, UP)?;
        }
    }
    Ok(())
}

fn reconcile(output: &mut Output<WindowsBackend>) -> Result<(), Message> {
    let mut failed = BTreeSet::new();
    let blocked = output.held_events().to_vec();
    let mut errors = Vec::new();
    loop {
        let next = {
            let state = output.backend.shared.state.lock().unwrap();
            modifier_keys().into_iter().find_map(|key| {
                let desired = state.physical.contains(&key) && state.visible.contains(&key);
                (desired != state.effective.contains(&key)
                    && !failed.contains(&key)
                    && !state
                        .modifier_events
                        .get(&key)
                        .is_some_and(|event| blocked.contains(event)))
                .then_some((key, desired, state.modifier_events.get(&key).copied()))
            })
        };
        let Some((key, down, event)) = next else {
            break;
        };
        let result = event
            .ok_or_else(|| msg!("output.modifier_identity", "modifier identity unavailable"))
            .and_then(|event| output.backend.submit(event, if down { DOWN } else { UP }));
        if let Err(error) = result {
            failed.insert(key);
            errors.push(error);
        }
    }
    let mut state = output.backend.shared.state.lock().unwrap();
    state.processing = false;
    state.command_modifiers.clear();
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join(", "))
    }
}

fn set_caps(output: &mut Output<WindowsBackend>, wanted: bool) -> Result<(), Message> {
    let current = output.backend.shared.state.lock().unwrap().caps_on;
    if current == wanted {
        return Ok(());
    }
    let event = output.backend.key(Key::CAPS_LOCK)?;
    if output.held_events().contains(&event) {
        return Err(msg!(
            "main.caps_lock_release_remains_outstanding",
            "Caps Lock release remains outstanding"
        ));
    }
    output.down(event)?;
    output.up(event)?;
    if output.backend.shared.state.lock().unwrap().caps_on == wanted {
        Ok(())
    } else {
        Err(msg!(
            "main.caps_lock_changed_during_character_setup",
            "Caps Lock changed during character setup"
        ))
    }
}

fn restore_caps(output: &mut Output<WindowsBackend>) -> Result<(), Message> {
    loop {
        let target = output.backend.shared.state.lock().unwrap().caps_restore;
        let Some(target) = target else {
            return Ok(());
        };
        set_caps(output, target)?;
        let mut state = output.backend.shared.state.lock().unwrap();
        if state.caps_restore == Some(state.caps_on) {
            state.caps_restore = None;
            return Ok(());
        }
    }
}

fn finish_output(output: &mut Output<WindowsBackend>, retry: bool) -> Result<(), Message> {
    let mut errors = Vec::new();
    for result in [
        output.cleanup(retry),
        reconcile(output),
        restore_caps(output),
    ] {
        if let Err(error) = result {
            errors.push(error);
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("; "))
    }
}
fn cancelled(shared: &Shared, generation: u64) -> bool {
    shared.generation.load(Ordering::SeqCst) != generation
}

fn tap(output: &mut Output<WindowsBackend>, event: Event, generation: u64) -> Result<(), Message> {
    if cancelled(&output.backend.shared, generation) {
        return Err(msg!("main.cancelled", "cancelled"));
    }
    output.down(event)?;
    output.up(event)
}

fn execute(
    output: &mut Output<WindowsBackend>,
    action: &Action,
    generation: u64,
) -> Result<(), Message> {
    if cancelled(&output.backend.shared, generation) {
        return Err(msg!("main.cancelled", "cancelled"));
    }
    begin_output(output)?;
    match action {
        Action::Keys { keys, count, delay } => {
            let identities = keys
                .iter()
                .map(|key| output.backend.key(*key))
                .collect::<Result<Vec<_>, _>>()?;
            let Some((last, modifiers)) = identities.split_last() else {
                return Ok(());
            };
            for event in modifiers {
                if cancelled(&output.backend.shared, generation) {
                    return Err(msg!("main.cancelled", "cancelled"));
                }
                output.down(*event)?;
            }
            for _ in 0..*count {
                tap(output, *last, generation)?;
                if !delay.is_zero() {
                    let state = output.backend.shared.state.lock().unwrap();
                    let _ = output
                        .backend
                        .shared
                        .ready
                        .wait_timeout_while(state, *delay, |_| {
                            !cancelled(&output.backend.shared, generation)
                        })
                        .unwrap();
                }
            }
        }
        Action::Text(text) => {
            {
                let mut state = output.backend.shared.state.lock().unwrap();
                state.caps_restore = Some(state.caps_on);
            }
            for character in text.chars() {
                if cancelled(&output.backend.shared, generation) {
                    return Err(msg!("main.cancelled", "cancelled"));
                }
                let plan = output.backend.character(character)?;
                set_caps(output, false)?;
                for event in &plan.modifiers[..plan.modifier_count as usize] {
                    if cancelled(&output.backend.shared, generation) {
                        return Err(msg!("main.cancelled", "cancelled"));
                    }
                    output.down(*event)?;
                }
                tap(output, plan.key, generation)?;
                for event in plan.modifiers[..plan.modifier_count as usize].iter().rev() {
                    output.up(*event)?;
                }
            }
        }
        Action::None | Action::HostControl(_) => {}
    }
    Ok(())
}

fn locale_designator(kind: u32) -> String {
    let mut buffer = [0u16; 64];
    let count = unsafe {
        GetLocaleInfoEx(
            std::ptr::null(),
            kind,
            buffer.as_mut_ptr(),
            buffer.len() as i32,
        )
    };
    if count > 0 {
        String::from_utf16_lossy(&buffer[..count as usize - 1])
    } else {
        String::new()
    }
}

fn sample_baseline(is_down: impl Fn(u16) -> bool) -> BTreeSet<Key> {
    (1..=254)
        .filter(|code| !matches!(code, 1 | 2 | 4 | 5 | 6))
        // Aggregate modifier states duplicate the left/right identities used
        // by normalize_native; no normalized release could clear an aggregate.
        .filter(|code| !matches!(*code, VK_SHIFT | VK_CONTROL | VK_MENU))
        .filter(|code| is_down(*code))
        .filter_map(Key::from_code)
        .collect()
}
fn worker(shared: Arc<Shared>, mut output: Output<WindowsBackend>) {
    let mut cancelled_execution = false;
    loop {
        let mut state = shared.state.lock().unwrap();
        while state.desired.is_none() && (!state.admission || state.queue.is_empty()) {
            if state.host.check_inactivity(shared.started.elapsed()) {
                break;
            }
            state = shared
                .ready
                .wait_timeout(state, Duration::from_millis(100))
                .unwrap()
                .0;
        }
        if let Some(lifecycle) = state.host.take_transition() {
            let reset_id = state
                .host
                .keyboard_reset
                .filter(|reset| reset.outcome == typing_host::ResetOutcome::Pending)
                .map(|reset| reset.id);
            drop(state);
            let cleanup = finish_output(&mut output, !cancelled_execution);
            cancelled_execution = false;
            if let Err(error) = &cleanup {
                let mut state = shared.state.lock().unwrap();
                if state.profiles.pending.is_some() {
                    logging::error(
                        "profile",
                        format_args!("activation cleanup failed: {error}"),
                    );
                }
                state.profiles.cancel(msg!(
                    "main.cleanup_failed",
                    "Cleanup failed: {error}",
                    error = error
                ));
                state.host.finish_transition(true);
                drop(state);
                shared.finish_keyboard_reset(reset_id, Some(error));
                shared.status(
                    &msg!(
                        "main.cleanup_failed",
                        "Cleanup failed: {error}",
                        error = error
                    ),
                    lifecycle == Lifecycle::Quit,
                    true,
                );
                if lifecycle == Lifecycle::Quit {
                    break;
                }
                continue;
            }
            let next = lifecycle;
            let hook_shared = shared.clone();
            let prepare = if next == Lifecycle::Enable {
                let prepare_shared = shared.clone();
                let window = shared.main_window.load(Ordering::SeqCst) as HWND;
                // This is native lifecycle preparation, not presentation. Remove
                // the fallback before capture can admit output matching it.
                on_window_thread(window, move || {
                    let needed = {
                        let state = prepare_shared.state.lock().unwrap();
                        state.target == Lifecycle::Enable
                            && !state.paused
                            && state.desired.is_none()
                    };
                    if needed {
                        configure_hotkey(window, &prepare_shared, false)
                    } else {
                        Ok(())
                    }
                })
            } else {
                Ok(())
            };
            let result = prepare.and_then(|()| on_window_thread(output.backend.window, move || {
                let mut state = hook_shared.state.lock().unwrap();
                desktop::replace_hook(&mut state.hook, false)?;
                if next == Lifecycle::Enable {
                    if state.desired.is_some() {
                        return Ok(());
                    }
                    if state.paused || !ui::desktop_ready() {
                        return Err(msg!("main.input_desktop_is_unavailable_capture_remains", "Input desktop is unavailable; capture remains stopped. Use Enable to retry when it is available."));
                    }
                    desktop::replace_hook(&mut state.hook, true)?;
                    let baseline = sample_baseline(|code| {
                        (unsafe { GetAsyncKeyState(code as i32) }) as u16 & 0x8000 != 0
                    });
                    state.caps_on = unsafe { GetKeyState(VK_CAPITAL as i32) } & 1 != 0;
                    state.caps_down = baseline.contains(&Key::CAPS_LOCK);
                    state.physical = baseline.clone();
                    state.visible = baseline.clone();
                    state.effective = baseline
                        .iter()
                        .filter(|key| modifier(**key))
                        .copied()
                        .collect();
                    if let Some(config) = state.profiles.commit() {
                        logging::info("profile", format_args!("activated name={}", state.profiles.name()));
                        state.host.core = typing_core::Core::new(config);
                    }
                    state
                        .core
                        .restart(baseline)
                        .map_err(|error| error.diagnostic())?;
                    // A later lifecycle request must keep admission closed.
                    state.admission = state.desired.is_none()
                        && !state.paused
                        && state.target == Lifecycle::Enable;
                } else if next == Lifecycle::Disable
                    && !state.paused
                    && state.target == Lifecycle::Disable
                {
                    if let Some(config) = state.profiles.commit() {
                        logging::info("profile", format_args!("activated name={}", state.profiles.name()));
                        state.host.core = typing_core::Core::new(config);
                        state.host.core.pause();
                    }
                    if reset_id.is_some_and(|id| state.host.keyboard_reset.is_some_and(|reset|
                        reset.id == id && reset.outcome == typing_host::ResetOutcome::Pending))
                        && state.desired.is_none()
                    {
                        if !ui::desktop_ready() {
                            return Err(msg!("keyboard.desktop_unavailable", "Reset unavailable: input desktop is unavailable."));
                        }
                        // These caches also drive modifier reconciliation. Rebase
                        // them together after cleanup; clearing physical alone
                        // would invent a release against the old effective set.
                        let baseline = sample_baseline(|code| {
                            (unsafe { GetAsyncKeyState(code as i32) }) as u16 & 0x8000 != 0
                        });
                        if !ui::desktop_ready() {
                            return Err(msg!("keyboard.desktop_unavailable", "Reset unavailable: input desktop is unavailable."));
                        }
                        state.host.core.reset_disabled().map_err(|error| error.diagnostic())?;
                        state.physical = baseline.clone();
                        state.visible = baseline.clone();
                        state.effective = baseline.iter().filter(|key| modifier(**key)).copied().collect();
                        state.physical_version = state.physical_version.wrapping_add(1);
                        state.left_shift_pending = false;
                        state.caps_down = baseline.contains(&Key::CAPS_LOCK);
                        state.caps_on = unsafe { GetKeyState(VK_CAPITAL as i32) } & 1 != 0;
                    }
                }
                Ok(())
            }));
            {
                let mut state = shared.state.lock().unwrap();
                if let Err(error) = &result {
                    if state.profiles.pending.is_some() {
                        logging::error(
                            "profile",
                            format_args!("activation native readiness failed: {error}"),
                        );
                    }
                    state.profiles.cancel(msg!(
                        "main.native_readiness",
                        "Native readiness: {error}",
                        error = error
                    ));
                }
                state.host.finish_transition(result.is_err());
            }
            shared.finish_keyboard_reset(reset_id, result.as_ref().err());
            match result {
                Ok(()) => {
                    let actual = shared.state.lock().unwrap().host.status().to_owned();
                    shared.status(&actual, next == Lifecycle::Quit, false);
                }
                Err(error) => shared.status(&error, next == Lifecycle::Quit, true),
            }
            if next == Lifecycle::Quit {
                break;
            }
            continue;
        }
        let work = state.queue.pop_front().unwrap();
        let generation = shared.generation.load(Ordering::SeqCst);
        let request = match work {
            HostWork::Command(request) => request,
            HostWork::Diagnostic(action) => {
                drop(state);
                let result = (|| {
                    if !output.backend.shared.state.lock().unwrap().processing {
                        begin_output(&mut output)?;
                    }
                    let key = match action {
                        DiagnosticOutput::Down(key) | DiagnosticOutput::Up(key) => key,
                    };
                    let event = output.backend.key(key)?;
                    match action {
                        DiagnosticOutput::Down(_) => output.down(event),
                        DiagnosticOutput::Up(_) => {
                            output.up(event)?;
                            finish_output(&mut output, false)
                        }
                    }
                })();
                if let Err(error) = result {
                    let _ = finish_output(&mut output, false);
                    shared.status(&error, false, true);
                }
                continue;
            }
        };
        let am = locale_designator(LOCALE_S1159);
        let pm = locale_designator(LOCALE_S2359);
        let mut local: SYSTEMTIME = unsafe { std::mem::zeroed() };
        unsafe {
            GetLocalTime(&mut local);
        }
        let execution = match state.host.resolve(
            request,
            LocalDateTime {
                year: local.wYear,
                month: local.wMonth as u8,
                day: local.wDay as u8,
                hour: local.wHour as u8,
                minute: local.wMinute as u8,
                am: &am,
                pm: &pm,
            },
        ) {
            Ok(execution) => execution,
            Err(error) => {
                drop(state);
                shared.status(&error.diagnostic(), false, true);
                continue;
            }
        };
        drop(state);
        let action = execution.action().clone();
        let result = match action {
            Action::None | Action::HostControl(_) => Ok(()),
            _ => execute(&mut output, &action, generation),
        };
        let was_cancelled = cancelled(&shared, generation);
        cancelled_execution = was_cancelled;
        let cleanup = if was_cancelled {
            Ok(())
        } else {
            finish_output(&mut output, false)
        };
        let outcome = if was_cancelled {
            Outcome::Cancelled
        } else if result.is_ok() && cleanup.is_ok() {
            Outcome::Success
        } else {
            Outcome::Failed
        };
        let mut state = shared.state.lock().unwrap();
        if let Err(error) = state.core.complete(execution, outcome) {
            logging::error("core", format_args!("completion failed: {error}"));
        }
        if !was_cancelled && cleanup.is_err() {
            state.host.finish_transition(true);
        }
        drop(state);
        if let Err(error) = result {
            logging::error("output", format_args!("{error}"));
        }
        if let Err(error) = cleanup {
            shared.status(&error, false, true);
        }
        if let Action::HostControl(control) = action {
            let command = match control {
                HostControl::Enable => ENABLE,
                HostControl::Disable => DISABLE,
            };
            unsafe {
                PostMessageW(
                    shared.main_window.load(Ordering::SeqCst) as HWND,
                    WM_COMMAND,
                    command,
                    0,
                );
            }
        }
    }
}

fn configure_hotkey(window: HWND, shared: &Shared, registered: bool) -> Result<(), Message> {
    let mut state = shared.state.lock().unwrap();
    let chord = state.core.config().global_hotkey;
    let result = state
        .hotkeys
        .configure(&mut NativeHotkeys(window), chord, registered);
    result.map_err(|error| state.hotkeys.failure(error))
}
fn tray_menu(next: Lifecycle) -> Result<HMENU, Message> {
    unsafe {
        let menu = CreatePopupMenu();
        if menu == 0 {
            return Err(Message::from(std::io::Error::last_os_error().to_string()));
        }
        for (id, label) in [
            (SHOW, msg!("ui.show_window", "Show Window")),
            (
                TOGGLE,
                if next == Lifecycle::Enable {
                    msg!("ui.enable", "Enable")
                } else {
                    msg!("ui.disable", "Disable")
                },
            ),
            (QUIT, msg!("ui.exit", "Exit")),
        ] {
            if AppendMenuW(menu, MF_STRING, id, wide(&label).as_ptr()) == 0 {
                let error = Message::from(std::io::Error::last_os_error().to_string());
                DestroyMenu(menu);
                return Err(error);
            }
        }
        Ok(menu)
    }
}

unsafe extern "system" fn main_window(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if message == WM_RPC {
        return unsafe { dispatch_call(l) };
    }
    let shared = SHARED.get().unwrap();
    if let Some(result) = ui::message(window, message, w, l) {
        return result;
    }
    match message {
        value if value == WM_APP + 40 => {
            ui::show_about(window);
            0
        }
        WM_COMMAND => {
            match w & 0xffff {
                ENABLE => shared.lifecycle(Lifecycle::Enable),
                DISABLE => shared.lifecycle(Lifecycle::Disable),
                TOGGLE => {
                    let next = shared.state.lock().unwrap().host.toggle_target();
                    shared.lifecycle(next);
                }
                QUIT if ui::confirm_exit() => shared.lifecycle(Lifecycle::Quit),
                _ => {}
            }
            0
        }
        WM_HOTKEY | WM_HOOK_HOTKEY => {
            let state = shared.state.lock().unwrap();
            let valid = if message == WM_HOTKEY {
                state.hotkeys.accepts_native(w, l)
            } else {
                let epoch = w as u32 as u64 | ((l as u32 as u64) << 32);
                state.core.config().global_hotkey.is_some() && state.hotkeys.accepts_hook(epoch)
            };
            if !valid || state.target == Lifecycle::Quit {
                return 0;
            }
            let next = state.host.toggle_target();
            drop(state);
            shared.lifecycle(next);
            0
        }
        WM_STATUS => {
            let (mut text, quit, mut failed) =
                *unsafe { Box::from_raw(l as *mut (Message, bool, bool)) };
            ui::profile_status();
            if !quit {
                let fallback = {
                    let state = shared.state.lock().unwrap();
                    state.hook == 0
                        && (state.target != Lifecycle::Enable || state.paused || state.failed)
                };
                if let Err(error) = configure_hotkey(window, shared, fallback) {
                    logging::error("hotkey", format_args!("{error}"));
                    let mut state = shared.state.lock().unwrap();
                    state.host.close_admission();
                    state.host.failed = true;
                    drop(state);
                    text = msg!(
                        "main.detail",
                        "{text}\r\n{error}",
                        text = text,
                        error = error
                    );
                }
            }
            if quit {
                let mut state = shared.state.lock().unwrap();
                state.hotkeys.invalidate();
                if let Err(error) = state.hotkeys.cleanup(&mut NativeHotkeys(window)) {
                    logging::error("hotkey", format_args!("{error}"));
                    failed = true;
                    text = msg!(
                        "main.detail",
                        "{text}\r\n{error}",
                        text = text,
                        error = state.hotkeys.failure(error)
                    );
                }
            }
            ui::refresh();
            language::set_caption(
                window,
                &msg!("main.typing", "TypingVE - {text}", text = text),
            );
            if quit {
                if failed {
                    if distribution::installed() {
                        INSTALL_QUIT_FAILED.store(true, Ordering::SeqCst);
                    }
                    unsafe {
                        MessageBoxW(
                            window,
                            wide(&text).as_ptr(),
                            wide(&msg!(
                                "ui.typing_cleanup_warning",
                                "TypingVE cleanup warning"
                            ))
                            .as_ptr(),
                            MB_OK | MB_ICONWARNING,
                        );
                    }
                }
                unsafe {
                    DestroyWindow(window);
                }
            }
            0
        }
        WM_TRAY if l as u32 == WM_LBUTTONDBLCLK => {
            let next = shared.state.lock().unwrap().host.toggle_target();
            shared.lifecycle(next);
            0
        }
        WM_TRAY if l as u32 == WM_RBUTTONUP => {
            let next = shared.state.lock().unwrap().host.toggle_target();
            let menu = match tray_menu(next) {
                Ok(menu) => menu,
                Err(error) => {
                    logging::error("tray", format_args!("create menu: {error}"));
                    return 0;
                }
            };
            unsafe {
                let mut point: POINT = std::mem::zeroed();
                GetCursorPos(&mut point);
                SetForegroundWindow(window);
                let selected = TrackPopupMenu(
                    menu,
                    TPM_RETURNCMD | TPM_RIGHTBUTTON,
                    point.x,
                    point.y,
                    0,
                    window,
                    std::ptr::null(),
                );
                DestroyMenu(menu);
                if selected != 0 {
                    PostMessageW(window, WM_COMMAND, selected as usize, 0);
                }
            }
            0
        }
        WM_CLOSE => {
            shared.lifecycle(Lifecycle::Quit);
            0
        }
        WM_DESTROY => {
            ui::shutdown();
            unsafe {
                PostQuitMessage(0);
            }
            0
        }
        _ => unsafe { DefWindowProcW(window, message, w, l) },
    }
}

fn create_window(class: &str, title: &str, procedure: WNDPROC) -> Result<HWND, Message> {
    let name = wide(class);
    let mut class: WNDCLASSW = unsafe { std::mem::zeroed() };
    class.lpfnWndProc = procedure;
    class.hInstance = unsafe { GetModuleHandleW(std::ptr::null()) };
    class.hIcon = unsafe { LoadIconW(class.hInstance, 100 as *const u16) };
    if class.hIcon == 0 {
        return Err(Message::from(std::io::Error::last_os_error().to_string()));
    }
    class.hCursor = unsafe { LoadCursorW(0, IDC_ARROW) };
    class.hbrBackground = (windows_sys::Win32::Graphics::Gdi::COLOR_WINDOW + 1) as isize;
    class.lpszClassName = name.as_ptr();
    if unsafe { RegisterClassW(&class) } == 0 {
        return Err(Message::from(std::io::Error::last_os_error().to_string()));
    }
    let window = unsafe {
        CreateWindowExW(
            0,
            name.as_ptr(),
            wide(title).as_ptr(),
            if title.starts_with("TypingVE -") {
                WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN
            } else {
                0
            },
            0,
            0,
            0,
            0,
            0,
            0,
            class.hInstance,
            std::ptr::null(),
        )
    };
    if window == 0 {
        Err(Message::from(std::io::Error::last_os_error().to_string()))
    } else {
        Ok(window)
    }
}

fn message_loop() {
    let mut message: MSG = unsafe { std::mem::zeroed() };
    while unsafe { GetMessageW(&mut message, 0, 0, 0) } > 0 {
        if ui::translate_dialog(&message) {
            continue;
        }
        unsafe {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

fn source_tag(process: u32) -> usize {
    #[cfg(target_pointer_width = "64")]
    {
        0x5459504900000000 | process as usize
    }
    #[cfg(target_pointer_width = "32")]
    {
        process as usize
    }
}

fn load_configuration(
    path: &std::path::Path,
) -> Result<
    (
        String,
        Config,
        typing_host::Feedback,
        typing_host::profiles::Activation,
    ),
    Message,
> {
    let path = std::path::absolute(path).map_err(|error| {
        msg!(
            "main.invalid_configuration_path",
            "Invalid configuration path: {error}",
            error = error
        )
    })?;
    let help = msg!(
        "main.edit_or_restore_configuration_ini_then",
        "Edit or restore configuration.ini, then restart TypingVE. No keyboard handling was started and the file was not changed."
    );
    let text = std::fs::read_to_string(&path).map_err(|error| {
        msg!(
            "main.cannot_read_configuration",
            "Cannot read configuration:\r\n{arg0}\r\n{error}\r\n\r\n{help}",
            arg0 = path.display(),
            error = error,
            help = help
        )
    })?;
    let application = typing_host::profiles::Application::parse(path.clone(), text.clone())
        .map_err(|error| {
            msg!(
                "main.invalid_configuration",
                "Invalid configuration {arg0}:\r\n{error}\r\n{help}",
                arg0 = path.display(),
                error = error,
                help = help
            )
        })?;
    let (profiles, config) =
        typing_host::profiles::Activation::load(application).map_err(|error| {
            msg!(
                "main.invalid_configuration",
                "Invalid configuration {arg0}:\r\n{error}\r\n{help}",
                arg0 = path.display(),
                error = error,
                help = help
            )
        })?;
    let feedback = typing_host::Feedback::from_config(&config).map_err(|error| {
        msg!(
            "main.invalid_configuration_2",
            "Invalid configuration:\r\n{arg0}\r\n{error}\r\n\r\n{help}",
            arg0 = path.display(),
            error = error,
            help = help
        )
    })?;
    Ok((text, config, feedback, profiles))
}

fn run(runtime: &mut Option<store::Runtime>) -> Result<(), Message> {
    ui::prepare_process();
    let directory = std::env::current_exe()
        .map_err(|error| Message::from(error.to_string()))?
        .parent()
        .unwrap()
        .to_path_buf();
    let family = distribution::package_family()?;
    *runtime = Some(store::Runtime::initialize(family.is_some())?);
    let context = distribution::Context::resolve(directory, family)?;
    // Preserve early localized portable errors without ever reading portable
    // preferences when this process has package identity.
    language::initialize(
        context.resources.clone(),
        context.language_preference.clone(),
    );
    let context = context.arguments(std::env::args_os().skip(1).collect())?;
    distribution::initialize(context.clone())?;
    if context.maintenance {
        return store_instance::shutdown_installed();
    }
    if context.installed {
        distribution::check_maintenance()?;
    }
    let mut instance = if let Some(key) = context.instance_key() {
        let Some(instance) = store_instance::Instance::enter(key, context.show)? else {
            return Ok(());
        };
        Some(instance)
    } else {
        None
    };
    if context.installed {
        distribution::check_maintenance()?;
    }
    context.prepare_data()?;
    let config_path = context.config;
    let dll_path = context.inputsim;
    let preference_path = context.preference;
    let log_path = context.log;
    logging::start(log_path, env!("CARGO_PKG_VERSION"));
    language::log_diagnostics();
    let (text, config, feedback, profiles) = load_configuration(&config_path)?;
    let profile_recovery = !profiles.valid;
    let api = Arc::new(InputSim::load(&dll_path)?);
    let (event_sender, event_receiver) = std::sync::mpsc::sync_channel(256);
    let shared = Arc::new(Shared {
        state: Mutex::new(State {
            host: Session::new(config),
            profiles,
            hotkeys: Hotkeys::default(),
            physical: BTreeSet::new(),
            visible: BTreeSet::new(),
            effective: BTreeSet::new(),
            command_modifiers: BTreeSet::new(),
            modifier_events: BTreeMap::new(),
            physical_version: 0,
            left_shift_pending: false,
            caps_on: false,
            caps_down: false,
            caps_restore: None,
            hook: 0,
            reset_after: None,
            reset_error: None,
        }),
        ready: Condvar::new(),
        generation: AtomicU64::new(0),
        started: Instant::now(),
        tag: source_tag(unsafe { windows_sys::Win32::System::Threading::GetCurrentProcessId() }),
        main_window: AtomicU64::new(0),
        hook_window: AtomicU64::new(0),
        diagnostic_events: event_sender,
    });
    SHARED
        .set(shared.clone())
        .map_err(|_| msg!("main.initialized", "Host already initialized"))?;
    logging::info(
        "startup",
        format_args!("configuration loaded; InputSim loaded"),
    );
    let main = create_window(
        "TypingWindowsClient",
        &language::render(&msg!("main.starting", "TypingVE - Starting")),
        Some(main_window),
    )?;
    shared.main_window.store(main as u64, Ordering::SeqCst);
    language::root(main);
    language::set_caption(main, &msg!("main.starting", "TypingVE - Starting"));
    if let Err(error) = ui::initialize(main, &text, feedback, preference_path, event_receiver) {
        unsafe {
            DestroyWindow(main);
        }
        return Err(error);
    }
    if let Err(error) = configure_hotkey(main, &shared, true) {
        logging::error("hotkey", format_args!("{error}"));
        unsafe {
            DestroyWindow(main);
        }
        return Err(error);
    }
    logging::info("startup", format_args!("tray and hotkey ready"));
    if let Some(instance) = &mut instance
        && let Err(error) = instance.publish(main)
    {
        unsafe {
            DestroyWindow(main);
        }
        return Err(error);
    }
    let (sender, receiver) = std::sync::mpsc::sync_channel(1);
    let hook_thread = thread::spawn(move || {
        let result = create_window("TypingWindowsHook", "TypingVE Hook", Some(hook_window));
        let succeeded = result.is_ok();
        sender.send(result).unwrap();
        if succeeded {
            message_loop();
        }
    });
    let hook = receiver
        .recv()
        .map_err(|error| Message::from(error.to_string()))??;
    shared.hook_window.store(hook as u64, Ordering::SeqCst);
    let worker_shared = shared.clone();
    let backend = WindowsBackend {
        window: hook,
        api,
        shared: shared.clone(),
    };
    let worker = thread::spawn(move || worker(worker_shared, Output::new(backend)));
    if profile_recovery {
        ui::show_profile_recovery();
    } else {
        shared.lifecycle(Lifecycle::Enable);
    }
    if context.show {
        unsafe {
            PostMessageW(main, WM_STORE_SHOW, 0, 0);
        }
    }
    message_loop();
    logging::info("lifecycle", format_args!("joining worker"));
    let _ = worker.join();
    logging::info("lifecycle", format_args!("worker stopped"));
    on_window_thread(hook, move || {
        let shared = SHARED.get().unwrap();
        let mut state = shared.state.lock().unwrap();
        desktop::replace_hook(&mut state.hook, false)?;
        unsafe {
            PostQuitMessage(0);
        }
        Ok(())
    })?;
    let _ = hook_thread.join();
    logging::info("session", format_args!("shutdown complete"));
    Ok(())
}

fn main() {
    let default_panic = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let Some(location) = info.location() {
            logging::error(
                "panic",
                format_args!("at {}:{}", location.file(), location.line()),
            );
        }
        default_panic(info);
    }));
    // Keep package COM services alive through fatal-error presentation too.
    let mut runtime = None;
    if let Err(error) = run(&mut runtime) {
        logging::error("startup", format_args!("{error}"));
        if !std::env::args_os().skip(1).eq(["--prepare-install"]) {
            unsafe {
                MessageBoxW(
                    0,
                    wide(&error).as_ptr(),
                    wide(&msg!("ui.typing_startup_error", "TypingVE startup error")).as_ptr(),
                    MB_OK | MB_ICONERROR,
                );
            }
        }
        logging::shutdown();
        std::process::exit(1);
    }
    logging::shutdown();
    if INSTALL_QUIT_FAILED.load(Ordering::SeqCst) {
        std::process::exit(2);
    }
}

#[cfg(test)]
mod host_tests {
    use super::*;

    #[derive(Default)]
    struct FakeHotkeys {
        registrations: BTreeMap<i32, Chord>,
        registers: usize,
        removes: usize,
        fail_register: BTreeSet<usize>,
        reject_chord: Option<Chord>,
        fail_remove: BTreeSet<usize>,
    }
    impl HotkeyApi for FakeHotkeys {
        fn register(&mut self, id: i32, chord: Chord) -> Result<(), Message> {
            self.registers += 1;
            if self.fail_register.contains(&self.registers) || self.reject_chord == Some(chord) {
                return Err(Message::from("register rejected"));
            }
            assert!(self.registrations.insert(id, chord).is_none());
            Ok(())
        }
        fn unregister(&mut self, id: i32) -> Result<(), Message> {
            self.removes += 1;
            if self.fail_remove.contains(&self.removes) {
                return Err(Message::from("remove rejected"));
            }
            assert!(self.registrations.remove(&id).is_some());
            Ok(())
        }
    }
    fn chord(key: &str) -> Chord {
        key.parse().unwrap()
    }
    fn packed(chord: Chord) -> isize {
        (hotkey_modifiers(chord) | ((chord.key.code() as u32) << 16)) as isize
    }
    #[test]
    fn shortcut_replace_clear_and_failed_save_restore_confirmed_ownership() {
        for native in [false, true] {
            for clear in [false, true] {
                for save_ok in [false, true] {
                    let mut keys = Hotkeys::default();
                    let mut api = FakeHotkeys::default();
                    let old = Some(chord("Control+J"));
                    let new = if clear {
                        None
                    } else {
                        Some(chord("Control+K"))
                    };
                    keys.configure(&mut api, old, native).unwrap();
                    let old_id = keys.active;
                    let epoch = keys.epoch;
                    let result = keys.replace(&mut api, old, new, || {
                        if save_ok {
                            Ok(())
                        } else {
                            Err(Message::from("save rejected"))
                        }
                    });
                    assert_eq!(result.is_ok(), save_ok);
                    assert!(!keys.accepts_hook(epoch));
                    assert_eq!(keys.owned, api.registrations);
                    assert!(!keys.blocked);
                    let expected = if save_ok { new } else { old };
                    assert_eq!(
                        keys.active.and_then(|id| keys.owned.get(&id).copied()),
                        expected.filter(|_| native)
                    );
                    assert_eq!(keys.owned.len(), usize::from(native && expected.is_some()));
                    if let Some(id) = old_id {
                        assert!(!keys.accepts_native(id as usize, packed(chord("Control+J"))));
                    }
                }
            }
        }
    }
    #[test]
    fn shortcut_failed_retirement_never_saves_and_retains_failed_ownership() {
        for clear in [false, true] {
            let mut keys = Hotkeys::default();
            let mut api = FakeHotkeys::default();
            let old = Some(chord("Control+J"));
            keys.configure(&mut api, old, true).unwrap();
            let old_id = keys.active.unwrap();
            api.fail_remove.insert(1);
            assert!(
                keys.replace(
                    &mut api,
                    old,
                    if clear {
                        None
                    } else {
                        Some(chord("Control+K"))
                    },
                    || panic!("must not save")
                )
                .is_err()
            );
            assert!(keys.blocked);
            assert!(keys.owned.contains_key(&old_id));
            assert_eq!(keys.owned, api.registrations);
            assert!(!keys.accepts_native(old_id as usize, packed(chord("Control+J"))));
            assert!(!keys.accepts_hook(keys.epoch));
            api.fail_remove.clear();
            keys.configure(&mut api, old, true).unwrap();
            assert!(!keys.blocked);
            assert_ne!(keys.active, Some(old_id));
        }
    }
    #[test]
    fn shortcut_failed_temporary_cleanup_prevents_hook_mode_save() {
        let mut keys = Hotkeys::default();
        let mut api = FakeHotkeys::default();
        api.fail_remove.insert(1);
        assert!(
            keys.replace(
                &mut api,
                Some(chord("Control+J")),
                Some(chord("Control+K")),
                || panic!("must not save")
            )
            .is_err()
        );
        assert!(keys.blocked);
        assert_eq!(keys.owned, api.registrations);
        assert_eq!(keys.owned.len(), 1);
        assert!(!keys.accepts_hook(keys.epoch));
        api.fail_remove.clear();
        keys.configure(&mut api, Some(chord("Control+J")), false)
            .unwrap();
        assert!(keys.accepts_hook(keys.epoch));
        assert!(keys.owned.is_empty());
    }
    #[test]
    fn shortcut_save_and_cleanup_errors_are_both_retained() {
        let mut keys = Hotkeys::default();
        let mut api = FakeHotkeys::default();
        let old = Some(chord("Control+J"));
        keys.configure(&mut api, old, true).unwrap();
        api.fail_remove.insert(2);
        let error = keys
            .replace(&mut api, old, Some(chord("Control+K")), || {
                Err(Message::from("save rejected"))
            })
            .unwrap_err()
            .to_string();
        assert!(error.contains("save rejected") && error.contains("remove rejected"));
        assert!(keys.blocked);
        assert_eq!(keys.owned, api.registrations);
        api.fail_remove.clear();
        keys.configure(&mut api, old, true).unwrap();
        assert_eq!(keys.owned.len(), 1);
        assert!(!keys.blocked);
    }
    #[test]
    fn shortcut_failed_restore_is_reported_and_explicit_reconciliation_recovers() {
        let mut keys = Hotkeys::default();
        let mut api = FakeHotkeys::default();
        let old = Some(chord("Control+J"));
        keys.configure(&mut api, old, true).unwrap();
        api.fail_register.insert(3);
        let error = keys
            .replace(&mut api, old, Some(chord("Control+K")), || {
                Err(Message::from("save rejected"))
            })
            .unwrap_err()
            .to_string();
        assert!(error.contains("save rejected") && error.contains("register rejected"));
        assert!(keys.blocked);
        assert!(keys.owned.is_empty());
        assert!(!keys.accepts_hook(keys.epoch));
        keys.configure(&mut api, old, true).unwrap();
        assert!(!keys.blocked);
    }
    #[test]
    fn shortcut_conflict_preserves_old_registration_without_saving() {
        let mut keys = Hotkeys::default();
        let mut api = FakeHotkeys::default();
        let old = Some(chord("Control+J"));
        keys.configure(&mut api, old, true).unwrap();
        let id = keys.active;
        api.fail_register.insert(2);
        assert!(
            keys.replace(&mut api, old, Some(chord("Control+K")), || panic!(
                "must not save"
            ))
            .is_err()
        );
        assert_eq!(keys.active, id);
        assert_eq!(keys.owned, api.registrations);
        assert!(!keys.blocked);
    }
    #[test]
    fn shortcut_native_ids_and_hook_epochs_reject_stale_notifications() {
        let mut keys = Hotkeys::default();
        let mut api = FakeHotkeys::default();
        let old = Some(chord("Control+J"));
        keys.configure(&mut api, old, true).unwrap();
        let id = keys.active.unwrap();
        assert!(keys.accepts_native(id as usize, packed(chord("Control+J"))));
        assert!(!keys.accepts_native(id as usize, packed(chord("Control+K"))));
        assert!(!keys.accepts_native((id + 1) as usize, packed(chord("Control+J"))));
        assert!(!keys.accepts_hook(keys.epoch));
        keys.configure(&mut api, old, false).unwrap();
        let epoch = keys.epoch;
        assert!(keys.accepts_hook(epoch));
        assert!(!keys.accepts_native(id as usize, packed(chord("Control+J"))));
        keys.invalidate();
        assert!(!keys.accepts_hook(epoch));
        keys.configure(&mut api, old, true).unwrap();
        assert_ne!(keys.active, Some(id));
        keys.next_id = 0xc000;
        let active = keys.active;
        assert!(
            keys.replace(&mut api, old, Some(chord("Control+K")), || panic!(
                "must not save"
            ))
            .is_err()
        );
        assert_eq!(keys.active, active);
    }

    #[test]
    fn shortcut_failed_route_change_and_shutdown_keep_all_unremoved_ids() {
        let mut keys = Hotkeys::default();
        let mut api = FakeHotkeys::default();
        let old = Some(chord("Control+J"));
        keys.configure(&mut api, old, true).unwrap();
        api.fail_remove.extend([1, 2]);
        assert!(
            keys.replace(&mut api, old, Some(chord("Control+K")), || panic!(
                "must not save"
            ))
            .is_err()
        );
        assert_eq!(keys.owned.len(), 2);
        assert_eq!(keys.owned, api.registrations);
        api.fail_remove.insert(3);
        assert!(keys.cleanup(&mut api).is_err());
        assert_eq!(keys.owned.len(), 1);
        assert_eq!(keys.owned, api.registrations);
        assert!(keys.blocked);
        api.fail_remove.clear();
        keys.configure(&mut api, old, true).unwrap();
        api.fail_remove.insert(api.removes + 1);
        assert!(keys.configure(&mut api, old, false).is_err());
        assert!(!keys.native_required);
        assert!(keys.blocked);
        assert_eq!(keys.owned, api.registrations);
        api.fail_remove.clear();
        keys.configure(&mut api, old, false).unwrap();
        assert!(!keys.native_required);
        assert!(keys.owned.is_empty());
    }

    #[test]
    fn shortcut_empty_and_clear_to_set_preserve_native_route() {
        for native in [false, true] {
            for clear_first in [false, true] {
                for save_ok in [false, true] {
                    let mut keys = Hotkeys::default();
                    let mut api = FakeHotkeys::default();
                    let initial = clear_first.then(|| chord("Control+J"));
                    keys.configure(&mut api, initial, native).unwrap();
                    if clear_first {
                        keys.replace(&mut api, initial, None, || Ok(())).unwrap();
                    }
                    let new = chord("Control+K");
                    let result = keys.replace(&mut api, None, Some(new), || {
                        if save_ok {
                            Ok(())
                        } else {
                            Err(Message::from("save rejected"))
                        }
                    });
                    assert_eq!(result.is_ok(), save_ok);
                    assert_eq!(keys.native_required, native);
                    assert_eq!(
                        keys.active.and_then(|id| keys.owned.get(&id).copied()),
                        (native && save_ok).then_some(new)
                    );
                    assert_eq!(keys.owned, api.registrations);
                    assert_eq!(api.registrations.len(), usize::from(native && save_ok));
                }
            }
        }
    }

    #[test]
    fn shortcut_failed_native_calls_preserve_requested_route_for_recovery() {
        let mut keys = Hotkeys::default();
        let mut api = FakeHotkeys::default();
        let old = Some(chord("Control+J"));
        api.fail_register.insert(1);
        assert!(keys.configure(&mut api, old, true).is_err());
        assert!(keys.native_required);
        assert!(keys.blocked);
        keys.configure(&mut api, old, keys.native_required).unwrap();
        assert!(keys.active.is_some());
        api.fail_remove.insert(api.removes + 1);
        assert!(keys.configure(&mut api, old, false).is_err());
        assert!(!keys.native_required);
        assert!(keys.blocked);
        keys.configure(&mut api, old, keys.native_required).unwrap();
        assert!(keys.owned.is_empty());
        assert!(keys.accepts_hook(keys.epoch));
    }
    #[test]
    fn shortcut_empty_route_recovers_failed_save_cleanup_before_next_set() {
        let mut keys = Hotkeys::default();
        let mut api = FakeHotkeys::default();
        keys.configure(&mut api, None, true).unwrap();
        api.fail_remove.insert(1);
        let new = chord("Control+J");
        assert!(
            keys.replace(&mut api, None, Some(new), || Err(Message::from(
                "save rejected"
            )))
            .is_err()
        );
        assert!(keys.native_required);
        assert!(keys.blocked);
        assert_eq!(keys.owned.len(), 1);
        keys.configure(&mut api, None, true).unwrap();
        assert!(keys.native_required);
        assert!(!keys.blocked);
        assert!(keys.owned.is_empty());
        keys.replace(&mut api, None, Some(new), || Ok(())).unwrap();
        assert!(keys.active.is_some());
        assert_eq!(keys.owned, api.registrations);
    }
    #[test]
    fn shortcut_explicit_change_can_resolve_an_unavailable_saved_chord() {
        for clear in [false, true] {
            let mut keys = Hotkeys::default();
            let mut api = FakeHotkeys::default();
            let old = chord("Control+J");
            keys.configure(&mut api, Some(old), true).unwrap();
            api.reject_chord = Some(old);
            assert!(
                keys.replace(&mut api, Some(old), Some(chord("Control+K")), || Err(
                    Message::from("save rejected")
                ))
                .is_err()
            );
            assert!(keys.blocked);
            assert!(keys.owned.is_empty());
            let new = (!clear).then(|| chord("Control+L"));
            keys.replace(&mut api, Some(old), new, || Ok(())).unwrap();
            assert!(!keys.blocked);
            assert!(keys.native_required);
            assert_eq!(keys.active.and_then(|id| keys.owned.get(&id).copied()), new);
            assert_eq!(keys.owned, api.registrations);
        }
    }
    #[test]
    fn tray_menu_orders_show_toggle_exit_and_labels_the_next_action() {
        for (next, label) in [
            (Lifecycle::Enable, msg!("ui.enable", "Enable")),
            (Lifecycle::Disable, msg!("ui.disable", "Disable")),
        ] {
            let menu = tray_menu(next).unwrap();
            unsafe {
                assert_eq!(GetMenuItemCount(menu), 3);
                for (index, (id, title)) in [
                    (SHOW, msg!("ui.show_window", "Show Window")),
                    (TOGGLE, label),
                    (QUIT, msg!("ui.exit", "Exit")),
                ]
                .into_iter()
                .enumerate()
                {
                    let mut buffer = [0u16; 64];
                    assert_eq!(GetMenuItemID(menu, index as i32), id as u32);
                    let count = GetMenuStringW(
                        menu,
                        index as u32,
                        buffer.as_mut_ptr(),
                        buffer.len() as i32,
                        MF_BYPOSITION,
                    );
                    assert_eq!(
                        String::from_utf16_lossy(&buffer[..count as usize]),
                        language::render(&title)
                    );
                }
                DestroyMenu(menu);
            }
        }
    }
    #[test]
    fn invalid_native_codes_cannot_become_held_keys_or_block_mode_taps() {
        for observing_editor in [false, true] {
            let mut core = typing_core::Core::new(
                Config::parse("[modekeys]\nCapsLock=mode\nLMenu=mode\n").unwrap(),
            );
            for code in [0, 255, 256, 257, 0x10000, 0x10041, u32::MAX] {
                for flags in [0, LLKHF_UP, LLKHF_INJECTED, LLKHF_INJECTED | LLKHF_UP] {
                    let event = KBDLLHOOKSTRUCT {
                        vkCode: code,
                        scanCode: 0x1e,
                        flags,
                        time: 0,
                        dwExtraInfo: 0,
                    };
                    let key = normalize_native(&event);
                    if let Some(key) = key {
                        let input = KeyEvent {
                            key,
                            direction: if flags & LLKHF_UP == 0 {
                                Direction::Down
                            } else {
                                Direction::Up
                            },
                        };
                        if observing_editor {
                            core.observe_unbound(input);
                        } else {
                            core.input(input, Duration::ZERO);
                        }
                    }
                    assert!(
                        core.keyboard_state().held.is_empty(),
                        "code={code}, flags={flags}"
                    );
                    assert_eq!(key, None, "code={code}, flags={flags}");
                }
            }
            let input = |core: &mut typing_core::Core, key: Key, direction| {
                let event = KBDLLHOOKSTRUCT {
                    vkCode: u32::from(key.code()),
                    scanCode: 0,
                    flags: if direction == Direction::Up {
                        LLKHF_UP
                    } else {
                        0
                    },
                    time: 0,
                    dwExtraInfo: 0,
                };
                assert_eq!(normalize_native(&event), Some(key));
                core.input(KeyEvent { key, direction }, Duration::ZERO)
            };
            for key in [Key::CAPS_LOCK, Key::LEFT_ALT] {
                assert!(input(&mut core, key, Direction::Down).consume);
                input(&mut core, key, Direction::Up);
                assert!(core.command_mode());
                assert!(core.keyboard_state().held.is_empty());
                input(&mut core, key, Direction::Down);
                input(&mut core, key, Direction::Up);
                assert!(!core.command_mode());
            }
        }
    }

    #[test]
    fn valid_native_codes_still_normalize() {
        for code in 1..=254 {
            for flags in [0, LLKHF_UP, LLKHF_INJECTED, LLKHF_INJECTED | LLKHF_UP] {
                let event = KBDLLHOOKSTRUCT {
                    vkCode: code,
                    scanCode: 0,
                    flags,
                    time: 0,
                    dwExtraInfo: 0,
                };
                let expected = match code as u16 {
                    VK_SHIFT => VK_LSHIFT,
                    VK_CONTROL => VK_LCONTROL,
                    VK_MENU => VK_LMENU,
                    code => code,
                };
                assert_eq!(normalize_native(&event).unwrap().code(), expected);
            }
        }
    }

    #[test]
    fn mouse_buttons_never_enter_the_keyboard_restart_baseline() {
        let baseline = sample_baseline(|code| [0, 1, 2, 4, 5, 6, 65, 162, 255].contains(&code));
        assert_eq!(
            baseline,
            [Key::from_code(65).unwrap(), Key::LEFT_CONTROL].into()
        );
    }

    #[test]
    fn sampled_modifiers_clear_on_normalized_release_and_restore_mode_taps() {
        // Include individual sides and combinations, including both sides of
        // each modifier. Windows reports aggregate and side-specific states.
        for held_mask in 0u8..64 {
            let sides = [
                (VK_SHIFT, VK_LSHIFT),
                (VK_SHIFT, VK_RSHIFT),
                (VK_CONTROL, VK_LCONTROL),
                (VK_CONTROL, VK_RCONTROL),
                (VK_MENU, VK_LMENU),
                (VK_MENU, VK_RMENU),
            ];
            let held: Vec<_> = sides
                .into_iter()
                .enumerate()
                .filter_map(|(index, pair)| (held_mask & (1 << index) != 0).then_some(pair))
                .collect();
            let baseline = sample_baseline(|code| {
                held.iter()
                    .any(|(aggregate, side)| code == *aggregate || code == *side)
            });
            let mut core = typing_core::Core::new(
                Config::parse("[modekeys]\nCapsLock=mode\nLMenu=mode\n").unwrap(),
            );
            core.restart(baseline).unwrap();
            assert!(!core.command_mode());
            let input = |core: &mut typing_core::Core, key, direction| {
                core.input(KeyEvent { key, direction }, Duration::ZERO)
                    .consume
            };
            for (aggregate, side) in &held {
                // A genuinely held baseline key must still prevent isolation.
                assert!(input(&mut core, Key::CAPS_LOCK, Direction::Down));
                input(&mut core, Key::CAPS_LOCK, Direction::Up);
                assert!(!core.command_mode());
                let release = KBDLLHOOKSTRUCT {
                    vkCode: u32::from(*aggregate),
                    scanCode: if *side == VK_RSHIFT { 0x36 } else { 0 },
                    flags: LLKHF_UP
                        | if matches!(*side, VK_RCONTROL | VK_RMENU) {
                            LLKHF_EXTENDED
                        } else {
                            0
                        },
                    time: 0,
                    dwExtraInfo: 0,
                };
                let key = normalize_native(&release).unwrap();
                assert_eq!(key.code(), *side);
                input(&mut core, key, Direction::Up);
            }
            for mode in [Key::CAPS_LOCK, Key::LEFT_ALT] {
                for enabled in [true, false] {
                    assert!(
                        input(&mut core, mode, Direction::Down),
                        "mode down must be consumed after baseline releases: mask={held_mask}"
                    );
                    input(&mut core, mode, Direction::Up);
                    assert_eq!(core.command_mode(), enabled, "mask={held_mask}");
                }
            }
        }
    }
}

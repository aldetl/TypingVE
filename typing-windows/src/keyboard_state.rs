//! Native keyboard observations and the read-only state page. Input and reset
//! authority remain with Core and Session; these samples are disposable evidence.
use super::*;
use typing_core::KeyboardState;
use typing_host::ResetOutcome;
use windows_sys::Win32::System::{DataExchange::*, Memory::*};

pub const FREEZE: usize = 2200;
pub const COPY: usize = 2201;
pub const RESET: usize = 2202;
pub const VIEW: usize = 2203;
type Placement = (HWND, i32, i32, i32, i32);
type PageLayout = (Vec<Placement>, i32);

#[derive(Clone)]
pub(crate) struct Snapshot {
    time: String,
    interval: Duration,
    system: Option<BTreeSet<Key>>,
    core: Option<KeyboardState>,
    tracking: Option<BTreeSet<Key>>,
    target: Option<Lifecycle>,
    status: Message,
    processing: bool,
    failed: bool,
    hook: bool,
    changing: bool,
    caps: Option<bool>,
    app_active: bool,
    reset_ready: bool,
}

pub(crate) fn capture(shared: &Shared) -> Snapshot {
    let start = Instant::now();
    let generation = shared.generation.load(Ordering::SeqCst);
    let version = shared
        .state
        .try_lock()
        .ok()
        .map(|state| state.physical_version);
    let system = desktop_ready()
        .then(|| {
            sample_baseline(|code| (unsafe { GetAsyncKeyState(code as i32) }) as u16 & 0x8000 != 0)
        })
        .filter(|_| desktop_ready());
    let mut clock: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe {
        GetLocalTime(&mut clock);
    }
    let mut sample = Snapshot {
        time: format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}",
            clock.wYear,
            clock.wMonth,
            clock.wDay,
            clock.wHour,
            clock.wMinute,
            clock.wSecond,
            clock.wMilliseconds
        ),
        interval: Duration::ZERO,
        system,
        core: None,
        tracking: None,
        target: None,
        status: msg!(
            "keyboard.busy",
            "App observation unavailable: state is busy."
        ),
        processing: false,
        failed: false,
        hook: false,
        changing: true,
        caps: None,
        app_active: false,
        reset_ready: false,
    };
    if let Ok(state) = shared.state.try_lock() {
        sample.core = Some(state.core.keyboard_state());
        sample.tracking = Some(state.physical.clone());
        sample.target = Some(state.target);
        sample.status = state.host.status();
        sample.processing = state.processing;
        sample.failed = state.failed;
        sample.hook = state.hook != 0;
        sample.app_active = state.admission && state.core.is_enabled();
        sample.reset_ready = sample.system.is_some()
            && !state.paused
            && !state.transitioning
            && state.desired.is_none()
            && state.target != Lifecycle::Quit
            && state.profiles.pending.is_none()
            && (state.target != Lifecycle::Enable || state.profiles.valid);
        sample.changing = version != Some(state.physical_version)
            || generation != shared.generation.load(Ordering::SeqCst)
            || state.transitioning
            || state.desired.is_some();
    }
    if sample.system.is_some() {
        sample.caps = Some(unsafe { GetKeyState(VK_CAPITAL as i32) } & 1 != 0);
    }
    sample.interval = start.elapsed();
    sample
}

fn text(message: Message) -> String {
    language::render(&message)
}
// Keep translation metadata without resetting unchanged native text/selection.
fn set_caption(window: HWND, message: &Message, captions: &mut BTreeMap<HWND, String>) -> bool {
    let value = language::render(message);
    if captions.get(&window) == Some(&value) {
        return false;
    }
    language::set_caption(window, message);
    captions.insert(window, value);
    true
}
fn key_name(key: Key) -> String {
    match key.code() {
        20 => text(msg!("keyboard.caps_lock", "Caps Lock")),
        160 => text(msg!("keyboard.left_shift", "Left Shift")),
        161 => text(msg!("keyboard.right_shift", "Right Shift")),
        162 => text(msg!("keyboard.left_ctrl", "Left Ctrl")),
        163 => text(msg!("keyboard.right_ctrl", "Right Ctrl")),
        164 => text(msg!("keyboard.left_alt", "Left Alt")),
        165 => text(msg!("keyboard.right_alt", "Right Alt")),
        _ => key.to_string(),
    }
}
fn down(value: bool) -> String {
    text(if value {
        msg!("ui.down", "Down")
    } else {
        msg!("ui.up", "Up")
    })
}
fn unavailable() -> String {
    text(msg!("keyboard.unavailable", "Unavailable"))
}
fn mode_label(core: &KeyboardState, active: bool) -> String {
    let mode = text(if core.command_mode {
        msg!("keyboard.command", "Command")
    } else {
        msg!("keyboard.typing", "Typing")
    });
    if active {
        mode
    } else {
        text(msg!(
            "keyboard.last_observed",
            "Last observed: {value}",
            value = mode
        ))
    }
}
fn gesture(core: &KeyboardState, key: Key, active: bool) -> String {
    text(if !active {
        msg!("keyboard.inactive", "Inactive")
    } else if !core.held.contains(&key) {
        msg!("keyboard.no_tap", "No tap pending")
    } else if core.isolated_mode_key && core.held.len() == 1 {
        msg!("keyboard.pending_tap", "Isolated tap pending")
    } else {
        msg!("keyboard.held_no_tap", "Held; no isolated tap pending")
    })
}
impl Snapshot {
    fn rows(&self) -> Vec<Vec<String>> {
        let mut keys = self.system.clone().unwrap_or_default();
        let assessed = !self.changing && self.system.is_some() && self.app_active;
        if assessed && let Some(core) = &self.core {
            keys.extend(&core.held);
        }
        keys.into_iter()
            .map(|key| {
                let native = self.system.as_ref().is_some_and(|keys| keys.contains(&key));
                let app = self
                    .core
                    .as_ref()
                    .is_some_and(|core| core.held.contains(&key));
                let app_text = match &self.core {
                    None => unavailable(),
                    Some(_) if !self.app_active && app => text(msg!(
                        "keyboard.last_observed",
                        "Last observed: {value}",
                        value = down(true)
                    )),
                    Some(_) if !self.app_active => text(msg!("keyboard.inactive", "Inactive")),
                    Some(_) => down(app),
                };
                vec![
                    key_name(key),
                    down(native),
                    app_text,
                    text(if !assessed {
                        msg!("keyboard.unknown", "Unknown")
                    } else if native == app {
                        msg!("keyboard.match", "Match")
                    } else {
                        msg!("keyboard.mismatch", "Mismatch")
                    }),
                ]
            })
            .collect()
    }
    fn mode_text(&self) -> String {
        let Some(core) = &self.core else {
            return unavailable();
        };
        let mut lines = vec![text(msg!(
            "keyboard.current_mode",
            "Current mode: {value}",
            value = mode_label(core, self.app_active)
        ))];
        if core.mode_keys.is_empty() {
            lines.push(text(msg!(
                "keyboard.no_mode_keys",
                "No mode keys configured."
            )));
        }
        for &key in &core.mode_keys {
            lines.push(format!(
                "{}: {}",
                key_name(key),
                gesture(core, key, self.app_active)
            ));
        }
        lines.join("\r\n")
    }
    fn export(&self) -> String {
        let keys = |keys: &BTreeSet<Key>| {
            keys.iter()
                .map(|&key| key_name(key))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let mut lines = vec![
            format!(
                "TypingVE {} ({})",
                env!("CARGO_PKG_VERSION"),
                std::env::consts::ARCH
            ),
            self.time.clone(),
            format!(
                "Capture interval: {:?}; changing: {}",
                self.interval, self.changing
            ),
            format!(
                "System sampling: {}",
                if self.system.is_some() {
                    "Available"
                } else {
                    "Unavailable"
                }
            ),
            if self.core.is_some() {
                format!(
                    "Target: {:?}; actual: {}; output processing: {}; cleanup failed: {}; hook present (not health proof): {}",
                    self.target, self.status, self.processing, self.failed, self.hook
                )
            } else {
                "App lifecycle/output context unavailable".into()
            },
            text(msg!("keyboard.held_keys", "Held keys")),
            [
                text(msg!("keyboard.key", "Key")),
                text(msg!("keyboard.system_held", "System held")),
                text(msg!("keyboard.app_held", "App held")),
                text(msg!("keyboard.match", "Match")),
            ]
            .join(" | "),
        ];
        lines.extend(self.rows().into_iter().map(|row| row.join(" | ")));
        lines.push(text(msg!("keyboard.mode_keys", "Mode key state")));
        lines.push(self.mode_text());
        lines.push("Technical diagnostic details (separate observations)".into());
        lines.push(format!(
            "System Down: {}",
            self.system.as_ref().map(&keys).unwrap_or_else(unavailable)
        ));
        lines.push(format!(
            "App held source: Core.held; remembered: {}",
            self.core
                .as_ref()
                .map(|core| keys(&core.held))
                .unwrap_or_else(unavailable)
        ));
        lines.push(format!(
            "Windows input tracking: {}",
            self.tracking.as_ref().map(keys).unwrap_or_else(unavailable)
        ));
        lines.push(format!(
            "Isolated-tap observation: {:?}; Caps Lock capitalization: {:?}",
            self.core.as_ref().map(|core| core.isolated_mode_key),
            self.caps
        ));
        lines.join("\r\n")
    }
}

pub struct KeyboardPage {
    pub controls: Vec<HWND>,
    summary: HWND,
    paused: HWND,
    result: HWND,
    table: HWND,
    empty: HWND,
    mode: HWND,
    view_label: HWND,
    view: HWND,
    freeze: HWND,
    reset: HWND,
    current: Option<Snapshot>,
    frozen: Option<Snapshot>,
    before: Option<Snapshot>,
    after: Option<Snapshot>,
    selected: usize,
    last_sample: Option<Instant>,
    reset_id: Option<u64>,
    completed: Option<u64>,
    result_text: Message,
    last_reset: Option<(u64, Message)>,
    displayed_rows: Vec<Vec<String>>,
    // Geometry only: retain configured identities through a busy observation.
    mode_keys: Vec<Key>,
    view_choices: Vec<usize>,
    active: bool,
    captions: BTreeMap<HWND, String>,
}

impl KeyboardPage {
    pub fn new(parent: HWND) -> Result<Self, Message> {
        let mode = text_block(parent, "", 2208)?;
        let summary = text_block(parent, "", 2204)?;
        let paused = child(parent, "STATIC", "", 0, 2214)?;
        let freeze = child(
            parent,
            "BUTTON",
            msg!("keyboard.freeze", "Freeze"),
            WS_TABSTOP | BS_MULTILINE as u32,
            FREEZE,
        )?;
        let reset = child(
            parent,
            "BUTTON",
            msg!("keyboard.reset", "Reset state"),
            WS_TABSTOP | BS_MULTILINE as u32,
            RESET,
        )?;
        let view_label = child(parent, "STATIC", msg!("keyboard.view", "View"), 0, 2212)?;
        let view = child(
            parent,
            "COMBOBOX",
            "",
            WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
            VIEW,
        )?;
        let result = text_block(parent, "", 2206)?;
        let empty = text_block(parent, "", 2210)?;
        let table = list(
            parent,
            &[
                msg!("keyboard.key", "Key"),
                msg!("keyboard.system_held", "System held"),
                msg!("keyboard.app_held", "App held"),
                msg!("keyboard.match", "Match"),
            ],
        )?;
        unsafe {
            SetWindowLongPtrW(table, GWLP_ID, 2211);
        }
        let controls = vec![
            mode, summary, paused, freeze, reset, view_label, view, result, empty, table,
        ];
        Ok(Self {
            controls,
            summary,
            paused,
            result,
            table,
            empty,
            mode,
            view_label,
            view,
            freeze,
            reset,
            current: None,
            frozen: None,
            before: None,
            after: None,
            selected: 0,
            last_sample: None,
            reset_id: None,
            completed: None,
            result_text: Message::default(),
            last_reset: None,
            displayed_rows: Vec::new(),
            mode_keys: Vec::new(),
            view_choices: Vec::new(),
            active: false,
            captions: BTreeMap::new(),
        })
    }
    fn sample(&self) -> Option<&Snapshot> {
        match self.selected {
            1 => self.frozen.as_ref(),
            2 => self.before.as_ref(),
            3 => self.after.as_ref(),
            _ => self.current.as_ref(),
        }
    }
    pub fn language_changed(&mut self) {
        self.captions.clear();
        self.view_choices.clear();
        self.displayed_rows.clear();
        self.render(self.active);
    }
    pub fn tick(&mut self, active: bool) -> bool {
        let shared = SHARED.get().unwrap();
        let mut changed = active != self.active;
        self.active = active;
        if let Some(id) = self.reset_id.filter(|id| self.completed != Some(*id))
            && let Ok(mut state) = shared.state.try_lock()
            && let Some(reset) = state
                .host
                .keyboard_reset
                .filter(|r| r.id == id && r.outcome != ResetOutcome::Pending)
        {
            if state
                .reset_after
                .as_ref()
                .is_some_and(|(after_id, _)| *after_id == id)
            {
                self.after = state.reset_after.take().map(|(_, sample)| sample);
                self.completed = Some(id);
                self.result_text = match reset.outcome {
                    ResetOutcome::Succeeded => msg!(
                        "keyboard.reset_done",
                        "Reset completed. System-held keys are preserved."
                    ),
                    ResetOutcome::Failed => msg!(
                        "keyboard.reset_failed",
                        "Reset failed: {error}",
                        error = state.reset_error.clone().unwrap_or_default()
                    ),
                    _ => msg!(
                        "keyboard.reset_superseded",
                        "Reset superseded by a later lifecycle request."
                    ),
                };
                self.last_reset = Some((id, self.result_text.clone()));
                changed = true;
            } else if reset.outcome == ResetOutcome::Superseded {
                // A request superseded before its worker transition has no reset
                // completion callback. Capture the observed superseding state.
                drop(state);
                self.after = Some(capture(shared));
                self.completed = Some(id);
                self.result_text = msg!(
                    "keyboard.reset_superseded",
                    "Reset superseded by a later lifecycle request."
                );
                self.last_reset = Some((id, self.result_text.clone()));
                changed = true;
            }
        }
        if active
            && self.selected == 0
            && self
                .last_sample
                .is_none_or(|at| at.elapsed() >= Duration::from_millis(200))
        {
            self.current = Some(capture(shared));
            self.last_sample = Some(Instant::now());
            changed = true;
        }
        changed && self.render(active)
    }
    pub fn render(&mut self, active: bool) -> bool {
        let mut layout_changed = false;
        let labels = [
            msg!("keyboard.current", "Current sample"),
            msg!("keyboard.frozen", "Frozen sample"),
            msg!("keyboard.before", "Before last reset"),
            msg!("keyboard.after", "After last reset"),
        ];
        let choices: Vec<_> = [
            true,
            self.frozen.is_some(),
            self.before.is_some(),
            self.after.is_some(),
        ]
        .into_iter()
        .enumerate()
        .filter_map(|(i, present)| present.then_some(i))
        .collect();
        if choices != self.view_choices {
            layout_changed = true;
            unsafe {
                SendMessageW(self.view, CB_RESETCONTENT, 0, 0);
            }
            for &index in &choices {
                unsafe {
                    SendMessageW(
                        self.view,
                        CB_ADDSTRING,
                        0,
                        wide(&labels[index]).as_ptr() as isize,
                    );
                }
            }
            self.view_choices = choices;
        }
        let selected = self
            .view_choices
            .iter()
            .position(|&i| i == self.selected)
            .unwrap_or(0);
        unsafe {
            if SendMessageW(self.view, CB_GETCURSEL, 0, 0) != selected as isize {
                SendMessageW(self.view, CB_SETCURSEL, selected, 0);
            }
        }
        layout_changed |= set_caption(
            self.freeze,
            &if self.selected == 0 {
                msg!("keyboard.freeze", "Freeze")
            } else {
                msg!("keyboard.resume", "Resume")
            },
            &mut self.captions,
        );
        let pending = self.reset_id.is_some() && self.completed != self.reset_id;
        let ready = self
            .current
            .as_ref()
            .is_some_and(|sample| sample.reset_ready);
        unsafe {
            let can_reset = !pending && ready;
            if (IsWindowEnabled(self.reset) != 0) != can_reset {
                EnableWindow(self.reset, can_reset as i32);
            }
        }
        let reset_notice = if !ready && !pending {
            let reason = msg!(
                "keyboard.reset_unavailable",
                "Reset unavailable: input desktop or app state is not ready; finish recording or profile activation first."
            );
            if text(self.result_text.clone()).is_empty() {
                reason
            } else {
                Message::join([self.result_text.clone(), reason], "\r\n")
            }
        } else {
            self.result_text.clone()
        };
        layout_changed |= set_caption(self.result, &reset_notice, &mut self.captions);
        let Some(sample) = self.sample() else {
            return layout_changed;
        };
        let paused = self.selected == 0 && !active;
        let summary = msg!(
            "keyboard.summary",
            "{view}: {time}",
            view = labels[self.selected].clone(),
            // Full dates/milliseconds remain in retained diagnostic evidence.
            time = sample
                .time
                .split(' ')
                .next_back()
                .unwrap_or(&sample.time)
                .split('.')
                .next()
                .unwrap_or(&sample.time)
        );
        let mode = sample.mode_text();
        let rows = sample.rows();
        let mode_keys = sample
            .core
            .as_ref()
            .map(|core| core.mode_keys.iter().copied().collect::<Vec<_>>());
        let empty = if sample.system.is_none() {
            msg!("keyboard.system_unavailable", "System sample unavailable.")
        } else if !sample.app_active || sample.changing {
            msg!(
                "keyboard.no_down_inactive",
                "No system keys down. App comparison is unavailable while inactive or changing."
            )
        } else {
            msg!("keyboard.empty", "No system keys down or mismatches.")
        };
        if let Some(keys) = mode_keys
            && self.mode_keys != keys
        {
            self.mode_keys = keys;
            layout_changed = true;
        }
        set_caption(self.summary, &summary, &mut self.captions);
        set_caption(
            self.paused,
            &if paused {
                msg!("keyboard.paused", "View paused")
            } else {
                Message::default()
            },
            &mut self.captions,
        );
        set_caption(self.mode, &Message::Literal(mode), &mut self.captions);
        set_caption(
            self.empty,
            &if rows.is_empty() {
                empty
            } else {
                Message::default()
            },
            &mut self.captions,
        );
        if rows != self.displayed_rows {
            self.update_rows(rows);
        }
        unsafe {
            ShowWindow(
                self.empty,
                if self.displayed_rows.is_empty() {
                    SW_SHOWNA
                } else {
                    SW_HIDE
                },
            );
        }
        layout_changed
    }
    fn update_rows(&mut self, rows: Vec<Vec<String>>) {
        // Keep the native list alive: only changed cells and row-count deltas
        // are written. Selection and the top visible key follow their identity.
        let selected = unsafe {
            SendMessageW(
                self.table,
                LVM_GETNEXTITEM,
                usize::MAX,
                LVNI_SELECTED as isize,
            )
        };
        let focused = unsafe {
            SendMessageW(
                self.table,
                LVM_GETNEXTITEM,
                usize::MAX,
                LVNI_FOCUSED as isize,
            )
        };
        let top = unsafe { SendMessageW(self.table, LVM_GETTOPINDEX, 0, 0) };
        let key_at = |index: isize| {
            self.displayed_rows
                .get(index as usize)
                .map(|row| row[0].clone())
        };
        let selected_key = key_at(selected);
        let focused_key = key_at(focused);
        let top_key = key_at(top);
        unsafe {
            SendMessageW(self.table, WM_SETREDRAW, 0, 0);
        }
        for (index, values) in rows.iter().enumerate() {
            if let Some(previous) = self.displayed_rows.get(index) {
                for (column, value) in values.iter().enumerate() {
                    if previous[column] == *value {
                        continue;
                    }
                    let mut caption = wide(value);
                    let item = LVITEMW {
                        iSubItem: column as i32,
                        pszText: caption.as_mut_ptr(),
                        ..unsafe { std::mem::zeroed() }
                    };
                    unsafe {
                        SendMessageW(
                            self.table,
                            LVM_SETITEMTEXTW,
                            index,
                            &item as *const _ as isize,
                        );
                    }
                }
            } else {
                row(self.table, values, false);
            }
        }
        for index in (rows.len()..self.displayed_rows.len()).rev() {
            unsafe {
                SendMessageW(self.table, LVM_DELETEITEM, index, 0);
            }
        }
        let clear = LVITEMW {
            stateMask: LVIS_SELECTED | LVIS_FOCUSED,
            ..unsafe { std::mem::zeroed() }
        };
        unsafe {
            SendMessageW(
                self.table,
                LVM_SETITEMSTATE,
                usize::MAX,
                &clear as *const _ as isize,
            );
        }
        for (key, state) in [(selected_key, LVIS_SELECTED), (focused_key, LVIS_FOCUSED)] {
            if let Some(index) = key.and_then(|key| rows.iter().position(|row| row[0] == key)) {
                let item = LVITEMW {
                    state,
                    stateMask: state,
                    ..unsafe { std::mem::zeroed() }
                };
                unsafe {
                    SendMessageW(
                        self.table,
                        LVM_SETITEMSTATE,
                        index,
                        &item as *const _ as isize,
                    );
                }
            }
        }
        if let Some(index) = top_key.and_then(|key| rows.iter().position(|row| row[0] == key)) {
            let current_top = unsafe { SendMessageW(self.table, LVM_GETTOPINDEX, 0, 0) };
            let mut bounds = RECT {
                left: LVIR_BOUNDS as i32,
                ..unsafe { std::mem::zeroed() }
            };
            if unsafe {
                SendMessageW(
                    self.table,
                    LVM_GETITEMRECT,
                    index,
                    &mut bounds as *mut _ as isize,
                )
            } != 0
            {
                unsafe {
                    SendMessageW(
                        self.table,
                        LVM_SCROLL,
                        0,
                        (index as isize - current_top) * (bounds.bottom - bounds.top) as isize,
                    );
                }
            }
        }
        self.displayed_rows = rows;
        unsafe {
            SendMessageW(self.table, WM_SETREDRAW, 1, 0);
            RedrawWindow(
                self.table,
                std::ptr::null(),
                0,
                RDW_INVALIDATE | RDW_NOERASE | RDW_ALLCHILDREN,
            );
        }
    }
    pub fn action(&mut self, id: usize, notification: usize, active: bool) -> bool {
        if [FREEZE, COPY, RESET].contains(&id) && notification != BN_CLICKED as usize {
            return false;
        }
        match id {
            FREEZE => {
                if self.selected == 0 {
                    self.frozen = self.current.clone();
                    if self.frozen.is_some() {
                        self.selected = 1;
                    }
                } else {
                    self.selected = 0;
                    self.last_sample = None;
                }
            }
            COPY => {
                if self.selected == 0 {
                    self.frozen = self.current.clone();
                    if self.frozen.is_some() {
                        self.selected = 1;
                    }
                }
                if let Some(sample) = self.sample() {
                    let mut export = sample.export();
                    if let Some((id, report)) = &self.last_reset {
                        export.push_str(&format!(
                            "\r\nLatest manual reset request: {id}; result: {report}"
                        ));
                    }
                    self.result_text =
                        match copy_text(unsafe { GetAncestor(self.summary, GA_ROOT) }, &export) {
                            Ok(()) => msg!("keyboard.copied", "Snapshot copied."),
                            Err(error) => error,
                        };
                }
            }
            RESET => {
                let before = capture(SHARED.get().unwrap());
                match SHARED.get().unwrap().reset_keyboard() {
                    Ok(id) => {
                        self.before = Some(before);
                        self.after = None;
                        self.reset_id = Some(id);
                        self.completed = None;
                        self.result_text =
                            msg!("keyboard.resetting", "Resetting keyboard handling…");
                        self.last_reset = Some((id, self.result_text.clone()));
                    }
                    Err(error) => self.result_text = error,
                }
            }
            VIEW if notification == CBN_SELCHANGE as usize => {
                let value = unsafe { SendMessageW(self.view, CB_GETCURSEL, 0, 0) };
                if let Some(&index) = self.view_choices.get(value as usize) {
                    self.selected = index;
                    if let Some((_, report)) = &self.last_reset {
                        self.result_text = report.clone();
                    }
                }
            }
            _ => return false,
        }
        self.render(active);
        true
    }
    pub fn layout(&self, width: i32, height: i32, unit: i32, gap: i32) -> PageLayout {
        let mut positions = Vec::new();
        let mut y = gap;
        let block = |window, y: &mut i32, positions: &mut Vec<_>| {
            let h = text_block_height(window, width);
            unsafe {
                ShowWindow(window, if h > 0 { SW_SHOWNA } else { SW_HIDE });
            }
            positions.push((window, gap, *y, width, h));
            if h > 0 {
                *y += h + gap;
            }
        };
        // All gesture labels are measured, not just the current key state.
        // A busy snapshot keeps the last configured list for geometry only.
        let mode_states = [
            msg!("keyboard.no_tap", "No tap pending"),
            msg!("keyboard.pending_tap", "Isolated tap pending"),
            msg!("keyboard.held_no_tap", "Held; no isolated tap pending"),
            msg!("keyboard.inactive", "Inactive"),
            msg!("keyboard.unavailable", "Unavailable"),
        ];
        let mode_width = edit_width(self.mode, width);
        let mut mode_height = [
            text(msg!("keyboard.typing", "Typing")),
            text(msg!("keyboard.command", "Command")),
            text(msg!(
                "keyboard.last_observed",
                "Last observed: {value}",
                value = text(msg!("keyboard.command", "Command"))
            )),
        ]
        .iter()
        .map(|value| {
            measured_text(
                self.mode,
                &text(msg!(
                    "keyboard.current_mode",
                    "Current mode: {value}",
                    value = value
                )),
                mode_width,
            )
            .cy
        })
        .max()
        .unwrap_or(unit);
        mode_height = mode_height.max(measured_text(self.mode, &unavailable(), mode_width).cy);
        if self.mode_keys.is_empty() {
            mode_height += measured_text(
                self.mode,
                &text(msg!("keyboard.no_mode_keys", "No mode keys configured.")),
                mode_width,
            )
            .cy;
        }
        for &key in &self.mode_keys {
            mode_height += mode_states
                .iter()
                .map(|state| {
                    measured_text(
                        self.mode,
                        &format!("{}: {}", key_name(key), text(state.clone())),
                        mode_width,
                    )
                    .cy
                })
                .max()
                .unwrap_or(unit);
        }
        positions.push((self.mode, gap, y, width, mode_height + gap / 2));
        y += mode_height + gap / 2 + gap;

        let buttons = [self.freeze, self.reset].map(|window| {
            let width = profiles::control_width(window, gap * 2, unit * 3).min(width);
            (
                window,
                width,
                button_height(window, width, gap).max(unit + gap / 2),
            )
        });
        let button_width = buttons.iter().map(|(_, width, _)| *width).sum::<i32>() + gap;
        let button_height = buttons
            .iter()
            .map(|(_, _, height)| *height)
            .max()
            .unwrap_or(unit);
        let paused_width = measured_text(
            self.paused,
            &text(msg!("keyboard.paused", "View paused")),
            i32::MAX / 4,
        )
        .cx
        .min(width);
        // Reserve the longest sample identity at this font; timestamps use
        // only hours/minutes/seconds on the page, full precision in evidence.
        let sample_texts = [
            msg!("keyboard.current", "Current sample"),
            msg!("keyboard.frozen", "Frozen sample"),
            msg!("keyboard.before", "Before last reset"),
            msg!("keyboard.after", "After last reset"),
        ]
        .map(|view| {
            text(msg!(
                "keyboard.summary",
                "{view}: {time}",
                view = view,
                time = "23:59:59"
            ))
        });
        let sample_width = sample_texts
            .iter()
            .map(|text| measured_text(self.summary, text, i32::MAX / 4).cx)
            .max()
            .unwrap_or(unit)
            + gap / 2;
        let beside = sample_width + paused_width + button_width + gap * 2 <= width;
        let status_width = if beside {
            width - button_width - gap
        } else {
            width
        };
        let paused_beside = sample_width + gap + paused_width <= status_width;
        let summary_width = if paused_beside {
            status_width - gap - paused_width
        } else {
            status_width
        };
        let summary_height = sample_texts
            .iter()
            .map(|text| {
                measured_text(self.summary, text, edit_width(self.summary, summary_width)).cy
            })
            .max()
            .unwrap_or(unit)
            + gap / 2;
        let paused_height = measured_text(
            self.paused,
            &text(msg!("keyboard.paused", "View paused")),
            paused_width,
        )
        .cy;
        let status_height = if paused_beside {
            summary_height.max(paused_height)
        } else {
            summary_height + gap + paused_height
        };
        let row_height = if beside {
            status_height.max(button_height)
        } else {
            status_height
        };
        let summary_y = y + (row_height - status_height) / 2;
        positions.push((self.summary, gap, summary_y, summary_width, summary_height));
        positions.push((
            self.paused,
            if paused_beside {
                gap + summary_width + gap
            } else {
                gap
            },
            if paused_beside {
                summary_y + (summary_height - paused_height).max(0) / 2
            } else {
                summary_y + summary_height + gap
            },
            paused_width,
            paused_height,
        ));
        let mut button_y = if beside { y } else { y + row_height + gap };
        if button_width <= width {
            let mut x = gap + width - button_width;
            for (window, width, height) in buttons {
                positions.push((
                    window,
                    x,
                    button_y + ((if beside { row_height } else { button_height }) - height) / 2,
                    width,
                    height,
                ));
                x += width + gap;
            }
            y = if beside {
                y + row_height + gap
            } else {
                button_y + button_height + gap
            };
        } else {
            for (window, button_width, height) in buttons {
                positions.push((
                    window,
                    gap + width - button_width,
                    button_y,
                    button_width,
                    height,
                ));
                button_y += height + gap;
            }
            y = button_y;
        }
        let show_view = self.view_choices.len() > 1;
        unsafe {
            ShowWindow(self.view, if show_view { SW_SHOWNA } else { SW_HIDE });
            ShowWindow(self.view_label, if show_view { SW_SHOWNA } else { SW_HIDE });
        }
        if show_view {
            let label = profiles::control_width(self.view_label, 0, unit).min(width);
            positions.push((self.view_label, gap, y, label, unit + gap / 2));
            let combo_width = (unit * 14).min(width);
            let combo_x = if label + gap + combo_width <= width {
                gap + label + gap
            } else {
                y += unit + gap;
                gap
            };
            positions.push((self.view, combo_x, y, combo_width, unit * 10));
            y += unit + gap * 2;
        }
        block(self.result, &mut y, &mut positions);
        let empty_width = (width - gap * 2 - unit).max(1);
        let empty_height = [
            msg!("keyboard.system_unavailable", "System sample unavailable."),
            msg!(
                "keyboard.no_down_inactive",
                "No system keys down. App comparison is unavailable while inactive or changing."
            ),
            msg!("keyboard.empty", "No system keys down or mismatches."),
        ]
        .iter()
        .map(|message| {
            measured_text(
                self.empty,
                &text(message.clone()),
                edit_width(self.empty, empty_width),
            )
            .cy
        })
        .max()
        .unwrap_or(unit)
            + gap / 2;
        let header = unsafe { SendMessageW(self.table, LVM_GETHEADER, 0, 0) } as HWND;
        let mut header_bounds: RECT = unsafe { std::mem::zeroed() };
        unsafe {
            GetWindowRect(header, &mut header_bounds);
        }
        let header_height = (header_bounds.bottom - header_bounds.top).max(unit + gap / 2);
        let table_minimum = (unit * 6 + gap * 2).max(header_height + empty_height + gap * 2);
        let table_height = (height - y - gap).max(table_minimum);
        positions.push((self.table, gap, y, width, table_height));
        positions.push((
            self.empty,
            gap * 2,
            y + header_height + gap,
            empty_width,
            empty_height,
        ));
        unsafe {
            SetWindowPos(
                self.empty,
                HWND_TOP,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
            ShowWindow(
                self.empty,
                if self.displayed_rows.is_empty() {
                    SW_SHOWNA
                } else {
                    SW_HIDE
                },
            );
        }
        y += table_height + gap;
        (positions, y)
    }

    pub fn fit_columns(&self) {
        let mut bounds: RECT = unsafe { std::mem::zeroed() };
        let mut widths = [0; 4];
        unsafe {
            GetWindowRect(self.table, &mut bounds);
            let dc = GetDC(self.table);
            let old = SelectObject(dc, SendMessageW(self.table, WM_GETFONT, 0, 0));
            for (column, width) in widths.iter_mut().enumerate() {
                let mut caption = [0u16; 256];
                let mut header: LVCOLUMNW = std::mem::zeroed();
                header.mask = LVCF_TEXT;
                header.pszText = caption.as_mut_ptr();
                header.cchTextMax = caption.len() as i32;
                SendMessageW(
                    self.table,
                    LVM_GETCOLUMNW,
                    column,
                    &mut header as *mut _ as isize,
                );
                let length = caption
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(caption.len());
                let mut size: SIZE = std::mem::zeroed();
                GetTextExtentPoint32W(dc, caption.as_ptr(), length as i32, &mut size);
                *width = (size.cx + size.cy * 2).max(1);
            }
            // All normalized key names and all app/match labels are measured;
            // the currently displayed rows never determine column geometry.
            for code in 1..=254 {
                if let Some(key) = Key::from_code(code) {
                    let caption = wide(&key_name(key));
                    let mut size: SIZE = std::mem::zeroed();
                    GetTextExtentPoint32W(
                        dc,
                        caption.as_ptr(),
                        caption.len() as i32 - 1,
                        &mut size,
                    );
                    widths[0] = widths[0].max(size.cx + size.cy * 2);
                }
            }
            for (column, values) in [
                (1, vec![down(true), down(false)]),
                (
                    2,
                    vec![
                        down(true),
                        down(false),
                        unavailable(),
                        text(msg!("keyboard.inactive", "Inactive")),
                        text(msg!(
                            "keyboard.last_observed",
                            "Last observed: {value}",
                            value = down(true)
                        )),
                    ],
                ),
                (
                    3,
                    vec![
                        text(msg!("keyboard.match", "Match")),
                        text(msg!("keyboard.mismatch", "Mismatch")),
                        text(msg!("keyboard.unknown", "Unknown")),
                    ],
                ),
            ] {
                for value in values {
                    let caption = wide(&value);
                    let mut size: SIZE = std::mem::zeroed();
                    GetTextExtentPoint32W(
                        dc,
                        caption.as_ptr(),
                        caption.len() as i32 - 1,
                        &mut size,
                    );
                    widths[column] = widths[column].max(size.cx + size.cy * 2);
                }
            }
            SelectObject(dc, old);
            ReleaseDC(self.table, dc);
            // Always reserve scrollbar space, even before the list fills.
            let extra = (bounds.right
                - bounds.left
                - widths.iter().sum::<i32>()
                - GetSystemMetrics(SM_CXVSCROLL)
                - 2)
            .max(0);
            let shares = [28, 22, 30, 20];
            let mut used = 0;
            for column in 0..4 {
                let share = if column == 3 {
                    extra - used
                } else {
                    extra * shares[column] / 100
                };
                widths[column] += share;
                used += share;
            }
            for (column, width) in widths.into_iter().enumerate() {
                SendMessageW(self.table, LVM_SETCOLUMNWIDTH, column, width as isize);
            }
        }
    }
}

fn edit_width(window: HWND, width: i32) -> i32 {
    let margins = unsafe { SendMessageW(window, EM_GETMARGINS, 0, 0) } as u32;
    (width - (margins & 0xffff) as i32 - (margins >> 16) as i32).max(1)
}

fn measured_text(window: HWND, value: &str, width: i32) -> SIZE {
    let caption = wide(&value);
    let mut bounds = RECT {
        right: width.max(1),
        ..unsafe { std::mem::zeroed() }
    };
    unsafe {
        let dc = GetDC(window);
        let old = SelectObject(dc, SendMessageW(window, WM_GETFONT, 0, 0));
        DrawTextW(
            dc,
            caption.as_ptr(),
            caption.len() as i32 - 1,
            &mut bounds,
            DT_CALCRECT | DT_WORDBREAK | DT_EDITCONTROL | DT_NOPREFIX,
        );
        SelectObject(dc, old);
        ReleaseDC(window, dc);
    }
    SIZE {
        cx: bounds.right - bounds.left,
        cy: bounds.bottom - bounds.top,
    }
}

fn button_height(window: HWND, width: i32, gap: i32) -> i32 {
    let mut caption = vec![0; unsafe { GetWindowTextLengthW(window) }.max(0) as usize + 1];
    unsafe {
        let length = GetWindowTextW(window, caption.as_mut_ptr(), caption.len() as i32);
        let mut rect = RECT {
            right: (width - gap * 2).max(1),
            ..std::mem::zeroed()
        };
        let dc = GetDC(window);
        let old = SelectObject(dc, SendMessageW(window, WM_GETFONT, 0, 0));
        DrawTextW(
            dc,
            caption.as_ptr(),
            length,
            &mut rect,
            DT_CALCRECT | DT_WORDBREAK,
        );
        SelectObject(dc, old);
        ReleaseDC(window, dc);
        rect.bottom + gap
    }
}
fn copy_text(owner: HWND, value: &str) -> Result<(), Message> {
    let data: Vec<u16> = value.encode_utf16().chain(Some(0)).collect();
    unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, data.len() * 2);
        if memory.is_null() {
            return Err(msg!(
                "keyboard.copy_failed",
                "Cannot copy snapshot to the clipboard."
            ));
        }
        let target = GlobalLock(memory);
        if target.is_null() {
            GlobalFree(memory);
            return Err(msg!(
                "keyboard.copy_failed",
                "Cannot copy snapshot to the clipboard."
            ));
        }
        std::ptr::copy_nonoverlapping(data.as_ptr(), target.cast::<u16>(), data.len());
        GlobalUnlock(memory);
        if OpenClipboard(owner) == 0 {
            GlobalFree(memory);
            return Err(msg!(
                "keyboard.copy_failed",
                "Cannot copy snapshot to the clipboard."
            ));
        }
        let copied = EmptyClipboard() != 0 && SetClipboardData(13, memory as isize) != 0;
        CloseClipboard();
        if copied {
            Ok(())
        } else {
            GlobalFree(memory);
            Err(msg!(
                "keyboard.copy_failed",
                "Cannot copy snapshot to the clipboard."
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Snapshot {
        let mut core = typing_core::Core::new(
            Config::parse("[modekeys]\nCapsLock=mode\nLMenu=mode\n").unwrap(),
        );
        core.restart([Key::from_code(162).unwrap(), Key::RIGHT_SHIFT])
            .unwrap();
        Snapshot {
            time: "test".into(),
            interval: Duration::ZERO,
            system: Some([Key::RIGHT_SHIFT, Key::from_code(65).unwrap()].into()),
            core: Some(core.keyboard_state()),
            tracking: Some([Key::from_code(88).unwrap()].into()),
            target: Some(Lifecycle::Enable),
            status: Message::default(),
            processing: false,
            failed: false,
            hook: true,
            changing: false,
            caps: Some(false),
            app_active: true,
            reset_ready: true,
        }
    }
    #[test]
    fn held_projection_compares_core_only_and_preserves_unknown() {
        let mut sample = sample();
        let rows = sample.rows();
        assert_eq!(rows.len(), 3);
        assert!(
            rows.iter()
                .any(|row| row == &["A", "Down", "Up", "Mismatch"])
        );
        assert!(
            rows.iter()
                .any(|row| row == &["Left Ctrl", "Up", "Down", "Mismatch"])
        );
        assert!(
            rows.iter()
                .any(|row| row == &["Right Shift", "Down", "Down", "Match"])
        );
        assert!(!rows.iter().any(|row| row[0] == "X"));
        assert!(sample.export().contains("Windows input tracking: X"));
        sample.app_active = false;
        assert_eq!(sample.rows().len(), 2);
        assert!(sample.rows().iter().all(|row| row[3] == "Unknown"));
        sample.system = None;
        assert!(sample.rows().is_empty());
        sample.system = Some(BTreeSet::new());
        sample.app_active = true;
        sample.changing = true;
        assert!(sample.rows().is_empty());
    }
    #[test]
    fn mode_projection_uses_gesture_observation_and_remains_with_no_held_rows() {
        let mut sample = sample();
        let core = sample.core.as_mut().unwrap();
        core.held = [Key::CAPS_LOCK].into();
        core.isolated_mode_key = true;
        core.command_mode = true;
        assert!(
            sample
                .mode_text()
                .contains("Caps Lock: Isolated tap pending")
        );
        assert!(sample.mode_text().contains("Current mode: Command"));
        sample.core.as_mut().unwrap().isolated_mode_key = false;
        assert!(
            sample
                .mode_text()
                .contains("Caps Lock: Held; no isolated tap pending")
        );
        sample.core.as_mut().unwrap().held.clear();
        sample.system = Some(BTreeSet::new());
        assert!(sample.rows().is_empty());
        assert!(sample.mode_text().contains("Left Alt: No tap pending"));
        sample.app_active = false;
        assert!(sample.mode_text().contains("Last observed: Command"));
        assert!(sample.mode_text().contains("Caps Lock: Inactive"));
        sample.core = None;
        assert_eq!(sample.mode_text(), "Unavailable");
    }
}

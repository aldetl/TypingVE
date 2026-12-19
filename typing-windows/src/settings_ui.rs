//! Immediate application settings, native controls and local shortcut recording.
use super::*;
use typing_host::profiles::{Application, Recorder, guarded_write};

pub const RECORD: usize = 2030;
pub const CLEAR: usize = 2031;
pub const AUTO: usize = 2032;
pub const TIMEOUT: usize = 2033;
pub const SPIN: usize = 2034;
pub const INDICATOR: usize = 2035;
const SHORTCUT_LABEL: usize = 2036;
const SHORTCUT_VALUE: usize = 2037;
const SHORTCUT_ERROR: usize = 2038;
const AUTO_ERROR: usize = 2039;
const INDICATOR_ERROR: usize = 2040;
const SECONDS: usize = 2041;

pub struct Settings {
    pub controls: Vec<HWND>,
    recorder: Option<Recorder>,
    generation: u64,
    restore_registration: bool,
    updating: bool,
}

fn caption(window: HWND) -> String {
    let mut text = vec![0; unsafe { GetWindowTextLengthW(window) }.max(0) as usize + 1];
    let length = unsafe { GetWindowTextW(window, text.as_mut_ptr(), text.len() as i32) };
    String::from_utf16_lossy(&text[..length as usize])
}

/// Change only named common keys, retaining all other source bytes.
fn candidate(app: &Application, values: &[(&str, Option<String>)]) -> Result<Application, Message> {
    let ending = if app.source.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut section = "";
    let mut output = String::new();
    let mut inserted = false;
    let additions: String = values
        .iter()
        .filter_map(|(name, value)| {
            value
                .as_ref()
                .map(|value| format!("{name}={value}{ending}"))
        })
        .collect();
    for line in app.source.split_inclusive('\n') {
        let value = line.trim_start_matches('\u{feff}').trim();
        if value.starts_with('[') && value.ends_with(']') {
            section = &value[1..value.len() - 1];
            if section == "common" && !inserted {
                output.push_str(line);
                if !line.ends_with('\n') {
                    output.push_str(ending);
                }
                output.push_str(&additions);
                inserted = true;
                continue;
            }
        }
        if section == "common"
            && value
                .split_once('=')
                .is_some_and(|(key, _)| values.iter().any(|(name, _)| key.trim() == *name))
        {
            continue;
        }
        output.push_str(line);
    }
    if !inserted && !additions.is_empty() {
        if !output.is_empty() && !output.ends_with('\n') {
            output.push_str(ending);
        }
        output.push_str(&format!("[common]{ending}{additions}"));
    }
    Application::parse(app.path.clone(), output)
}

fn save(app: &Application, next: &Application) -> Result<(), Message> {
    if app.source == next.source {
        return Ok(());
    }
    guarded_write(
        &app.path,
        next.source.as_bytes(),
        Some(app.source.as_bytes()),
        false,
    )
}

fn shortcut(chord: Chord) -> Result<Chord, Message> {
    let flags = hotkey_modifiers(chord);

    if flags & (MOD_CONTROL | MOD_ALT) == 0
        || [
            Modifiers::COMMAND,
            Modifiers::LEFT_COMMAND,
            Modifiers::RIGHT_COMMAND,
            Modifiers::CAPS_LOCK,
        ]
        .into_iter()
        .any(|flag| chord.modifiers.contains(flag))
        || modifier(chord.key)
        || chord.key == Key::CAPS_LOCK
        || matches!(chord.key.code(), 0 | 16 | 17 | 18 | 91 | 92)
    {
        return Err(msg!(
            "settings.shortcut_shape",
            "Use Control or Alt with a supported key; Shift is optional."
        ));
    }
    let mut modifiers = Modifiers::default();
    for (flag, native) in [
        (Modifiers::CONTROL, MOD_CONTROL),
        (Modifiers::ALT, MOD_ALT),
        (Modifiers::SHIFT, MOD_SHIFT),
    ] {
        if flags & native != 0 {
            modifiers = modifiers.with(flag);
        }
    }
    Ok(Chord {
        key: chord.key,
        modifiers,
    })
}

impl Settings {
    pub fn new(page: HWND) -> Result<Self, Message> {
        let mut controls = Vec::new();
        for (id, class, message, style) in [
            (
                SHORTCUT_LABEL,
                "STATIC",
                msg!("settings.shortcut", "Enable/disable shortcut:"),
                0,
            ),
            (
                SHORTCUT_VALUE,
                "EDIT",
                Message::from(""),
                WS_TABSTOP | ES_READONLY as u32 | ES_MULTILINE as u32,
            ),
            (
                RECORD,
                "BUTTON",
                msg!("settings.record", "Record…"),
                WS_TABSTOP,
            ),
            (CLEAR, "BUTTON", msg!("settings.clear", "Clear"), WS_TABSTOP),
            (
                SHORTCUT_ERROR,
                "EDIT",
                Message::from(""),
                WS_TABSTOP | ES_READONLY as u32 | ES_MULTILINE as u32,
            ),
            (
                AUTO,
                "BUTTON",
                msg!("settings.auto_exit", "Auto-exit command mode after"),
                WS_TABSTOP | BS_CHECKBOX as u32 | BS_MULTILINE as u32,
            ),
            (
                TIMEOUT,
                "EDIT",
                Message::from(""),
                WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL as u32,
            ),
            (
                SPIN,
                "msctls_updown32",
                Message::from(""),
                UDS_ARROWKEYS | UDS_NOTHOUSANDS,
            ),
            (SECONDS, "STATIC", msg!("settings.seconds", "seconds"), 0),
            (
                AUTO_ERROR,
                "EDIT",
                Message::from(""),
                WS_TABSTOP | ES_READONLY as u32 | ES_MULTILINE as u32,
            ),
            (
                INDICATOR,
                "BUTTON",
                msg!(
                    "settings.indicator",
                    "Show command-mode indicator near pointer"
                ),
                WS_TABSTOP | BS_CHECKBOX as u32 | BS_MULTILINE as u32,
            ),
            (
                INDICATOR_ERROR,
                "EDIT",
                Message::from(""),
                WS_TABSTOP | ES_READONLY as u32 | ES_MULTILINE as u32,
            ),
        ] {
            controls.push(child(page, class, message, style, id)?);
        }
        let mut result = Self {
            controls,
            recorder: None,
            generation: 0,
            restore_registration: false,
            updating: false,
        };
        unsafe {
            SendMessageW(
                result.get(SPIN),
                UDM_SETRANGE32,
                i32::MIN as usize,
                i32::MAX as isize,
            );
        }
        result.confirmed();
        Ok(result)
    }
    pub fn get(&self, id: usize) -> HWND {
        self.controls
            .iter()
            .copied()
            .find(|&w| unsafe { GetDlgCtrlID(w) } as usize == id)
            .unwrap()
    }
    fn error(&self, id: usize, result: Result<(), Message>) {
        let message = result
            .err()
            .map(|error| {
                msg!(
                    "settings.save_error",
                    "Cannot change setting: {error}",
                    error = error
                )
            })
            .unwrap_or_else(|| "".into());
        language::set_caption(self.get(id), &message);
    }
    fn confirmed(&mut self) {
        self.updating = true;
        let app = SHARED
            .get()
            .unwrap()
            .state
            .lock()
            .unwrap()
            .profiles
            .application
            .clone();
        unsafe {
            SendMessageW(
                self.get(AUTO),
                BM_SETCHECK,
                usize::from(app.settings.auto_exit),
                0,
            );
            SetWindowTextW(
                self.get(TIMEOUT),
                wide(&app.settings.auto_exit_seconds.to_string()).as_ptr(),
            );
            SendMessageW(
                self.get(SPIN),
                UDM_SETPOS32,
                0,
                app.settings.auto_exit_seconds as isize,
            );
            EnableWindow(self.get(TIMEOUT), i32::from(app.settings.auto_exit));
            EnableWindow(self.get(SPIN), i32::from(app.settings.auto_exit));
            SendMessageW(
                self.get(INDICATOR),
                BM_SETCHECK,
                usize::from(Feedback::from_config(&app.settings).is_ok_and(|f| f.command_tip)),
                0,
            );
            EnableWindow(
                self.get(CLEAR),
                i32::from(app.settings.global_hotkey.is_some()),
            );
        }
        if self.recorder.is_none() {
            language::set_caption(
                self.get(SHORTCUT_VALUE),
                &app.settings
                    .global_hotkey
                    .map(|c| Message::from(c.to_string()))
                    .unwrap_or(msg!("settings.unset", "Not set")),
            );
        }
        self.updating = false;
    }
    pub fn action(&mut self, id: usize, notification: usize, owner: HWND) -> bool {
        if self.updating {
            return false;
        }
        if [RECORD, CLEAR, AUTO, INDICATOR].contains(&id) && notification == BN_CLICKED as usize {
            match id {
                RECORD => {
                    if self.recorder.is_some() {
                        self.finish_recording(owner, None);
                    } else {
                        self.start_recording(owner);
                    }
                }
                CLEAR => {
                    let result = self.set_shortcut(owner, None);
                    self.error(SHORTCUT_ERROR, result);
                    self.confirmed();
                }
                AUTO => self.auto_exit(true),
                INDICATOR => {
                    let app = SHARED
                        .get()
                        .unwrap()
                        .state
                        .lock()
                        .unwrap()
                        .profiles
                        .application
                        .clone();
                    let enabled =
                        unsafe { SendMessageW(self.get(INDICATOR), BM_GETCHECK, 0, 0) } == 0;
                    let result = candidate(
                        &app,
                        &[(
                            "mode_cursor_tip",
                            Some(if enabled { "on" } else { "off" }.into()),
                        )],
                    )
                    .and_then(|next| {
                        Feedback::from_config(&next.settings)?;
                        save(&app, &next)?;
                        SHARED
                            .get()
                            .unwrap()
                            .state
                            .lock()
                            .unwrap()
                            .profiles
                            .application = next;
                        Ok(())
                    });
                    self.error(INDICATOR_ERROR, result);
                    self.confirmed();
                }
                _ => {}
            }
            true
        } else if id == TIMEOUT && notification == EN_KILLFOCUS as usize {
            self.auto_exit(false);
            true
        } else {
            false
        }
    }
    fn auto_exit(&mut self, toggle: bool) {
        let app = SHARED
            .get()
            .unwrap()
            .state
            .lock()
            .unwrap()
            .profiles
            .application
            .clone();
        let enabled = if toggle {
            !app.settings.auto_exit
        } else {
            app.settings.auto_exit
        };
        let seconds = if toggle {
            Ok(app.settings.auto_exit_seconds)
        } else {
            caption(self.get(TIMEOUT)).trim().parse::<i32>()
        };
        let result = seconds
            .map_err(|_| {
                msg!(
                    "settings.invalid_timeout",
                    "Enter a whole number of seconds (−2147483648 to 2147483647)."
                )
            })
            .and_then(|seconds| {
                let next = candidate(
                    &app,
                    &[
                        (
                            "mode_auto_exit",
                            Some(if enabled { "on" } else { "off" }.into()),
                        ),
                        ("mode_auto_exit_time", Some(seconds.to_string())),
                    ],
                )?;
                save(&app, &next)?;
                let mut state = SHARED.get().unwrap().state.lock().unwrap();
                state.core.set_auto_exit(enabled, seconds);
                state.profiles.application = next;
                Ok(())
            });
        self.error(AUTO_ERROR, result);
        self.confirmed();
    }
    pub fn step(&mut self, delta: i32) {
        let app = SHARED
            .get()
            .unwrap()
            .state
            .lock()
            .unwrap()
            .profiles
            .application
            .clone();
        if !app.settings.auto_exit {
            return;
        }
        let current = caption(self.get(TIMEOUT)).trim().parse::<i32>();
        if let Ok(value) = current {
            unsafe {
                SetWindowTextW(
                    self.get(TIMEOUT),
                    wide(&value.saturating_add(delta)).as_ptr(),
                );
            }
        }
        self.auto_exit(false);
    }
    fn set_shortcut(&mut self, owner: HWND, chord: Option<Chord>) -> Result<(), Message> {
        let shared = SHARED.get().unwrap();
        let (app, registered, old_id) = {
            let state = shared.state.lock().unwrap();
            (
                state.profiles.application.clone(),
                state.hotkey_registered,
                state.hotkey_id,
            )
        };
        let chord = chord.map(shortcut).transpose()?;
        if chord == app.settings.global_hotkey {
            return Ok(());
        }
        let next = candidate(&app, &[("hotkey", chord.map(|c| c.to_string()))])?;
        // Validate active mappings against the new reserved application shortcut.
        {
            let state = shared.state.lock().unwrap();
            for candidate in [&state.profiles.active, &state.profiles.pending]
                .into_iter()
                .flatten()
            {
                typing_host::profiles::Profile::parse(&candidate.document.text, chord)?;
            }
        }
        let new_id = if old_id == 1 { 2 } else { 1 };
        if let Some(chord) = chord
            && unsafe {
                RegisterHotKey(
                    owner,
                    new_id,
                    hotkey_modifiers(chord) | MOD_NOREPEAT,
                    chord.key.code() as u32,
                )
            } == 0
        {
            return Err(last_error(&msg!("settings.register", "Register shortcut")));
        }
        if let Err(error) = save(&app, &next) {
            if chord.is_some() {
                unsafe {
                    UnregisterHotKey(owner, new_id);
                }
            }
            return Err(error);
        }
        unsafe {
            if registered {
                UnregisterHotKey(owner, old_id);
            }
            if chord.is_some() && !registered {
                UnregisterHotKey(owner, new_id);
            }
        }
        let mut state = shared.state.lock().unwrap();
        state.hotkey_id = new_id;
        state.hotkey_registered = registered && chord.is_some();
        state.core.set_global_hotkey(chord);
        state.profiles.application = next;
        Ok(())
    }
    fn start_recording(&mut self, owner: HWND) {
        let shared = SHARED.get().unwrap();
        self.restore_registration = shared.state.lock().unwrap().hotkey_registered;
        match configure_hotkey(owner, shared, false) {
            Err(error) => self.error(SHORTCUT_ERROR, Err(error)),
            Ok(()) => {
                shared.settings_recording.store(true, Ordering::SeqCst);
                self.generation = shared.generation.load(Ordering::SeqCst);
                self.recorder = Some(Recorder::default());
                unsafe {
                    SetFocus(self.get(RECORD));
                }
                language::set_caption(self.get(RECORD), &msg!("settings.cancel", "Cancel"));
                language::set_caption(
                    self.get(SHORTCUT_VALUE),
                    &msg!(
                        "settings.press",
                        "Press and release a shortcut; Escape cancels."
                    ),
                );
                self.error(SHORTCUT_ERROR, Ok(()));
            }
        }
    }
    fn finish_recording(&mut self, owner: HWND, chord: Option<Result<Chord, Message>>) {
        self.recorder = None;
        let shared = SHARED.get().unwrap();
        shared.settings_recording.store(false, Ordering::SeqCst);
        let result = configure_hotkey(owner, shared, self.restore_registration).and_then(|()| {
            if let Some(chord) = chord {
                self.set_shortcut(owner, Some(chord?))
            } else {
                Ok(())
            }
        });
        self.error(SHORTCUT_ERROR, result);
        language::set_caption(self.get(RECORD), &msg!("settings.record", "Record…"));
        self.confirmed();
    }
    pub fn tick(&mut self, owner: HWND, visible: bool) {
        if self.recorder.is_some()
            && (!visible
                || unsafe { GetForegroundWindow() } != owner
                || unsafe { GetFocus() } != self.get(RECORD)
                || SHARED.get().unwrap().generation.load(Ordering::SeqCst) != self.generation)
        {
            self.finish_recording(owner, None);
        }
    }
    pub fn translate(&mut self, message: &MSG, owner: HWND) -> bool {
        if self.recorder.is_some() {
            self.tick(owner, true);
            if self.recorder.is_none() {
                return false;
            }
            if [WM_KEYDOWN, WM_SYSKEYDOWN, WM_KEYUP, WM_SYSKEYUP].contains(&message.message) {
                let down = matches!(message.message, WM_KEYDOWN | WM_SYSKEYDOWN);
                if message.wParam == VK_ESCAPE as usize {
                    self.finish_recording(owner, None);
                    return true;
                }
                if down && message.lParam & (1 << 30) != 0 {
                    return true;
                }
                let event = KBDLLHOOKSTRUCT {
                    vkCode: message.wParam as u32,
                    scanCode: ((message.lParam >> 16) & 0xff) as u32,
                    flags: if message.lParam & (1 << 24) != 0 {
                        LLKHF_EXTENDED
                    } else {
                        0
                    },
                    time: 0,
                    dwExtraInfo: 0,
                };
                if let Some(key) = normalize_native(&event) {
                    let recorder = self.recorder.as_mut().unwrap();
                    recorder.input(key, down);
                    if !down && recorder.released() {
                        let chord = if let Some(error) = recorder.error.clone() {
                            Err(error)
                        } else if let Some(value) = recorder.chord.clone() {
                            value
                                .parse::<Chord>()
                                .map_err(|error| Message::from(error.to_string()))
                                .and_then(shortcut)
                        } else {
                            Err(msg!(
                                "settings.shortcut_shape",
                                "Use Control or Alt with a supported key; Shift is optional."
                            ))
                        };
                        self.finish_recording(owner, Some(chord));
                    }
                }
                return true;
            }
        }
        if message.hwnd == self.get(TIMEOUT)
            && message.message == WM_KEYDOWN
            && message.wParam == VK_RETURN as usize
        {
            self.auto_exit(false);
            return true;
        }
        false
    }
    pub fn layout(
        &self,
        positions: &mut Vec<(HWND, i32, i32, i32, i32)>,
        width: i32,
        unit: i32,
        gap: i32,
        mut y: i32,
    ) -> i32 {
        let height = unit + gap / 2;
        // Each message stays in one wrapped control; rows wrap at measured widths.
        for row in [
            vec![SHORTCUT_LABEL, SHORTCUT_VALUE, RECORD, CLEAR],
            vec![SHORTCUT_ERROR],
            vec![AUTO, TIMEOUT, SPIN, SECONDS],
            vec![AUTO_ERROR],
            vec![INDICATOR],
            vec![INDICATOR_ERROR],
        ] {
            let mut x = gap;
            let mut row_height = 0;
            let mut row_start = positions.len();
            for id in row {
                let window = self.get(id);
                if [SHORTCUT_ERROR, AUTO_ERROR, INDICATOR_ERROR].contains(&id) {
                    let h = text_block_height(window, width);
                    unsafe {
                        ShowWindow(window, if h == 0 { SW_HIDE } else { SW_SHOWNA });
                    }
                    positions.push((window, gap, y, width, h));
                    row_height = h;
                    continue;
                }
                let checkbox = [AUTO, INDICATOR].contains(&id);
                let mut ideal = SIZE { cx: 0, cy: 0 };
                if checkbox {
                    unsafe {
                        SendMessageW(window, BCM_GETIDEALSIZE, 0, &mut ideal as *mut _ as isize);
                    }
                }
                let w = if checkbox {
                    ideal.cx + gap
                } else if id == TIMEOUT {
                    (unit * 7).min((width - unit * 2 - gap).max(unit * 2))
                } else if id == SPIN {
                    unit * 2
                } else {
                    profiles::control_width(window, gap * 2, unit * 2)
                }
                .min(width);
                // Reserve both pieces before wrapping the timeout edit/stepper pair.
                let required = if id == TIMEOUT { w + gap + unit * 2 } else { w };
                if x > gap && x + required > width + gap {
                    for position in &mut positions[row_start..] {
                        position.2 += (row_height - position.4) / 2;
                    }
                    row_start = positions.len();
                    y += row_height + gap;
                    x = gap;
                    row_height = 0;
                }
                let h = if checkbox {
                    ideal.cx = w;
                    unsafe {
                        SendMessageW(window, BCM_GETIDEALSIZE, 0, &mut ideal as *mut _ as isize);
                    }
                    ideal.cy.max(height)
                } else if id == SHORTCUT_LABEL {
                    let mut bounds = RECT {
                        right: w,
                        ..unsafe { std::mem::zeroed() }
                    };
                    let text = wide(&caption(window));
                    unsafe {
                        let dc = GetDC(window);
                        let font = SendMessageW(window, WM_GETFONT, 0, 0);
                        let old = SelectObject(dc, font);
                        DrawTextW(
                            dc,
                            text.as_ptr(),
                            -1,
                            &mut bounds,
                            DT_CALCRECT | DT_WORDBREAK,
                        );
                        SelectObject(dc, old);
                        ReleaseDC(window, dc);
                    }
                    (bounds.bottom + gap / 2).max(height)
                } else if id == SHORTCUT_VALUE {
                    text_block_height(window, w).max(height)
                } else {
                    height
                };
                positions.push((window, x, y, w, h));
                x += w + gap;
                row_height = row_height.max(h);
            }
            for position in &mut positions[row_start..] {
                position.2 += (row_height - position.4) / 2;
            }
            if row_height > 0 {
                y += row_height + gap;
            }
        }
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn source_preservation_and_clear() {
        let source = "\u{feff}; retained\r\n[common]\r\nhotkey=Control+Q\r\nmode_auto_exit=on\r\n[profiles]\r\nactive=profiles/mine.typing.ini\r\n[common]\r\nhotkey=Alt+Q\r\n";
        let app = Application::parse(
            std::env::temp_dir().join("configuration.ini"),
            source.into(),
        )
        .unwrap();
        let next = candidate(
            &app,
            &[("hotkey", None), ("mode_auto_exit_time", Some("17".into()))],
        )
        .unwrap();
        assert!(next.source.starts_with('\u{feff}'));
        assert!(!next.source.contains("hotkey="));
        assert!(
            next.source
                .contains("[profiles]\r\nactive=profiles/mine.typing.ini\r\n")
        );
        assert_eq!(next.settings.auto_exit_seconds, 17);
        assert_eq!(next.selected, app.selected);
        assert!(!next.source.replace("\r\n", "").contains('\n'));
    }
    #[test]
    fn shortcut_validation() {
        for value in [
            "Q",
            "Shift+Q",
            "Control+CapsLock",
            "Control+ControlKey",
            "LWin+Q",
        ] {
            if let Ok(chord) = value.parse() {
                assert!(shortcut(chord).is_err(), "{value}");
            }
        }
        assert_eq!(
            shortcut("LControlKey+Q".parse().unwrap())
                .unwrap()
                .to_string(),
            "Control+Q"
        );
        assert!(shortcut("Control+Alt+Shift+Q".parse().unwrap()).is_ok());
    }
}

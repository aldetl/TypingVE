//! Native update result view and request lifetime. Shared policy owns selection.
use super::*;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use typing_host::updates::{self, Architecture, Discovery, OsVersion, Platform};
use windows_sys::Win32::{
    System::{Com::*, SystemInformation::*},
    UI::Shell::*,
};

const RETRY: usize = 3101;
const OPEN: usize = 3102;
static ACTIVE: AtomicBool = AtomicBool::new(false);
thread_local! {
    // The pinned Win7 build-std TLS macro warns despite this const initializer.
    // Use the same target-scoped workaround as the main UI's TLS declaration.
    #[cfg_attr(target_vendor = "win7", allow(clippy::missing_const_for_thread_local))]
    static WINDOW: std::cell::Cell<HWND> = const { std::cell::Cell::new(0) };
}
enum Query {
    Direct(Receiver<Result<Discovery, Message>>),
    Store {
        receiver: Receiver<Result<store::UpdateResult, Message>>,
        _request: store::UpdateQuery,
    },
}
struct Dialog {
    view: HWND,
    retry: HWND,
    open: HWND,
    close: HWND,
    font: HFONT,
    dpi: u32,
    done: bool,
    scroll: i32,
    total: i32,
    query: Option<Query>,
    cancelled: Arc<AtomicBool>,
    started: Instant,
    body: Message,
    destination: Option<String>,
}
impl Dialog {
    fn present(&mut self, window: HWND, body: Message, destination: Option<String>) {
        self.body = body;
        self.destination = destination;
        unsafe {
            ShowWindow(
                self.open,
                if self.destination.is_some() {
                    SW_SHOWNA
                } else {
                    SW_HIDE
                },
            );
            EnableWindow(self.retry, if self.query.is_some() { 0 } else { 1 });
        }
        self.render_body(window, self.body.clone());
    }
    fn render_body(&self, window: HWND, body: Message) {
        language::set_caption(
            self.view,
            &msg!(
                "updates.body",
                "Current version: {version}\n\n{result}",
                version = env!("CARGO_PKG_VERSION"),
                result = body
            ),
        );
        layout(window, false);
    }
    fn start(&mut self, window: HWND) {
        if self.query.is_some() {
            return;
        }
        self.cancelled = Arc::new(AtomicBool::new(false));
        self.started = Instant::now();
        if ACTIVE
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            self.present(
                window,
                msg!(
                    "updates.busy",
                    "The previous check is finishing. Please try again."
                ),
                None,
            );
            return;
        }
        if distribution::packaged() {
            let (sender, receiver) = mpsc::channel();
            match store::check_updates(window, sender) {
                Ok(Some(query)) => {
                    self.query = Some(Query::Store {
                        receiver,
                        _request: query,
                    })
                }
                Ok(None) => {
                    ACTIVE.store(false, Ordering::SeqCst);
                    self.present(window,msg!("updates.development","Update checking is unavailable for this development build. Public-distribution identity and eligibility have not been established."),None);
                    return;
                }
                Err(error) => {
                    ACTIVE.store(false, Ordering::SeqCst);
                    self.failed(window, error);
                    return;
                }
            }
            language::set_caption(
                self.open,
                &msg!("updates.open_store", "Open Microsoft Store"),
            );
        } else {
            let os = match windows_version() {
                Ok(os) => os,
                Err(error) => {
                    ACTIVE.store(false, Ordering::SeqCst);
                    self.failed(window, error);
                    return;
                }
            };
            let (sender, receiver) = mpsc::channel();
            let cancelled = self.cancelled.clone();
            let spawned = thread::Builder::new()
                .name("update-check".into())
                .spawn(move || {
                    struct Release;
                    impl Drop for Release {
                        fn drop(&mut self) {
                            ACTIVE.store(false, Ordering::SeqCst);
                        }
                    }
                    let _release = Release;
                    let result = (|| {
                        let bytes = fetch(&cancelled, os)?;
                        updates::discover(
                            &bytes,
                            env!("CARGO_PKG_VERSION"),
                            Platform::Windows,
                            if cfg!(target_arch = "x86") {
                                Architecture::X86
                            } else {
                                Architecture::X64
                            },
                            OsVersion(os),
                        )
                    })();
                    let _ = sender.send(result);
                });
            if let Err(error) = spawned {
                ACTIVE.store(false, Ordering::SeqCst);
                self.failed(
                    window,
                    msg!(
                        "updates.start_error",
                        "Cannot start the update check: {error}",
                        error = error.to_string()
                    ),
                );
                return;
            }
            self.query = Some(Query::Direct(receiver));
            language::set_caption(self.open, &msg!("updates.open", "Open Release Page"));
        }
        self.present(
            window,
            msg!("updates.checking", "Checking for updates…"),
            None,
        );
    }
    fn failed(&mut self, window: HWND, error: Message) {
        self.present(
            window,
            msg!(
                "updates.failed",
                "Unable to check for updates.\n\n{error}",
                error = error
            ),
            None,
        );
    }
    fn poll(&mut self, window: HWND) {
        let result = match self.query.as_ref() {
            Some(Query::Direct(receiver)) => match receiver.try_recv() {
                Ok(result) => Some(result.map(|discovery| {
                    (discovery.message(), discovery.page_url().map(String::from))
                })),
                Err(TryRecvError::Disconnected) => Some(Err(msg!(
                    "updates.interrupted",
                    "The update check was interrupted."
                ))),
                Err(TryRecvError::Empty) => None,
            },
            Some(Query::Store { receiver, .. }) => match receiver.try_recv() {
                Ok(result) => Some(result.map(|result| {
                    if result.available {
                        (
                            msg!(
                                "updates.store_available",
                                "An update is available from Microsoft Store."
                            ),
                            Some(format!(
                                "ms-windows-store://pdp/?ProductId={}",
                                result.product_id
                            )),
                        )
                    } else {
                        (
                            msg!(
                                "updates.store_current",
                                "No update currently available from Microsoft Store."
                            ),
                            None,
                        )
                    }
                })),
                Err(TryRecvError::Disconnected) => Some(Err(msg!(
                    "updates.interrupted",
                    "The update check was interrupted."
                ))),
                Err(TryRecvError::Empty) => None,
            },
            None => return,
        };
        // Store owns its service timings; the UI stops waiting after 30 seconds.
        let result = result.or_else(|| {
            (self.started.elapsed()
                >= if distribution::packaged() {
                    Duration::from_secs(30)
                } else {
                    Duration::from_secs_f64(updates::TIMEOUT_SECONDS)
                })
            .then(|| {
                Err(if distribution::packaged() {
                    msg!(
                        "updates.store_timeout",
                        "The Microsoft Store check timed out."
                    )
                } else {
                    msg!(
                        "updates.timeout",
                        "The update check timed out after 10 seconds."
                    )
                })
            })
        });
        if let Some(result) = result {
            self.cancelled.store(true, Ordering::SeqCst);
            if matches!(self.query, Some(Query::Store { .. })) {
                ACTIVE.store(false, Ordering::SeqCst);
            }
            self.query.take();
            match result {
                Ok((body, destination)) => self.present(window, body, destination),
                Err(error) => self.failed(window, error),
            }
        }
    }
}
impl Drop for Dialog {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::SeqCst);
        if matches!(self.query, Some(Query::Store { .. })) {
            ACTIVE.store(false, Ordering::SeqCst);
        }
        self.query.take();
        if self.font != 0 {
            unsafe {
                DeleteObject(self.font);
            }
        }
    }
}
fn windows_version() -> Result<[u32; 3], Message> {
    let mut version: OSVERSIONINFOW = unsafe { std::mem::zeroed() };
    version.dwOSVersionInfoSize = std::mem::size_of_val(&version) as u32;
    if unsafe { GetVersionExW(&mut version) } == 0 {
        Err(last_error(&msg!(
            "updates.os_error",
            "Read Windows version"
        )))
    } else {
        Ok([
            version.dwMajorVersion,
            version.dwMinorVersion,
            version.dwBuildNumber,
        ])
    }
}
fn fetch(cancelled: &AtomicBool, os: [u32; 3]) -> Result<Vec<u8>, Message> {
    #[cfg(debug_assertions)]
    if let Some(path) = std::env::var_os("TYPINGVE_TEST_UPDATE_FEED") {
        // Debug-only native UI fixtures; never present in a release build.
        let file = std::fs::File::open(path).map_err(|_| {
            msg!(
                "updates.invalid",
                "The release feed is invalid or unsupported."
            )
        })?;
        use std::io::Read;
        let mut bytes = Vec::new();
        file.take((updates::RESPONSE_LIMIT + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(|_| {
                msg!(
                    "updates.invalid",
                    "The release feed is invalid or unsupported."
                )
            })?;
        return Ok(bytes);
    }
    crate::update_network::fetch(cancelled, os)
}
fn layout(window: HWND, update_font: bool) {
    let pointer = unsafe { GetWindowLongPtrW(window, GWLP_USERDATA) } as *mut Dialog;
    if pointer.is_null() {
        return;
    }
    let dialog = unsafe { &mut *pointer };
    let height = ((11 * dialog.dpi * text_scale() + 3600) / 7200) as i32;
    if update_font {
        let font = unsafe {
            CreateFontW(
                -height,
                0,
                0,
                0,
                FW_NORMAL as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                0,
                0,
                CLEARTYPE_QUALITY as u32,
                0,
                wide("Segoe UI").as_ptr(),
            )
        };
        if font != 0 {
            for control in [dialog.view, dialog.retry, dialog.open, dialog.close] {
                unsafe {
                    SendMessageW(control, WM_SETFONT, font as usize, 1);
                }
            }
            let old = std::mem::replace(&mut dialog.font, font);
            if old != 0 {
                unsafe {
                    DeleteObject(old);
                }
            }
        }
    }
    let mut rect: RECT = unsafe { std::mem::zeroed() };
    unsafe {
        GetClientRect(window, &mut rect);
    }
    let gap = ui_gap(dialog.dpi);
    let width = (rect.right - 2 * gap).max(1);
    let mut rows: Vec<Vec<(HWND, i32, i32)>> = vec![Vec::new()];
    let mut used = 0;
    for control in [dialog.retry, dialog.open, dialog.close] {
        if control == dialog.open && dialog.destination.is_none() {
            continue;
        }
        let button_width = profiles::control_width(control, 2 * gap, height * 3).min(width);
        let mut text = vec![0u16; unsafe { GetWindowTextLengthW(control) }.max(0) as usize + 1];
        let mut text_rect = RECT {
            left: 0,
            top: 0,
            right: (button_width - 2 * gap).max(1),
            bottom: 0,
        };
        unsafe {
            let length = GetWindowTextW(control, text.as_mut_ptr(), text.len() as i32);
            let dc = GetDC(control);
            let old = SelectObject(dc, dialog.font);
            DrawTextW(
                dc,
                text.as_mut_ptr(),
                length,
                &mut text_rect,
                DT_CALCRECT | DT_WORDBREAK,
            );
            SelectObject(dc, old);
            ReleaseDC(control, dc);
        }
        let button_height = (text_rect.bottom - text_rect.top).max(height) + gap;
        if used > 0 && used + gap + button_width > width {
            rows.push(Vec::new());
            used = 0;
        }
        rows.last_mut()
            .unwrap()
            .push((control, button_width, button_height));
        used += button_width + if used == 0 { 0 } else { gap };
    }
    let row_heights: Vec<_> = rows
        .iter()
        .map(|row| row.iter().map(|(_, _, h)| *h).max().unwrap_or(height + gap))
        .collect();
    let actions_height = row_heights.iter().sum::<i32>() + gap * (rows.len() as i32 - 1);
    let content_height = text_block_height(dialog.view, width).max(height);
    let actions_y = gap + content_height + gap;
    dialog.total = actions_y + actions_height + gap;
    dialog.scroll = dialog.scroll.clamp(0, (dialog.total - rect.bottom).max(0));
    let info = SCROLLINFO {
        cbSize: std::mem::size_of::<SCROLLINFO>() as u32,
        fMask: SIF_RANGE | SIF_PAGE | SIF_POS | SIF_DISABLENOSCROLL,
        nMin: 0,
        nMax: dialog.total - 1,
        nPage: rect.bottom.max(1) as u32,
        nPos: dialog.scroll,
        nTrackPos: 0,
    };
    unsafe {
        SetScrollInfo(window, SB_VERT, &info, 1);
        MoveWindow(
            dialog.view,
            gap,
            gap - dialog.scroll,
            width,
            content_height,
            1,
        );
    }
    let mut row_y = actions_y - dialog.scroll;
    for (row, button_height) in rows.iter().zip(row_heights) {
        let row_width = row.iter().map(|(_, w, _)| w).sum::<i32>() + gap * (row.len() as i32 - 1);
        let mut x = gap + width - row_width;
        for &(control, w, _) in row {
            unsafe {
                MoveWindow(control, x, row_y, w, button_height, 1);
            }
            x += w + gap;
        }
        row_y += button_height + gap;
    }
}
fn open_destination(window: HWND, target: &str) -> bool {
    let store_id = target.strip_prefix("ms-windows-store://pdp/?ProductId=");
    if !updates::approved_page(target, Platform::Windows)
        && !store_id.is_some_and(|id| {
            id.len() == 12
                && id
                    .bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        })
    {
        return false;
    }
    unsafe {
        let com = CoInitializeEx(
            std::ptr::null(),
            (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32,
        );
        if com < 0 {
            return false;
        }
        let verb = wide("open");
        let url = wide(target);
        let mut info = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
            hwnd: window,
            lpVerb: verb.as_ptr(),
            lpFile: url.as_ptr(),
            nShow: SW_SHOWNORMAL,
            ..std::mem::zeroed()
        };
        let opened = ShellExecuteExW(&mut info) != 0;
        CoUninitialize();
        opened
    }
}
unsafe extern "system" fn procedure(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let pointer = unsafe { GetWindowLongPtrW(window, GWLP_USERDATA) } as *mut Dialog;
    if !pointer.is_null() {
        match message {
            WM_CLOSE => {
                unsafe {
                    (*pointer).done = true;
                }
                return 0;
            }
            WM_COMMAND => {
                if w >> 16 != BN_CLICKED as usize {
                    if w >> 16 == EN_SETFOCUS as usize || w >> 16 == BN_SETFOCUS as usize {
                        let focus = unsafe { GetFocus() };
                        let mut rect: RECT = unsafe { std::mem::zeroed() };
                        let mut bounds: RECT = unsafe { std::mem::zeroed() };
                        unsafe {
                            GetWindowRect(focus, &mut rect);
                            MapWindowPoints(0, window, (&mut rect as *mut RECT).cast(), 2);
                            GetClientRect(window, &mut bounds);
                        }
                        let dialog = unsafe { &mut *pointer };
                        if rect.top < 0 {
                            dialog.scroll += rect.top;
                        } else if rect.bottom > bounds.bottom {
                            dialog.scroll += rect.bottom - bounds.bottom;
                        }
                        layout(window, false);
                    }
                    return 0;
                }
                let dialog = unsafe { &mut *pointer };
                match w & 0xffff {
                    2 => dialog.done = true,
                    RETRY => dialog.start(window),
                    OPEN => {
                        if let Some(target) = dialog.destination.clone()
                            && !open_destination(window, &target)
                        {
                            let error = if target.starts_with("ms-windows-store:") {
                                msg!(
                                    "updates.store_launch_failed",
                                    "Unable to open Microsoft Store. Please try again."
                                )
                            } else {
                                msg!(
                                    "updates.launch_failed",
                                    "The update was found, but the release page could not be opened in your default browser. Try Open Release Page again."
                                )
                            };
                            let body = msg!(
                                "updates.destination_failed",
                                "{result}\n\n{error}",
                                result = dialog.body.clone(),
                                error = error
                            );
                            // Keep the discovery result as the retry baseline;
                            // repeated launch failures must not accumulate text.
                            dialog.render_body(window, body);
                        } else if dialog.destination.is_some() {
                            dialog.render_body(window, dialog.body.clone());
                        }
                    }
                    _ => {}
                }
                return 0;
            }
            WM_TIMER => {
                unsafe {
                    (*pointer).poll(window);
                }
                return 0;
            }
            WM_VSCROLL | WM_MOUSEWHEEL => {
                let dialog = unsafe { &mut *pointer };
                let mut bounds: RECT = unsafe { std::mem::zeroed() };
                unsafe {
                    GetClientRect(window, &mut bounds);
                }
                if message == WM_MOUSEWHEEL {
                    dialog.scroll -= ((w >> 16) as i16 as i32) * ui_gap(dialog.dpi) / 40;
                } else {
                    match (w & 0xffff) as i32 {
                        SB_LINEUP => dialog.scroll -= ui_gap(dialog.dpi) * 3,
                        SB_LINEDOWN => dialog.scroll += ui_gap(dialog.dpi) * 3,
                        SB_PAGEUP => dialog.scroll -= bounds.bottom,
                        SB_PAGEDOWN => dialog.scroll += bounds.bottom,
                        SB_TOP => dialog.scroll = 0,
                        SB_BOTTOM => dialog.scroll = dialog.total,
                        SB_THUMBTRACK | SB_THUMBPOSITION => {
                            let mut info = SCROLLINFO {
                                cbSize: std::mem::size_of::<SCROLLINFO>() as u32,
                                fMask: SIF_TRACKPOS,
                                ..unsafe { std::mem::zeroed() }
                            };
                            unsafe {
                                GetScrollInfo(window, SB_VERT, &mut info);
                            }
                            dialog.scroll = info.nTrackPos;
                        }
                        _ => {}
                    }
                }
                layout(window, false);
                return 0;
            }
            WM_SIZE => {
                layout(window, false);
                return 0;
            }
            WM_DPICHANGED | WM_SETTINGCHANGE => {
                if message == WM_DPICHANGED {
                    unsafe {
                        (*pointer).dpi = (w & 0xffff) as u32;
                    }
                    if l != 0 {
                        let rect = unsafe { &*(l as *const RECT) };
                        unsafe {
                            SetWindowPos(
                                window,
                                0,
                                rect.left,
                                rect.top,
                                rect.right - rect.left,
                                rect.bottom - rect.top,
                                SWP_NOZORDER | SWP_NOACTIVATE,
                            );
                        }
                    }
                }
                layout(window, true);
                return 0;
            }
            WM_GETMINMAXINFO if l != 0 => {
                let info = unsafe { &mut *(l as *mut MINMAXINFO) };
                let dpi = unsafe { (*pointer).dpi };
                info.ptMinTrackSize = POINT {
                    x: scale(280, dpi),
                    y: scale(260, dpi),
                };
                return 0;
            }
            WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => unsafe {
                SetTextColor(w as HDC, GetSysColor(COLOR_BTNTEXT));
                SetBkColor(w as HDC, GetSysColor(COLOR_BTNFACE));
                return GetSysColorBrush(COLOR_BTNFACE);
            },
            _ => {}
        }
    }
    unsafe { DefWindowProcW(window, message, w, l) }
}
pub(super) fn show(owner: HWND) -> Result<(), Message> {
    if SHARED
        .get()
        .is_some_and(|shared| shared.state.lock().unwrap().host.target == Lifecycle::Quit)
    {
        return Ok(());
    }
    let existing = WINDOW.with(std::cell::Cell::get);
    if unsafe { IsWindow(existing) } != 0 {
        unsafe {
            SetForegroundWindow(existing);
        }
        return Ok(());
    }
    static CLASS: OnceLock<bool> = OnceLock::new();
    if !CLASS.get_or_init(|| {
        let name = wide("TypingUpdateDialog");
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: unsafe { GetModuleHandleW(std::ptr::null()) },
            hCursor: unsafe { LoadCursorW(0, IDC_ARROW) },
            hbrBackground: (COLOR_BTNFACE + 1) as isize,
            lpszClassName: name.as_ptr(),
            ..unsafe { std::mem::zeroed() }
        };
        unsafe { RegisterClassW(&class) != 0 }
    }) {
        return Err(last_error(&msg!(
            "updates.create_dialog",
            "Create update result view"
        )));
    }
    let dpi = compatibility::window_dpi(owner);
    let mut work: RECT = unsafe { std::mem::zeroed() };
    unsafe {
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut work as *mut RECT).cast(), 0);
    }
    let width = scale(540, dpi).min(work.right - work.left).max(1);
    let height = scale(300, dpi).min(work.bottom - work.top).max(1);
    let window = unsafe {
        CreateWindowExW(
            WS_EX_CONTROLPARENT,
            wide("TypingUpdateDialog").as_ptr(),
            wide(&msg!("updates.title", "Check for Updates")).as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN | WS_VSCROLL,
            work.left + (work.right - work.left - width) / 2,
            work.top + (work.bottom - work.top - height) / 2,
            width,
            height,
            owner,
            0,
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        )
    };
    if window == 0 {
        return Err(last_error(&msg!(
            "updates.create_dialog",
            "Create update result view"
        )));
    }
    WINDOW.with(|current| current.set(window));
    let controls = (|| {
        Ok::<_, Message>((
            child(
                window,
                "EDIT",
                "",
                WS_TABSTOP | ES_MULTILINE as u32 | ES_AUTOVSCROLL as u32 | ES_READONLY as u32,
                3100,
            )?,
            child(
                window,
                "BUTTON",
                msg!("updates.again", "Check Again"),
                WS_TABSTOP | BS_NOTIFY as u32 | BS_MULTILINE as u32,
                RETRY,
            )?,
            child(
                window,
                "BUTTON",
                msg!("updates.open", "Open Release Page"),
                WS_TABSTOP | BS_NOTIFY as u32 | BS_MULTILINE as u32,
                OPEN,
            )?,
            child(
                window,
                "BUTTON",
                msg!("ui.close", "Close"),
                WS_TABSTOP | BS_NOTIFY as u32 | BS_MULTILINE as u32 | BS_DEFPUSHBUTTON as u32,
                2,
            )?,
        ))
    })();
    let (view, retry, open, close) = match controls {
        Ok(v) => v,
        Err(error) => {
            unsafe {
                DestroyWindow(window);
            }
            WINDOW.with(|current| current.set(0));
            return Err(error);
        }
    };
    let mut dialog = Box::new(Dialog {
        view,
        retry,
        open,
        close,
        font: 0,
        dpi,
        done: false,
        scroll: 0,
        total: 0,
        query: None,
        cancelled: Arc::new(AtomicBool::new(false)),
        started: Instant::now(),
        body: Message::from(""),
        destination: None,
    });
    unsafe {
        SetWindowLongPtrW(
            window,
            GWLP_USERDATA,
            (&mut *dialog as *mut Dialog) as isize as _,
        );
    }
    layout(window, true);
    dialog.start(window);
    let shared = SHARED.get().unwrap();
    let previous = shared.editor_active.swap(true, Ordering::SeqCst);
    let focus = unsafe { GetFocus() };
    unsafe {
        EnableWindow(owner, 0);
        ShowWindow(window, SW_SHOW);
        SetForegroundWindow(window);
        SetFocus(view);
        SetTimer(window, 1, 50, None);
    }
    let mut message: MSG = unsafe { std::mem::zeroed() };
    while !dialog.done && unsafe { IsWindow(window) } != 0 {
        let received = unsafe { GetMessageW(&mut message, 0, 0, 0) };
        if received <= 0 {
            if received == 0 {
                unsafe {
                    PostQuitMessage(message.wParam as i32);
                }
            }
            break;
        }
        if unsafe { IsDialogMessageW(window, &message) } == 0 {
            unsafe {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
    dialog.cancelled.store(true, Ordering::SeqCst);
    shared.editor_active.store(previous, Ordering::SeqCst);
    unsafe {
        KillTimer(window, 1);
        SetWindowLongPtrW(window, GWLP_USERDATA, 0);
        DestroyWindow(window);
        if IsWindow(owner) != 0 {
            EnableWindow(owner, 1);
            SetForegroundWindow(owner);
            if IsWindow(focus) != 0 {
                SetFocus(focus);
            }
        }
    }
    WINDOW.with(|current| current.set(0));
    Ok(())
}

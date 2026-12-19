//! Main-thread native presentation. Capture and output remain in the input runtime.
use crate::{
    input::Runtime,
    lifecycle::{PauseReason, WorkspaceObservations},
    native,
};
use std::cell::{Cell, OnceCell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use typing_core::{Message, msg};
use typing_host::Lifecycle;

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAlert, NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate,
    NSApplicationTerminateReply, NSAutoresizingMaskOptions, NSBackingStoreType, NSColor, NSFont,
    NSMenu, NSMenuItem, NSScrollView, NSTextView, NSWindow, NSWindowDelegate, NSWindowStyleMask,
};
use objc2_foundation::{
    NSFileManager, NSNotification, NSObject, NSObjectProtocol, NSPoint, NSRect, NSRunLoop,
    NSRunLoopCommonModes, NSSearchPathDirectory, NSSearchPathDomainMask, NSSize, NSString, NSTimer,
    ns_string,
};

const GAP: f64 = 10.0;
fn introduction() -> Message {
    msg!(
        "mac.help.introduction",
        "TypingVE lets you move the caret quickly with Vim and Emacs style controls and perform convenient actions through custom key mappings wherever you type.\n\nFor example, with the Mac Navigation profile:\n    • Vim style: Tap “Caps Lock” to enter command mode, then press “I / J / K / L” to move up / left / down / right.\n    • Emacs style: Hold “Caps Lock” and press “I / J / K / L” to move up / left / down / right directly.\n    • Key mapping: In command mode, “C” → “Command+C” does copy operation. “Caps Lock+H” → “Option+Left” moves cursor to the beginning of a word."
    )
}

#[derive(Default)]
struct AppDelegateIvars {
    window: OnceCell<Retained<NSWindow>>,
    text: OnceCell<Retained<NSTextView>>,
    text_size: Cell<f64>,
    runtime: OnceCell<Rc<Runtime>>,
    profiles: OnceCell<Retained<crate::profile_ui::ProfileUi>>,
    help: OnceCell<Retained<crate::help_ui::HelpUi>>,
    status: OnceCell<Retained<NSMenuItem>>,
    timer: RefCell<Option<Retained<NSTimer>>>,
    presentation: OnceCell<native::RunLoopSource>,
    menu_bar: OnceCell<Retained<crate::status_ui::StatusUi>>,
    terminating: Cell<bool>,
    workspace_observations: RefCell<Option<WorkspaceObservations>>,
}

define_class!(
    // SAFETY: NSObject permits subclassing. All native objects remain on the main thread.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = AppDelegateIvars]
    struct AppDelegate;

    // SAFETY: NSObjectProtocol has no additional requirements.
    unsafe impl NSObjectProtocol for AppDelegate {}

    // SAFETY: Delegate signatures match the AppKit protocol; the delegate outlives app.run().
    unsafe impl NSApplicationDelegate for AppDelegate {
        #[unsafe(method(applicationDidFinishLaunching:))]
        fn did_finish_launching(&self, _notification: &NSNotification) {
            let mtm = self.mtm();
            let login=crate::startup::is_login_launch();
            let app = NSApplication::sharedApplication(mtm);
            install_menus(&app, self);
            let (window, text) = foundation_window(mtm);
            window.setDelegate(Some(ProtocolObject::from_ref(self)));
            self.ivars().text_size.set(NSFont::systemFontSize());
            self.ivars().text.set(text).expect("text initialized once");
            let help=crate::help_ui::HelpUi::new(mtm,&window.contentView().unwrap());
            unsafe {let _:()=msg_send![&*window,setContentView:help.view()];}
            self.ivars().help.set(help).ok();
            if let Some(runtime)=self.ivars().runtime.get(){
                match data_directory().map_err(Message::from).and_then(|root|crate::profile_ui::ProfileUi::new(mtm,root,runtime.clone(), &window.contentView().unwrap())) {
                    Ok(editor)=>{unsafe {let _:()=msg_send![&*window,setContentView:editor.view()];}let prefs=editor.preferences();window.setContentSize(NSSize::new(prefs.width,prefs.height)); fit_window(&window);editor.set_font(prefs.font);self.ivars().help.get().unwrap().set_font(prefs.font);self.ivars().text_size.set(prefs.font);self.ivars().profiles.set(editor).ok();},
                    Err(error)=>{let _=runtime.load_profile(None,&typing_core::Config::parse_explicit("").expect("empty settings are valid"));self.set_dock_visible(true);let alert=NSAlert::new(mtm);alert.setMessageText(&NSString::from_str(&crate::language::render(&error)));alert.runModal();}
                }
            }
            self.ivars().window.set(window).expect("window initialized once");
            if let Some(runtime)=self.ivars().runtime.get(){
                match crate::status_ui::StatusUi::new(mtm,runtime.clone(),self){
                    Ok(status)=>{self.ivars().menu_bar.set(status).ok();},
                    Err(error)=>{self.set_dock_visible(true);let alert=NSAlert::new(mtm);alert.setMessageText(&NSString::from_str(&crate::language::render(&error)));alert.runModal();}
                }
            }
            let weak = objc2::rc::Weak::new(self);
            let source = native::RunLoopSource::new(true, move || {
                if let Some(delegate) = weak.load() { delegate.present_input(); }
            });
            if let Some(runtime) = self.ivars().runtime.get() {
                runtime.observations().presentation_signal(Some(source.wake()));
            }
            self.ivars().presentation.set(source).ok();
            self.present_input();
            self.present_launch(login);
        }

        #[unsafe(method(applicationShouldHandleReopen:hasVisibleWindows:))]
        fn should_handle_reopen(&self, _app: &NSApplication, _visible: bool) -> bool {
            self.show_window();
            true
        }

        #[unsafe(method(applicationDidBecomeActive:))]
        fn became_active(&self,_notification:&NSNotification){
            if let Some(runtime)=self.ivars().runtime.get(){runtime.active(true);}
            if let Some(profiles)=self.ivars().profiles.get(){profiles.update_diagnostic_interest();}
        }
        #[unsafe(method(applicationDidResignActive:))]
        fn resigned_active(&self,_notification:&NSNotification){
            if let Some(runtime)=self.ivars().runtime.get(){runtime.active(false);}
        }
        #[unsafe(method(applicationWillTerminate:))]
        fn will_terminate(&self,_notification:&NSNotification){
            if let Some(help)=self.ivars().help.get(){help.dismiss();}
            if let Some(profiles)=self.ivars().profiles.get(){profiles.stop_cursor();}
            if let Some(status)=self.ivars().menu_bar.get(){status.remove();}
            if let Some(profiles)=self.ivars().profiles.get(){profiles.diagnostic_visibility(false);}
            self.ivars().workspace_observations.borrow_mut().take();
            if let Some(timer)=self.ivars().timer.borrow_mut().take(){timer.invalidate();}
            if let Some(runtime)=self.ivars().runtime.get(){runtime.observations().presentation_signal(None);}
            if let Some(source)=self.ivars().presentation.get(){source.invalidate();}
        }
        #[unsafe(method(applicationShouldTerminate:))]
        fn should_terminate(&self,_app:&NSApplication)->NSApplicationTerminateReply {
            let Some(runtime)=self.ivars().runtime.get() else{return NSApplicationTerminateReply::TerminateNow;};
            if !self.ivars().terminating.get() && self.ivars().profiles.get().is_some_and(|p|!p.allow_leave()){return NSApplicationTerminateReply::TerminateCancel;}
            self.save_preferences();
            if !self.ivars().terminating.replace(true){if let Some(help)=self.ivars().help.get(){help.dismiss();}runtime.request(Lifecycle::Quit);}
            NSApplicationTerminateReply::TerminateLater
        }
    }

    unsafe impl NSWindowDelegate for AppDelegate {
        #[unsafe(method(windowWillMiniaturize:))]
        fn miniaturizing(&self,_notification:&NSNotification){if let Some(profiles)=self.ivars().profiles.get(){profiles.diagnostic_visibility(false);}}
        #[unsafe(method(windowDidDeminiaturize:))]
        fn restored(&self,_notification:&NSNotification){if let Some(profiles)=self.ivars().profiles.get(){profiles.tick();profiles.poll_settings();}}
        #[unsafe(method(windowWillClose:))]
        fn window_closed(&self, _notification:&NSNotification) {
            if !self.ivars().terminating.get() { self.set_dock_visible(false); }
        }
        #[unsafe(method(windowShouldClose:))]
        fn close_window(&self,_window:&NSWindow)->objc2::runtime::Bool {
            if self.ivars().profiles.get().is_some_and(|p|!p.allow_leave()){return false.into();}
            self.save_preferences();if let Some(profiles)=self.ivars().profiles.get(){profiles.diagnostic_visibility(false);}true.into()
        }
    }
    impl AppDelegate {
        #[unsafe(method(languageChanged:))]
        fn language_changed(&self,_sender:Option<&NSObject>){if let Some(profiles)=self.ivars().profiles.get(){profiles.language_changed();}
            if let Some(status)=self.ivars().menu_bar.get(){status.refresh();}}
        #[unsafe(method(showAbout:))]
        fn show_about(&self,_sender:Option<&NSObject>){self.show_help();if let Some(help)=self.ivars().help.get(){help.open_about();}}
        #[unsafe(method(checkUpdates:))]
        fn check_updates(&self,_sender:Option<&NSObject>){self.show_help();if let Some(help)=self.ivars().help.get(){help.open_updates();}}
        #[unsafe(method(showUserGuide:))]
        fn show_guide(&self,_sender:Option<&NSObject>){self.show_help();if let Some(help)=self.ivars().help.get(){help.open_guide();}}
        #[unsafe(method(enableInput:))]
        fn enable_input(&self,_sender:Option<&NSObject>){
            if let Some(runtime)=self.ivars().runtime.get(){runtime.request(Lifecycle::Enable);}
        }
        #[unsafe(method(disableInput:))]
        fn disable_input(&self,_sender:Option<&NSObject>){
            if let Some(runtime)=self.ivars().runtime.get(){runtime.request(Lifecycle::Disable);}
        }
        #[unsafe(method(requestInputAccess:))]
        fn request_input_access(&self,_sender:Option<&NSObject>){native::request_access();}
        #[unsafe(method(refreshInput:))]
        fn refresh_input(&self,_sender:Option<&NSObject>){
            let Some(runtime)=self.ivars().runtime.get() else{return;};
            runtime.observe(PauseReason::SecureInput,native::secure_input_enabled(self.mtm()),false);
            if let Some(editor)=self.ivars().profiles.get(){editor.poll_settings();}
        }
        #[unsafe(method(showWindow:))]
        fn show_window_action(&self, _sender: Option<&NSObject>) {
            self.show_window();
        }

        #[unsafe(method(increaseTextSize:))]
        fn increase_text_size(&self, _sender: Option<&NSObject>) {
            self.set_text_size((self.ivars().text_size.get() + 2.0).min(48.0));
        }

        #[unsafe(method(decreaseTextSize:))]
        fn decrease_text_size(&self, _sender: Option<&NSObject>) {
            self.set_text_size((self.ivars().text_size.get() - 2.0).max(10.0));
        }

        #[unsafe(method(resetTextSize:))]
        fn reset_text_size(&self, _sender: Option<&NSObject>) {
            self.set_text_size(NSFont::systemFontSize());
        }
    }
);

impl AppDelegate {
    fn present_input(&self) {
        let Some(runtime) = self.ivars().runtime.get() else {
            return;
        };
        self.reconcile_runtime_resources();
        if let Some(editor) = self.ivars().profiles.get() {
            editor.tick();
            editor.poll_settings();
        }
        if let Some(status) = self.ivars().menu_bar.get() {
            status.refresh();
        }
        if let Some(status) = self.ivars().status.get() {
            crate::language::bind(
                status,
                crate::language::Field::Title,
                runtime.status_message(),
            );
        }
        if self.ivars().terminating.get()
            && let Some(result) = runtime.quit_result()
        {
            self.ivars().terminating.set(false);
            if let Some(error) = result {
                let alert = NSAlert::new(self.mtm());
                alert.setMessageText(&NSString::from_str(&crate::language::render(&msg!(
                    "mac.quit.release",
                    "Keyboard cleanup could not be completed"
                ))));
                alert.setInformativeText(&NSString::from_str(&crate::language::render(&msg!(
                    "mac.quit.warning",
                    "{error}\n\nA simulated key or keyboard registration may remain active. Acknowledge this warning to quit.",
                    error = error
                ))));
                alert.addButtonWithTitle(&NSString::from_str(&crate::language::render(&msg!(
                    "mac.quit.acknowledge",
                    "Acknowledge and Quit"
                ))));
                alert.runModal();
            }
            runtime.acknowledge_exit();
            if let Some(timer) = self.ivars().timer.borrow_mut().take() {
                timer.invalidate();
            }
            NSApplication::sharedApplication(self.mtm()).replyToApplicationShouldTerminate(true);
        }
    }

    fn present_launch(&self, login: bool) {
        if login {
            self.set_dock_visible(false);
        } else {
            self.show_window();
        }
        // Profile initialization has finished; runtime readiness still owns admission.
        if let Some(runtime) = self.ivars().runtime.get() {
            runtime.request(Lifecycle::Enable);
        }
    }
    fn show_help(&self) {
        self.show_window();
        if let Some(profiles) = self.ivars().profiles.get() {
            unsafe {
                let _: () =
                    msg_send![profiles.view(),selectTabViewItemWithIdentifier:ns_string!("help")];
            }
            profiles.update_diagnostic_interest();
        }
    }
    fn save_preferences(&self) {
        if let (Some(window), Some(editor)) =
            (self.ivars().window.get(), self.ivars().profiles.get())
            && !window.isMiniaturized()
            && !window.isZoomed()
        {
            let size = window.contentView().unwrap().frame().size;
            editor.save_preferences(size.width, size.height, self.ivars().text_size.get());
        }
    }
    fn install_observations(&self) {
        if let Some(runtime) = self.ivars().runtime.get() {
            runtime.manage_shell();
        }
    }
    fn reconcile_runtime_resources(&self) {
        let Some(runtime) = self.ivars().runtime.get() else {
            return;
        };
        let wanted = runtime.resources_wanted();
        if wanted && self.ivars().workspace_observations.borrow().is_none() {
            *self.ivars().workspace_observations.borrow_mut() =
                Some(WorkspaceObservations::new(runtime.observations()));
            runtime.observe(PauseReason::Sleep, false, false);
            runtime.observe(PauseReason::Session, !native::session_active(), false);
            runtime.observe(
                PauseReason::SecureInput,
                native::secure_input_enabled(self.mtm()),
                false,
            );
            let timer = unsafe {
                NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(
                    0.2,
                    self,
                    sel!(refreshInput:),
                    None,
                    true,
                )
            };
            unsafe {
                NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes);
            }
            *self.ivars().timer.borrow_mut() = Some(timer);
        } else if !wanted {
            self.ivars().workspace_observations.borrow_mut().take();
            if let Some(timer) = self.ivars().timer.borrow_mut().take() {
                timer.invalidate();
            }
        }
        let result = self
            .ivars()
            .profiles
            .get()
            .map(|editor| editor.runtime_resources(wanted))
            .unwrap_or(Ok(()));
        runtime.shell_ready(wanted, result.err());
    }
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(AppDelegateIvars::default());
        // SAFETY: NSObject's init takes no arguments and initializes this subclass.
        unsafe { msg_send![super(this), init] }
    }

    fn set_dock_visible(&self, visible: bool) {
        let policy = if visible {
            NSApplicationActivationPolicy::Regular
        } else {
            NSApplicationActivationPolicy::Accessory
        };
        let app = NSApplication::sharedApplication(self.mtm());
        if app.activationPolicy() != policy && !app.setActivationPolicy(policy) {
            eprintln!("TypingVE: could not update Dock visibility");
        }
    }
    fn show_window(&self) {
        if let Some(window) = self.ivars().window.get() {
            self.set_dock_visible(true);
            window.deminiaturize(None);
            window.makeKeyAndOrderFront(None);
            NSApplication::sharedApplication(self.mtm()).activate();
            if let Some(profiles) = self.ivars().profiles.get() {
                profiles.tick();
                profiles.poll_settings();
            }
        }
    }

    fn set_text_size(&self, size: f64) {
        if let Some(help) = self.ivars().help.get() {
            help.set_font(size);
        }
        if let Some(editor) = self.ivars().profiles.get() {
            editor.set_font(size);
        }
        if let Some(text) = self.ivars().text.get() {
            self.ivars().text_size.set(size);
            text.setFont(Some(&NSFont::systemFontOfSize(size)));
        }
    }
}

fn install_menus(app: &NSApplication, delegate: &AppDelegate) {
    let mtm = delegate.mtm();
    let bar = NSMenu::new(mtm);
    for (index, (caption, items)) in [
        (
            msg!("mac.ui.typingve", "TypingVE"),
            vec![
                (
                    msg!("mac.help.about_title", "About TypingVE"),
                    sel!(showAbout:),
                    "",
                    true,
                ),
                (
                    msg!("updates.action", "Check for Updates…"),
                    sel!(checkUpdates:),
                    "",
                    true,
                ),
                (
                    msg!("mac.ui.quit_typingve", "Quit TypingVE"),
                    sel!(terminate:),
                    "q",
                    false,
                ),
            ],
        ),
        (
            msg!("mac.ui.edit", "Edit"),
            vec![
                (msg!("mac.ui.undo", "Undo"), sel!(undo:), "z", false),
                (msg!("mac.ui.redo", "Redo"), sel!(redo:), "Z", false),
                (msg!("mac.ui.cut", "Cut"), sel!(cut:), "x", false),
                (msg!("mac.ui.copy", "Copy"), sel!(copy:), "c", false),
                (msg!("mac.ui.paste", "Paste"), sel!(paste:), "v", false),
                (
                    msg!("mac.ui.select_all", "Select All"),
                    sel!(selectAll:),
                    "a",
                    false,
                ),
            ],
        ),
        (
            msg!("mac.ui.view", "View"),
            vec![
                (
                    msg!("mac.ui.increase_text_size", "Increase Text Size"),
                    sel!(increaseTextSize:),
                    "+",
                    true,
                ),
                (
                    msg!("mac.ui.decrease_text_size", "Decrease Text Size"),
                    sel!(decreaseTextSize:),
                    "-",
                    true,
                ),
                (
                    msg!("mac.ui.actual_text_size", "Actual Text Size"),
                    sel!(resetTextSize:),
                    "0",
                    true,
                ),
            ],
        ),
        (
            msg!("mac.ui.keyboard", "Keyboard"),
            vec![
                (
                    msg!("mac.ui.enable", "Enable"),
                    sel!(enableInput:),
                    "",
                    true,
                ),
                (
                    msg!("mac.ui.disable", "Disable"),
                    sel!(disableInput:),
                    "",
                    true,
                ),
                (
                    msg!(
                        "mac.ui.request_input_access_dialog",
                        "Request Input Access…"
                    ),
                    sel!(requestInputAccess:),
                    "",
                    true,
                ),
            ],
        ),
        (
            msg!("mac.ui.window", "Window"),
            vec![
                (
                    msg!("mac.ui.show_window", "Show Window"),
                    sel!(showWindow:),
                    "1",
                    true,
                ),
                (
                    msg!("mac.ui.minimize", "Minimize"),
                    sel!(performMiniaturize:),
                    "m",
                    false,
                ),
                (
                    msg!("mac.ui.close", "Close"),
                    sel!(performClose:),
                    "w",
                    false,
                ),
            ],
        ),
        (
            msg!("mac.ui.help", "Help"),
            vec![
                (
                    msg!("mac.help.open_guide", "Open User Guide…"),
                    sel!(showUserGuide:),
                    "",
                    true,
                ),
                (
                    msg!("updates.action", "Check for Updates…"),
                    sel!(checkUpdates:),
                    "",
                    true,
                ),
            ],
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let root = NSMenuItem::new(mtm);
        crate::language::bind(&root, crate::language::Field::Title, caption.clone());
        let menu = NSMenu::initWithTitle(
            NSMenu::alloc(mtm),
            &NSString::from_str(&crate::language::render(&caption)),
        );
        crate::language::bind(&menu, crate::language::Field::Title, caption);
        if index == 3 {
            menu.setAutoenablesItems(false);
            let status = NSMenuItem::new(mtm);
            crate::language::bind(
                &status,
                crate::language::Field::Title,
                msg!("mac.keyboard.disabled", "Keyboard: Disabled"),
            );
            status.setEnabled(false);
            menu.addItem(&status);
            menu.addItem(&NSMenuItem::separatorItem(mtm));
            assert!(delegate.ivars().status.set(status).is_ok());
        }
        for (title, action, shortcut, direct) in items {
            // SAFETY: Actions use AppKit's standard sender signature and known targets.
            let item = unsafe {
                NSMenuItem::initWithTitle_action_keyEquivalent(
                    NSMenuItem::alloc(mtm),
                    &NSString::from_str(&crate::language::render(&title)),
                    Some(action),
                    &NSString::from_str(shortcut),
                )
            };
            crate::language::bind(&item, crate::language::Field::Title, title);
            if direct {
                // SAFETY: The main-thread delegate is retained for the application lifetime.
                unsafe { item.setTarget(Some(delegate)) };
            }
            menu.addItem(&item);
        }
        if index == 4 {
            app.setWindowsMenu(Some(&menu));
        }
        root.setSubmenu(Some(&menu));
        bar.addItem(&root);
    }
    app.setMainMenu(Some(&bar));
}

fn foundation_window(mtm: MainThreadMarker) -> (Retained<NSWindow>, Retained<NSTextView>) {
    let bounds = NSRect::new(NSPoint::ZERO, NSSize::new(640.0, 440.0));
    // SAFETY: The retained window is not released on close, and is accessed on the main thread.
    let window = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(mtm),
            bounds,
            NSWindowStyleMask::Titled
                | NSWindowStyleMask::Closable
                | NSWindowStyleMask::Miniaturizable
                | NSWindowStyleMask::Resizable,
            NSBackingStoreType::Buffered,
            false,
        )
    };
    // SAFETY: Ownership is retained by AppDelegate; closing must not release it a second time.
    unsafe { window.setReleasedWhenClosed(false) };
    window.setTitle(ns_string!("TypingVE"));
    window.setContentMinSize(NSSize::new(240.0, 160.0));
    window.center();

    let scroll = NSScrollView::initWithFrame(NSScrollView::alloc(mtm), bounds);
    scroll.setHasVerticalScroller(true);
    scroll.setAutohidesScrollers(true);
    scroll.setAutoresizingMask(
        NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
    );
    let text = NSTextView::initWithFrame(NSTextView::alloc(mtm), bounds);
    text.setEditable(false);
    text.setSelectable(true);
    text.setRichText(false);
    text.setFont(Some(&NSFont::systemFontOfSize(NSFont::systemFontSize())));
    text.setTextColor(Some(&NSColor::textColor()));
    text.setBackgroundColor(&NSColor::textBackgroundColor());
    crate::language::bind(&text, crate::language::Field::Text, introduction());
    text.setTextContainerInset(NSSize::new(GAP, GAP));
    text.setMinSize(NSSize::new(0.0, 0.0));
    text.setMaxSize(NSSize::new(f64::MAX, f64::MAX));
    text.setVerticallyResizable(true);
    text.setHorizontallyResizable(false);
    text.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable);
    // SAFETY: The text view owns its container, which is only accessed on this main thread.
    let container = unsafe { text.textContainer() }.expect("text view creates a text container");
    container.setWidthTracksTextView(true);
    container.setContainerSize(NSSize::new(bounds.size.width - GAP * 2.0, f64::MAX));
    scroll.setDocumentView(Some(&text));
    window.setContentView(Some(&scroll));
    window.makeFirstResponder(Some(&text));
    (window, text)
}

fn data_directory() -> Result<PathBuf, String> {
    let manager = NSFileManager::defaultManager();
    let locations = manager.URLsForDirectory_inDomains(
        NSSearchPathDirectory::ApplicationSupportDirectory,
        NSSearchPathDomainMask::UserDomainMask,
    );
    let url = locations
        .firstObject()
        .ok_or("Application Support is unavailable")?;
    let path = url
        .path()
        .ok_or("Application Support has no filesystem path")?;
    Ok(PathBuf::from(path.to_string()).join("TypingVE"))
}

pub fn run() -> Result<(), String> {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    if arguments.len() == 1 && arguments[0] == "--data-directory" {
        println!("{}", data_directory()?.display());
        return Ok(());
    }
    if !arguments.is_empty() {
        return Err("usage: typing-macos [--data-directory]".into());
    }
    let mtm = MainThreadMarker::new().ok_or("AppKit must run on the main thread")?;
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    let delegate = AppDelegate::new(mtm);
    crate::language::refresh_target(&delegate);
    let executable = std::env::current_exe().map_err(|error| error.to_string())?;
    let contents = executable
        .parent()
        .and_then(|p| p.parent())
        .ok_or("Cannot locate application bundle")?;
    let _failure_log = crate::failure_log::Logger::start(data_directory()?.join("diagnostics"))
        .map_err(|error| eprintln!("TypingVE Caps diagnostic initialization failed: {error}"))
        .ok();
    crate::language::initialize(&data_directory()?, &contents.join("Resources/languages"));
    assert!(
        delegate
            .ivars()
            .runtime
            .set(Rc::new(Runtime::new(
                contents.join("Frameworks/libinputsim.dylib")
            )))
            .is_ok()
    );
    // Configure acknowledgement before launch; each enabled runtime installs fresh observations.
    delegate.install_observations();
    app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    app.run();
    Ok(())
}

/// Exercise native ownership and rendered layout without Accessibility privileges.
#[cfg(test)]
#[allow(dead_code)] // Invoked by the custom main-thread harness, not the binary unit harness.
pub fn verify_shell() {
    use objc2_foundation::NSRange;

    let mtm = MainThreadMarker::new().expect("custom harness runs on the main thread");
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    let delegate = AppDelegate::new(mtm);
    let (window, text) = foundation_window(mtm);
    delegate.ivars().window.set(window.clone()).unwrap();
    window.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    delegate.ivars().text.set(text.clone()).unwrap();
    install_menus(&app, &delegate);
    assert!(!text.isEditable() && text.isSelectable());
    assert_eq!(text.string().to_string(), introduction().to_string());
    // SAFETY: Standard AppKit action, on the main thread with no sender to inspect.
    unsafe { text.selectAll(None) };
    assert_eq!(
        text.selectedRange().length,
        introduction().to_string().encode_utf16().count()
    );
    text.setSelectedRange(NSRange::new(0, 0));

    crate::startup::verify_launch_events();
    let runtime = Rc::new(Runtime::new("/nonexistent/inputsim-library".into()));
    // Hold input paused so launch-intent checks never install global capture.
    runtime.observe(crate::lifecycle::PauseReason::Session, true, false);
    assert!(delegate.ivars().runtime.set(runtime.clone()).is_ok());
    delegate.present_launch(true);
    assert!(!window.isVisible(), "login launch retains a hidden window");
    assert_eq!(
        app.activationPolicy(),
        NSApplicationActivationPolicy::Accessory
    );
    assert_eq!(
        runtime.observations().lock().session.target,
        Lifecycle::Enable
    );
    runtime.request(Lifecycle::Disable);
    delegate.present_launch(false);
    assert!(window.isVisible(), "ordinary launch shows the window");
    assert_eq!(
        app.activationPolicy(),
        NSApplicationActivationPolicy::Regular
    );
    assert_eq!(
        runtime.observations().lock().session.target,
        Lifecycle::Enable
    );
    runtime.request(Lifecycle::Disable);
    window.miniaturize(None);
    assert_eq!(
        app.activationPolicy(),
        NSApplicationActivationPolicy::Regular
    );
    delegate.show_window();
    window.performClose(None);
    assert!(!window.isVisible());
    assert_eq!(
        app.activationPolicy(),
        NSApplicationActivationPolicy::Accessory
    );
    delegate.show_window();
    assert_eq!(
        app.activationPolicy(),
        NSApplicationActivationPolicy::Regular
    );
    assert_eq!(
        runtime.observations().lock().session.target,
        Lifecycle::Disable
    );
    assert!(
        window.isVisible(),
        "the retained window must reopen after close"
    );

    let evidence = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/macos-ui-checks");
    std::fs::create_dir_all(&evidence).unwrap();
    for (name, width, height, font_size) in [
        ("normal", 640.0, 440.0, NSFont::systemFontSize()),
        ("narrow", 240.0, 160.0, NSFont::systemFontSize()),
        ("enlarged", 240.0, 160.0, 32.0),
    ] {
        window.setContentSize(NSSize::new(width, height));
        delegate.set_text_size(font_size);
        let view = window.contentView().unwrap();
        view.layoutSubtreeIfNeeded();
        // SAFETY: The native text system is owned and accessed solely by this main thread.
        let container = unsafe { text.textContainer() }.unwrap();
        let layout = unsafe { text.layoutManager() }.unwrap();
        layout.ensureLayoutForTextContainer(&container);
        let used = layout.usedRectForTextContainer(&container);
        assert!(
            used.size.width <= container.containerSize().width + 0.5,
            "{name}: wrapped text must fit horizontally"
        );
        assert!(
            text.frame().size.height >= used.size.height,
            "{name}: document must contain all laid-out text"
        );
        assert!(
            text.frame().size.width <= width + 0.5,
            "{name}: resizing must track viewport width"
        );
        assert_eq!(
            layout.glyphRangeForTextContainer(&container).length,
            layout.numberOfGlyphs(),
            "{name}: every glyph must remain laid out in the reading view"
        );
        text.scrollRangeToVisible(NSRange::new(0, 0));
        view.displayIfNeeded();
        let pdf = view.dataWithPDFInsideRect(view.bounds());
        std::fs::write(evidence.join(format!("{name}.pdf")), pdf.to_vec()).unwrap();
        if name == "enlarged" {
            text.scrollRangeToVisible(NSRange::new(text.string().len() - 1, 0));
            let visible = text.visibleRect();
            assert!(
                visible.origin.y > 0.0,
                "enlarged text must scroll to its end"
            );
            let pdf = view.dataWithPDFInsideRect(view.bounds());
            std::fs::write(evidence.join("enlarged-end.pdf"), pdf.to_vec()).unwrap();
        }
    }
    delegate.reset_text_size(sel!(resetTextSize:), None);
    assert_eq!(text.font().unwrap().pointSize(), NSFont::systemFontSize());
    window.close();
    assert!(data_directory().unwrap().ends_with("TypingVE"));
    runtime.request(Lifecycle::Quit);
    runtime.acknowledge_exit();
    println!("Native shell, close/reopen, selection, reflow, enlarged text and scrolling passed.");
    println!("Rendered evidence: {}", evidence.display());
}

fn fit_window(window: &NSWindow) {
    unsafe {
        let screen: Option<objc2::rc::Retained<objc2::runtime::AnyObject>> =
            msg_send![window, screen];
        if let Some(screen) = screen {
            let available: NSRect = msg_send![&*screen, visibleFrame];
            let mut frame = window.frame();
            frame.size.width = frame.size.width.min(available.size.width);
            frame.size.height = frame.size.height.min(available.size.height);
            frame.origin.x = frame
                .origin
                .x
                .max(available.origin.x)
                .min(available.origin.x + available.size.width - frame.size.width);
            frame.origin.y = frame
                .origin
                .y
                .max(available.origin.y)
                .min(available.origin.y + available.size.height - frame.size.height);
            window.setFrame_display(frame, true);
        }
    }
}

#[cfg(test)]
#[allow(dead_code)]
pub fn verify_language_menus() {
    let main = MainThreadMarker::new().unwrap();
    let app = NSApplication::sharedApplication(main);
    let delegate = AppDelegate::new(main);
    install_menus(&app, &delegate);
    let bar = app.mainMenu().unwrap();
    let item = bar.itemAtIndex(3).unwrap();
    let menu = item.submenu().unwrap();
    crate::language::select("zh-CN").unwrap();
    assert_eq!(
        bar.itemAtIndex(0)
            .unwrap()
            .submenu()
            .unwrap()
            .itemAtIndex(0)
            .unwrap()
            .title()
            .to_string(),
        "关于 TypingVE"
    );
    assert_eq!(
        bar.itemAtIndex(5)
            .unwrap()
            .submenu()
            .unwrap()
            .itemAtIndex(0)
            .unwrap()
            .title()
            .to_string(),
        "打开用户指南…"
    );
    for menu_index in [0, 5] {
        let action = bar
            .itemAtIndex(menu_index)
            .unwrap()
            .submenu()
            .unwrap()
            .itemAtIndex(1)
            .unwrap();
        assert_eq!(action.title().to_string(), "检查更新…");
        assert_eq!(action.action(), Some(sel!(checkUpdates:)));
    }
    assert_eq!(item.title().to_string(), "键盘");
    assert_eq!(menu.title().to_string(), "键盘");
    assert_eq!(menu.itemAtIndex(2).unwrap().title().to_string(), "启用");
    assert_eq!(
        menu.itemAtIndex(0).unwrap().title().to_string(),
        "键盘：已禁用"
    );
    crate::language::select("en").unwrap();
    assert_eq!(
        bar.itemAtIndex(0)
            .unwrap()
            .submenu()
            .unwrap()
            .itemAtIndex(0)
            .unwrap()
            .title()
            .to_string(),
        "About TypingVE"
    );
    assert_eq!(
        bar.itemAtIndex(5)
            .unwrap()
            .submenu()
            .unwrap()
            .itemAtIndex(0)
            .unwrap()
            .title()
            .to_string(),
        "Open User Guide…"
    );
    for menu_index in [0, 5] {
        let action = bar
            .itemAtIndex(menu_index)
            .unwrap()
            .submenu()
            .unwrap()
            .itemAtIndex(1)
            .unwrap();
        assert_eq!(action.title().to_string(), "Check for Updates…");
        assert_eq!(action.action(), Some(sel!(checkUpdates:)));
    }
    assert_eq!(item.title().to_string(), "Keyboard");
    assert_eq!(menu.title().to_string(), "Keyboard");
    assert_eq!(menu.itemAtIndex(2).unwrap().title().to_string(), "Enable");
    assert!(std::ptr::eq(&*item, &*bar.itemAtIndex(3).unwrap()));
    println!(
        "Native menu item/submenu titles and initial keyboard status refresh both directions without replacing menus."
    );
}

#[cfg(test)]
#[allow(dead_code)]
pub fn verify_page_restore() {
    use objc2::runtime::AnyObject;
    fn contains_value(view: &AnyObject, expected: &str) -> bool {
        unsafe {
            if msg_send![view,respondsToSelector:sel!(stringValue)] {
                let value: Retained<NSString> = msg_send![view, stringValue];
                if value.to_string() == expected {
                    return true;
                }
            }
            let children: Retained<AnyObject> = msg_send![view, subviews];
            let count: usize = msg_send![&*children, count];
            for i in 0..count {
                let child: Retained<AnyObject> = msg_send![&*children,objectAtIndex:i];
                if contains_value(&child, expected) {
                    return true;
                }
            }
        }
        false
    }
    let main = MainThreadMarker::new().unwrap();
    let runtime = Rc::new(Runtime::new("/nonexistent".into()));
    runtime.active(true);
    let delegate = AppDelegate::new(main);
    let (window, _) = foundation_window(main);
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../target/macos-performance-review-20261219/ui-{}",
        std::process::id()
    ));
    let help = crate::profile_controls::label("Help");
    let profiles = crate::profile_ui::ProfileUi::new(main, root, runtime.clone(), &help).unwrap();
    unsafe {
        let _: () = msg_send![&*window,setContentView:profiles.view()];
        let _: () = msg_send![profiles.view(),selectTabViewItemWithIdentifier:ns_string!("events")];
    }
    delegate.ivars().window.set(window.clone()).unwrap();
    delegate.ivars().profiles.set(profiles.clone()).ok();
    delegate.ivars().runtime.set(runtime.clone()).ok();
    window.orderFront(None);
    profiles.tick();
    let generation = runtime.observations().lock().generation;
    let before = crate::language::render(&runtime.status_message());
    assert!(contains_value(profiles.view(), &before));
    window.orderOut(None);
    runtime.observations().lock().error = Some("Lifecycle changed while minimized".into());
    profiles.tick();
    let expected = crate::language::render(&runtime.status_message());
    assert!(
        !contains_value(profiles.view(), &expected),
        "hidden page defers rendering"
    );
    window.orderFront(None);
    let notification = unsafe {
        NSNotification::notificationWithName_object(
            &NSString::from_str("NSWindowDidDeminiaturizeNotification"),
            Some(&window),
        )
    };
    unsafe {
        let _: () = msg_send![&*delegate,windowDidDeminiaturize:&*notification];
    }
    assert!(
        contains_value(profiles.view(), &expected),
        "restored diagnostics must show current lifecycle status without another input event"
    );
    runtime.active(false);
    runtime.observations().lock().error =
        Some("Visible failure while another app is active".into());
    profiles.tick();
    let expected = crate::language::render(&runtime.status_message());
    assert!(
        contains_value(profiles.view(), &expected),
        "visible diagnostics status must refresh even when background event collection is forbidden"
    );
    assert!(!runtime.observations().diagnostic_interest());
    assert_eq!(
        runtime.observations().lock().generation,
        generation,
        "presentation refresh must not restart capture"
    );
    window.orderOut(None);
    println!(
        "Native restored and inactive-visible diagnostics refresh status without changing capture or background collection."
    );
}

#[cfg(test)]
#[allow(dead_code)]
pub fn verify_runtime_restart() {
    let main = MainThreadMarker::new().unwrap();
    let app = NSApplication::sharedApplication(main);
    let delegate = AppDelegate::new(main);
    let (window, _) = foundation_window(main);
    let runtime = Rc::new(Runtime::new(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../target/macos-dev/TypingVE.app/Contents/Frameworks/libinputsim.dylib"),
    ));
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../target/macos-full-restart/native-{}",
        std::process::id()
    ));
    let help = crate::profile_controls::label("Help");
    let profiles = crate::profile_ui::ProfileUi::new(main, root, runtime.clone(), &help).unwrap();
    unsafe {
        let _: () = msg_send![&*window, setContentView:profiles.view()];
    }
    delegate.ivars().window.set(window.clone()).unwrap();
    delegate.ivars().profiles.set(profiles.clone()).ok();
    delegate.ivars().runtime.set(runtime.clone()).ok();
    delegate.install_observations();
    let chord = "Command+Control+Shift+D9".parse().unwrap();
    profiles.fixture_shortcut(chord);
    assert!(profiles.native_stopped());
    let mut competitor = crate::global_shortcut::Controller::new(runtime.clone());
    let weak = objc2::rc::Weak::new(&*delegate);
    let source = native::RunLoopSource::new(true, move || {
        if let Some(delegate) = weak.load() {
            delegate.present_input();
        }
    });
    runtime
        .observations()
        .presentation_signal(Some(source.wake()));
    let pump_until = |predicate: &dyn Fn() -> bool| {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(6);
        while !predicate() {
            assert!(
                std::time::Instant::now() < until,
                "native lifecycle stalled: {}",
                runtime.status()
            );
            unsafe {
                native::CFRunLoopRunInMode(native::kCFRunLoopDefaultMode, 0.01, false);
            }
        }
    };
    for _ in 0..3 {
        runtime.request(Lifecycle::Enable);
        pump_until(&|| runtime.resources_wanted() && delegate.ivars().timer.borrow().is_some());
        let timer = delegate.ivars().timer.borrow().as_ref().unwrap().clone();
        assert!(
            competitor.load(Some(chord)).is_err(),
            "active runtime owns its shortcut"
        );
        pump_until(&|| {
            let state = runtime.observations();
            let state = state.lock();
            state.session.admission || state.error.is_some() || state.session.paused
        });
        assert!(delegate.ivars().workspace_observations.borrow().is_some());
        runtime.request(Lifecycle::Disable);
        pump_until(&|| runtime.status() == "Keyboard: Disabled");
        assert!(!timer.isValid());
        assert!(delegate.ivars().timer.borrow().is_none());
        assert!(delegate.ivars().workspace_observations.borrow().is_none());
        assert!(profiles.native_stopped());
        competitor.load(Some(chord)).unwrap();
        competitor.stop();
        assert!(!runtime.observations().lock().runtime_live);
        // Workspace notifications after Disable have no registered observer to mutate state.
        let generation = runtime.observations().lock().generation;
        unsafe {
            objc2_app_kit::NSWorkspace::sharedWorkspace()
                .notificationCenter()
                .postNotificationName_object(objc2_app_kit::NSWorkspaceWillSleepNotification, None);
        }
        assert_eq!(runtime.observations().lock().generation, generation);
    }
    runtime.request(Lifecycle::Enable);
    pump_until(&|| delegate.ivars().timer.borrow().is_some());
    let preceding = delegate.ivars().timer.borrow().as_ref().unwrap().clone();
    runtime.request(Lifecycle::Enable);
    pump_until(&|| !preceding.isValid() && delegate.ivars().timer.borrow().is_some());
    runtime.request(Lifecycle::Quit);
    pump_until(&|| runtime.quit_result().is_some());
    delegate.present_input();
    assert!(delegate.ivars().workspace_observations.borrow().is_none());
    assert!(delegate.ivars().timer.borrow().is_none() && profiles.native_stopped());
    runtime.acknowledge_exit();
    runtime.observations().presentation_signal(None);
    window.orderOut(None);
    let _ = app;
    println!(
        "Native full Disable/fresh Enable passed: three cycles, joined input workers, removed workspace/shortcut/cursor registrations, invalidated timers, ignored stale notifications, repeated Enable and Quit."
    );
}

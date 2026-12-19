//! Native menu bar presentation. Session remains the enablement/mode authority.
use crate::{input::Runtime, profile_controls::*};
use objc2::rc::{Allocated, Retained};
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadOnly, define_class, sel};
use objc2_app_kit::{NSMenu, NSMenuDelegate};
use objc2_foundation::{NSData, NSObject, NSObjectProtocol, NSSize};
use std::{
    cell::{Cell, OnceCell, RefCell},
    rc::Rc,
};
use typing_core::{Message, msg};
use typing_host::Lifecycle;
#[derive(Default)]
pub struct StatusState {
    runtime: OnceCell<Rc<Runtime>>,
    item: OnceCell<Obj>,
    menu: OnceCell<Obj>,
    toggle: OnceCell<Obj>,
    status: OnceCell<Obj>,
    actions: RefCell<Vec<Obj>>,
    icons: OnceCell<Vec<Obj>>,
    icon: Cell<Option<usize>>,
    removed: Cell<bool>,
}
define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind=MainThreadOnly]
    #[ivars=StatusState]
    pub struct StatusUi;
    unsafe impl NSObjectProtocol for StatusUi {}
    unsafe impl NSMenuDelegate for StatusUi {
        #[unsafe(method(menuWillOpen:))]
        fn will_open(&self, _menu:&NSMenu) { self.runtime().menu_tracking(true); self.refresh(); }
        #[unsafe(method(menuDidClose:))]
        fn did_close(&self, _menu:&NSMenu) { self.runtime().menu_tracking(false); self.refresh(); }
    }
    impl StatusUi {
        #[unsafe(method(toggleInput:))]
        fn toggle(&self, _sender:&AnyObject) { self.runtime().tray_toggle(); self.refresh(); }
    }
);
impl StatusUi {
    fn runtime(&self) -> &Runtime {
        self.ivars().runtime.get().unwrap()
    }
    pub fn new(
        main: objc2::MainThreadMarker,
        runtime: Rc<Runtime>,
        window_target: &AnyObject,
    ) -> Result<Retained<Self>, Message> {
        let this = Self::alloc(main).set_ivars(StatusState::default());
        let this: Retained<Self> = send![super(this), init];
        this.ivars().runtime.set(runtime).ok();
        let mut icons = Vec::new();
        for bytes in [
            include_bytes!("../../typing-windows/res/icon1.ico").as_slice(),
            include_bytes!("../../typing-windows/res/icon2.ico").as_slice(),
            include_bytes!("../../typing-windows/res/icon3.ico").as_slice(),
        ] {
            let data = NSData::with_bytes(bytes);
            let alloc: Allocated<AnyObject> = send![objc2::class!(NSImage), alloc];
            let image: Option<Obj> = send![alloc,initWithData:&*data];
            let image = image.ok_or_else(|| {
                msg!(
                    "mac.desktop.artwork",
                    "Cannot decode bundled menu bar artwork"
                )
            })?;
            let _: () = send![&*image,setSize:NSSize::new(16.,16.)];
            let _: () = send![&*image,setTemplate:false];
            icons.push(image);
        }
        this.ivars().icons.set(icons).ok();
        let menu = new("NSMenu");
        let _: () = send![&*menu,setAutoenablesItems:false];
        let _: () = send![&*menu,setDelegate:&*this];
        let make = |message: Message, target: Option<&AnyObject>, action| {
            let alloc: Allocated<AnyObject> = send![objc2::class!(NSMenuItem), alloc];
            let item: Obj = send![alloc,initWithTitle:&*text(&crate::language::render(&message)),action:action,keyEquivalent:&*text("")];
            let _: () = send![&*item,setTarget:target];
            let _: () = send![&*menu,addItem:&*item];
            message_title(&item, message);
            this.ivars().actions.borrow_mut().push(item.clone());
            item
        };
        make(
            msg!("mac.ui.show_window", "Show Window"),
            Some(window_target),
            sel!(showWindow:),
        );
        this.ivars()
            .toggle
            .set(make(
                msg!("mac.ui.enable", "Enable"),
                Some(&this),
                sel!(toggleInput:),
            ))
            .ok();
        let alloc: Allocated<AnyObject> = send![objc2::class!(NSMenuItem), alloc];
        let status: Obj = send![alloc,initWithTitle:&*text("Keyboard: Disabled"),action:None::<objc2::runtime::Sel>,keyEquivalent:&*text("")];
        let _: () = send![&*status,setEnabled:false];
        let _: () = send![&*menu,addItem:&*status];
        this.ivars().status.set(status).ok();
        let separator: Obj = send![objc2::class!(NSMenuItem), separatorItem];
        let _: () = send![&*menu,addItem:&*separator];
        make(
            msg!("mac.ui.quit_typingve", "Quit TypingVE"),
            None,
            sel!(terminate:),
        );
        let bar: Obj = send![objc2::class!(NSStatusBar), systemStatusBar];
        let item: Obj = send![&*bar,statusItemWithLength:-2f64];
        let _: () = send![&*item,setMenu:&*menu];
        this.ivars().menu.set(menu).ok();
        this.ivars().item.set(item).ok();
        this.refresh();
        Ok(this)
    }
    pub fn refresh(&self) {
        if self.ivars().removed.get() {
            return;
        }
        let shared = self.runtime().observations();
        let state = shared.lock();
        let icon = state.session.icon_state();
        let next = state.tray_target();
        let quitting = state.session.target == Lifecycle::Quit;
        drop(state);
        message_title(
            self.ivars().toggle.get().unwrap(),
            if next == Lifecycle::Disable {
                msg!("mac.ui.disable", "Disable")
            } else {
                msg!("mac.ui.enable", "Enable")
            },
        );
        for item in self.ivars().actions.borrow().iter() {
            let _: () = send![&**item,setEnabled:!quitting];
        }
        let status = self.runtime().status_message();
        message_title(self.ivars().status.get().unwrap(), status.clone());
        let button: Obj = send![&**self.ivars().item.get().unwrap(), button];
        if self.ivars().icon.replace(Some(icon)) != Some(icon) {
            let _: () = send![&*button,setImage:&*self.ivars().icons.get().unwrap()[icon]];
        }
        let label = msg!("mac.desktop.status", "TypingVE — {status}", status = status);
        crate::language::bind(&button, crate::language::Field::Tip, label.clone());
        crate::language::bind(&button, crate::language::Field::Accessibility, label);
    }
    pub fn remove(&self) {
        self.runtime().menu_tracking(false);
        if !self.ivars().removed.replace(true) {
            let bar: Obj = send![objc2::class!(NSStatusBar), systemStatusBar];
            let _: () = send![&*bar,removeStatusItem:&**self.ivars().item.get().unwrap()];
            let _: () = send![&**self.ivars().menu.get().unwrap(),setDelegate:None::<&AnyObject>];
        }
    }
}

#[cfg(test)]
#[allow(dead_code)]
pub fn verify() {
    let main = objc2::MainThreadMarker::new().unwrap();
    let runtime = Rc::new(Runtime::new("/nonexistent".into()));
    let target = new("NSObject");
    let ui = StatusUi::new(main, runtime.clone(), &target).unwrap();
    assert_eq!(ui.ivars().icon.get(), Some(0));
    let title: Retained<objc2_foundation::NSString> =
        send![&**ui.ivars().toggle.get().unwrap(), title];
    assert_eq!(title.to_string(), "Enable");
    {
        let shared = runtime.observations();
        let mut s = shared.lock();
        s.session.core.restart([]).unwrap();
        s.session.admission = true;
        s.session.target = Lifecycle::Enable;
    }
    ui.refresh();
    assert_eq!(ui.ivars().icon.get(), Some(1));
    {
        let shared = runtime.observations();
        let mut s = shared.lock();
        for direction in [typing_core::Direction::Down, typing_core::Direction::Up] {
            s.session.input(
                typing_core::KeyEvent {
                    key: typing_core::Key::LEFT_ALT,
                    direction,
                },
                std::time::Duration::ZERO,
            );
        }
    }
    ui.refresh();
    assert_eq!(ui.ivars().icon.get(), Some(2));
    let menu = ui.ivars().menu.get().unwrap();
    let _: () = send![&*ui,menuWillOpen:&**menu];
    runtime.active(false);
    assert!(runtime.observations().self_active());
    let _: () = send![&*ui,menuDidClose:&**menu];
    assert!(!runtime.observations().self_active());
    runtime.observe(crate::lifecycle::PauseReason::Sleep, true, false);
    ui.refresh();
    assert_eq!(ui.ivars().icon.get(), Some(0));
    let title: Retained<objc2_foundation::NSString> =
        send![&**ui.ivars().toggle.get().unwrap(), title];
    assert_eq!(title.to_string(), "Disable");
    let status: Retained<objc2_foundation::NSString> =
        send![&**ui.ivars().status.get().unwrap(), title];
    assert!(status.to_string().contains("Paused"));
    runtime.observations().fail("Test capture failure");
    ui.refresh();
    assert_eq!(ui.ivars().icon.get(), Some(0));
    let title: Retained<objc2_foundation::NSString> =
        send![&**ui.ivars().toggle.get().unwrap(), title];
    assert_eq!(title.to_string(), "Enable", "failure must offer a retry");
    let shared = runtime.observations();
    let generation = shared.lock().generation;
    let _: () = send![&*ui,toggleInput:&*target];
    {
        let state = shared.lock();
        assert_eq!(state.session.target, Lifecycle::Enable);
        assert!(!state.session.failed);
        assert!(state.generation > generation);
    }
    runtime
        .observations()
        .fail(msg!("mac.caps.control", "Injected transient Caps failure"));
    ui.refresh();
    let title: Retained<objc2_foundation::NSString> =
        send![&**ui.ivars().toggle.get().unwrap(), title];
    assert_eq!(title.to_string(), "Disable");
    let status: Retained<objc2_foundation::NSString> =
        send![&**ui.ivars().status.get().unwrap(), title];
    assert!(status.to_string().contains("Recovering keyboard access"));
    ui.remove();
    ui.remove();
    runtime.request(Lifecycle::Quit);
    runtime.acknowledge_exit();
    println!(
        "Native menu bar artwork, actual states, target labels, interaction ownership and removal passed."
    );
}

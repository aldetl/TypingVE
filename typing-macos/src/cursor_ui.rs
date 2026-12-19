//! Main-thread, noninteractive vector feedback; no capture/output or configuration authority.
use crate::{
    cursor_feedback::{Rect, Style, bounds},
    input::Runtime,
    profile_controls::*,
};
use objc2::{
    DefinedClass, MainThreadOnly, define_class,
    rc::{Retained, Weak},
    runtime::AnyObject,
    sel,
};
use objc2_app_kit::{NSPanel, NSView};
use objc2_foundation::{
    NSNotification, NSNotificationCenter, NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize,
    NSString, NSTimer,
};
use std::{
    cell::{Cell, OnceCell, RefCell},
    rc::Rc,
};
#[derive(Default)]
pub struct SurfaceState {
    style: Cell<Option<Style>>,
}
define_class!(
 #[unsafe(super(NSView))] #[thread_kind=MainThreadOnly] #[ivars=SurfaceState]
 pub struct CircleView;
 unsafe impl NSObjectProtocol for CircleView {}
 impl CircleView {
  #[unsafe(method(isOpaque))] fn opaque(&self)->bool{false}
  #[unsafe(method(isAccessibilityElement))] fn accessible(&self)->bool{false}
  #[unsafe(method(drawRect:))]
  fn draw(&self, _dirty: NSRect) {
      if let Some(style) = self.ivars().style.get() {
          let color: Obj = send![objc2::class!(NSColor),
              colorWithSRGBRed:f64::from(style.color[0])/255.,
              green:f64::from(style.color[1])/255.,
              blue:f64::from(style.color[2])/255., alpha:style.opacity];
          let _: () = send![&*color,setFill];
          let path: Obj = send![objc2::class!(NSBezierPath),bezierPathWithOvalInRect:self.bounds()];
          let _: () = send![&*path,fill];
      }
  }
 }
);
define_class!(
 #[unsafe(super(NSPanel))] #[thread_kind=MainThreadOnly]
 pub struct CursorPanel;
 unsafe impl NSObjectProtocol for CursorPanel {}
 impl CursorPanel {
  #[unsafe(method(canBecomeKeyWindow))] fn key(&self)->bool{false}
  #[unsafe(method(canBecomeMainWindow))] fn main(&self)->bool{false}
  #[unsafe(method(isAccessibilityElement))] fn accessible(&self)->bool{false}
 }
);
#[derive(Default)]
pub struct CursorState {
    runtime: OnceCell<Rc<Runtime>>,
    panel: OnceCell<Retained<CursorPanel>>,
    view: OnceCell<Retained<CircleView>>,
    timer: RefCell<Option<Retained<NSTimer>>>,
    proxy: OnceCell<Retained<CursorTick>>,
    screens: RefCell<Option<Vec<Rect>>>,
    point: Cell<Option<(f64, f64)>>,
    style: Cell<Option<Style>>,
    last: Cell<Option<Rect>>,
    stopped: Cell<bool>,
    observing: Cell<bool>,
}
impl Drop for CursorState {
    fn drop(&mut self) {
        if let Some(timer) = self.timer.get_mut().take() {
            timer.invalidate();
        }
        if let Some(proxy) = self.proxy.get() {
            unsafe {
                NSNotificationCenter::defaultCenter().removeObserver(proxy);
            }
        }
        if let Some(panel) = self.panel.get() {
            let _: () = send![&**panel,orderOut:None::<&AnyObject>];
        }
    }
}
define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind=MainThreadOnly]
    #[ivars=CursorState]
    pub struct CursorUi;
    unsafe impl NSObjectProtocol for CursorUi {}
);
pub struct TickState {
    cursor: Weak<CursorUi>,
}
define_class!(
 #[unsafe(super(NSObject))] #[thread_kind=MainThreadOnly] #[ivars=TickState]
 pub struct CursorTick;
 unsafe impl NSObjectProtocol for CursorTick {}
 impl CursorTick {
     #[unsafe(method(screensChanged:))]
     fn screens_changed(&self, _notification: &NSNotification) {
         if let Some(cursor) = self.ivars().cursor.load() {
             cursor.ivars().screens.borrow_mut().take();
             cursor.ivars().point.set(None);
             cursor.reconcile();
         }
     }
     #[unsafe(method(tick:))]
     fn tick(&self, timer: &NSTimer) {
         if let Some(cursor) = self.ivars().cursor.load() { cursor.reconcile(); }
         else { timer.invalidate(); }
     }
 }
);
impl CursorUi {
    #[cfg(test)]
    #[allow(dead_code)]
    pub fn configured_style(&self) -> Option<Style> {
        self.ivars().style.get()
    }
    pub fn new(main: objc2::MainThreadMarker, runtime: Rc<Runtime>) -> Retained<Self> {
        let this = Self::alloc(main).set_ivars(CursorState::default());
        let this: Retained<Self> = send![super(this), init];
        this.ivars().runtime.set(runtime).ok();
        // Nonactivation must be part of the initial style, before AppKit creates the panel.
        let panel = CursorPanel::alloc(main);
        let panel: Retained<CursorPanel> = send![panel,initWithContentRect:NSRect::new(NSPoint::ZERO,NSSize::new(30.,30.)),styleMask:128usize,backing:2usize,defer:false];
        let _: () = send![&*panel,setReleasedWhenClosed:false];
        let _: () = send![&*panel,setOpaque:false];
        let clear: Obj = send![objc2::class!(NSColor), clearColor];
        let _: () = send![&*panel,setBackgroundColor:&*clear];
        let _: () = send![&*panel,setHasShadow:false];
        let _: () = send![&*panel,setIgnoresMouseEvents:true];
        let _: () = send![&*panel,setHidesOnDeactivate:false];
        let _: () = send![&*panel,setExcludedFromWindowsMenu:true];
        let _: () = send![&*panel,setLevel:3isize];
        // All Spaces, stationary, excluded from cycling, full-screen auxiliary, all applications.
        let _: () = send![&*panel,setCollectionBehavior:(1usize|16|64|256|(1<<18))];
        let _: () = send![&*panel,setAnimationBehavior:2usize];
        let view = CircleView::alloc(main).set_ivars(SurfaceState::default());
        let view: Retained<CircleView> =
            send![super(view),initWithFrame:NSRect::new(NSPoint::ZERO,NSSize::new(30.,30.))];
        let _: () = send![&*panel,setContentView:&*view];
        this.ivars().panel.set(panel).ok();
        this.ivars().view.set(view).ok();
        let proxy = CursorTick::alloc(main).set_ivars(TickState {
            cursor: Weak::new(&this),
        });
        let proxy: Retained<CursorTick> = send![super(proxy), init];
        this.ivars().proxy.set(proxy).ok();
        this
    }
    pub fn configure(&self, style: Option<Style>) {
        if self.ivars().style.replace(style) != style {
            self.ivars().point.set(None);
            self.ivars().view.get().unwrap().ivars().style.set(style);
            let _: () = send![&**self.ivars().view.get().unwrap(),setNeedsDisplay:true];
        }
        self.reconcile();
    }
    pub fn set_running(&self, running: bool) {
        self.ivars().stopped.set(!running);
        self.reconcile();
    }
    fn observe_screens(&self, enabled: bool) {
        if self.ivars().observing.replace(enabled) == enabled {
            return;
        }
        let proxy = self.ivars().proxy.get().unwrap();
        unsafe {
            if enabled {
                NSNotificationCenter::defaultCenter().addObserver_selector_name_object(
                    proxy,
                    sel!(screensChanged:),
                    Some(&NSString::from_str(
                        "NSApplicationDidChangeScreenParametersNotification",
                    )),
                    None,
                );
            } else {
                NSNotificationCenter::defaultCenter().removeObserver(proxy);
            }
        }
        self.ivars().screens.borrow_mut().take();
    }
    pub fn reconcile(&self) {
        let eligible = !self.ivars().stopped.get()
            && self
                .ivars()
                .style
                .get()
                .is_some_and(|s| s.enabled && s.opacity > 0.)
            && self.ivars().runtime.get().unwrap().cursor_feedback_active();
        self.observe_screens(eligible);
        if !eligible {
            if let Some(timer) = self.ivars().timer.borrow_mut().take() {
                timer.invalidate();
            }
            self.ivars().point.set(None);
            self.hide();
            return;
        }
        if self.ivars().timer.borrow().is_none() {
            let timer = unsafe {
                NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(
                    1. / 30.,
                    self.ivars().proxy.get().unwrap(),
                    sel!(tick:),
                    None,
                    true,
                )
            };
            unsafe {
                objc2_foundation::NSRunLoop::mainRunLoop()
                    .addTimer_forMode(&timer, objc2_foundation::NSRunLoopCommonModes);
            }
            *self.ivars().timer.borrow_mut() = Some(timer);
        }
        self.tick();
    }
    fn hide(&self) {
        self.ivars().point.set(None);
        if self.ivars().last.take().is_some() {
            let _: () = send![&**self.ivars().panel.get().unwrap(),orderOut:None::<&AnyObject>];
        }
    }
    #[cfg(test)]
    pub fn native_stopped(&self) -> bool {
        !self.ivars().observing.get()
            && self.ivars().timer.borrow().is_none()
            && self.ivars().last.get().is_none()
    }
    pub fn stop(&self) {
        self.ivars().stopped.set(true);
        self.observe_screens(false);
        if let Some(timer) = self.ivars().timer.borrow_mut().take() {
            timer.invalidate();
        }
        self.hide();
    }
    fn tick(&self) {
        let Some(style) = self
            .ivars()
            .style
            .get()
            .filter(|s| s.enabled && s.opacity > 0.)
        else {
            self.hide();
            return;
        };
        if self.ivars().stopped.get()
            || !self.ivars().runtime.get().unwrap().cursor_feedback_active()
        {
            self.hide();
            return;
        }
        let point: NSPoint = send![objc2::class!(NSEvent), mouseLocation];
        let position = (point.x, point.y);
        if self.ivars().point.get() == Some(position) && self.ivars().screens.borrow().is_some() {
            return;
        }
        self.ivars().point.set(Some(position));
        if self.ivars().screens.borrow().is_none() {
            let screens: Obj = send![objc2::class!(NSScreen), screens];
            let count: usize = send![&*screens, count];
            let mut frames = Vec::with_capacity(count);
            for i in 0..count {
                let screen: Obj = send![&*screens,objectAtIndex:i];
                let r: NSRect = send![&*screen, frame];
                frames.push(Rect {
                    x: r.origin.x,
                    y: r.origin.y,
                    width: r.size.width,
                    height: r.size.height,
                });
            }
            *self.ivars().screens.borrow_mut() = Some(frames);
        }
        self.present(bounds(
            position,
            self.ivars().screens.borrow().as_ref().unwrap(),
            style.radius,
        ));
    }
    fn present(&self, frame: Option<Rect>) {
        let Some(frame) = frame else {
            self.hide();
            return;
        };
        if self.ivars().last.get() == Some(frame) {
            return;
        }
        let panel = self.ivars().panel.get().unwrap();
        let _: () = send![&**panel,setFrame:NSRect::new(NSPoint::new(frame.x,frame.y),NSSize::new(frame.width,frame.height)),display:true];
        if self.ivars().last.replace(Some(frame)).is_none() {
            let _: () = send![&**panel, orderFrontRegardless];
        }
    }
}

#[cfg(test)]
#[allow(dead_code)]
pub fn verify() {
    let main = objc2::MainThreadMarker::new().unwrap();
    let app = objc2_app_kit::NSApplication::sharedApplication(main);
    let runtime = Rc::new(Runtime::new("/nonexistent".into()));
    runtime.active(false);
    let cursor = CursorUi::new(main, runtime.clone());
    // This fixture drives ticks explicitly so native hit-test waits cannot reposition the panel.
    assert!(
        cursor.ivars().timer.borrow().is_none(),
        "ineligible cursor has no timer"
    );
    let panel = cursor.ivars().panel.get().unwrap();
    assert!(!send![&**panel, canBecomeKeyWindow]);
    assert!(!send![&**panel, canBecomeMainWindow]);
    assert!(send![&**panel, ignoresMouseEvents]);
    assert!(!send![&**panel, isOpaque]);
    assert!(!send![&**panel, hasShadow]);
    assert!(send![&**panel, isExcludedFromWindowsMenu]);
    let style_mask: usize = send![&**panel, styleMask];
    assert_ne!(style_mask & 128, 0);
    let style = Style {
        enabled: true,
        radius: 15.,
        opacity: 0.5,
        color: [255, 224, 192],
    };
    cursor.configure(Some(style));
    let view = cursor.ivars().view.get().unwrap();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/macos-m11");
    std::fs::create_dir_all(&root).unwrap();
    let pdf: Retained<objc2_foundation::NSData> =
        send![&**view,dataWithPDFInsideRect:view.bounds()];
    std::fs::write(root.join("cursor-circle.pdf"), pdf.to_vec()).unwrap();
    let scale: f64 = send![&**panel, backingScaleFactor];
    assert!(scale >= 1.);
    println!("Cursor native backing scale: {scale}");
    {
        let cursor = CursorUi::new(main, runtime.clone());
        assert!(cursor.ivars().timer.borrow().is_none());
        let weak = Weak::new(&*cursor);
        drop(cursor);
        assert!(weak.load().is_none());
    }
    println!(
        "Native cursor surface properties, vector capture and weak timer destruction passed; foreground checks follow."
    );
    let window = new("NSWindow");
    let _: () = send![&*window,setReleasedWhenClosed:false];
    let _: () = send![&*window,setStyleMask:15usize];
    let _: () = send![&*window,setContentSize:NSSize::new(400.,200.)];
    let field = new("NSTextField");
    frame(&field, 10., 10., 200., 30.);
    let content: Obj = send![&*window, contentView];
    add(&content, &field);
    let _: () = send![&app,activateIgnoringOtherApps:true];
    let _: () = send![&*window,makeKeyAndOrderFront:None::<&AnyObject>];
    let _: bool = send![&*window,makeFirstResponder:&*field];
    let _: () = send![&*window,setFrameOrigin:NSPoint::new(70.,70.)];
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while !send![&*window, isKeyWindow] && std::time::Instant::now() < deadline {
        unsafe {
            crate::native::CFRunLoopRunInMode(crate::native::kCFRunLoopDefaultMode, 0.01, false);
        }
    }
    let key: Option<Obj> = send![&app, keyWindow];
    assert_eq!(
        key.as_ref().map(Retained::as_ptr),
        Some(Retained::as_ptr(&window))
    );
    let window_number: isize = send![&*window, windowNumber];
    let wait_hit = |expected: isize| {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        loop {
            let hit: isize = send![objc2::class!(NSWindow),windowNumberAtPoint:NSPoint::new(110.,110.),belowWindowWithWindowNumber:0isize];
            if hit == expected || std::time::Instant::now() >= deadline {
                break hit;
            }
            unsafe {
                crate::native::CFRunLoopRunInMode(
                    crate::native::kCFRunLoopDefaultMode,
                    0.01,
                    false,
                );
            }
        }
    };
    let hit_before = wait_hit(window_number);
    let actual_frame: NSRect = send![&*window, frame];
    assert_eq!(
        hit_before, window_number,
        "native hit target after ordering at {actual_frame:?}"
    );
    let responder: Option<Obj> = send![&*window, firstResponder];
    let active = app.isActive();
    cursor.tick();
    assert!(!send![&**panel, isVisible]);
    {
        let shared = runtime.observations();
        let mut s = shared.lock();
        let mut config = s.session.core.config().clone();
        config.auto_exit = false; // This existing fixture controls eligibility explicitly.
        s.session.core = typing_core::Core::new(config);
        s.session.core.restart([]).unwrap();
        s.session.admission = true;
        s.session.target = typing_host::Lifecycle::Enable;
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
    cursor.tick();
    assert!(send![&**panel, isVisible]);
    let panel_frame: NSRect = send![&**panel, frame];
    assert_eq!(panel_frame.size, NSSize::new(30., 30.));
    cursor.present(Some(Rect {
        x: 100.,
        y: 100.,
        width: 44.,
        height: 44.,
    }));
    // A positive control proves the test point actually hits the presented circle.
    let panel_number: isize = send![&**panel, windowNumber];
    let _: () = send![&**panel,setIgnoresMouseEvents:false];
    let interactive_hit = wait_hit(panel_number);
    let _: () = send![&**panel,setIgnoresMouseEvents:true];
    assert_eq!(interactive_hit, panel_number, "positive hit-test control");
    let hit_after = wait_hit(hit_before);
    assert_eq!(
        hit_after, hit_before,
        "cursor must not intercept native mouse hit testing"
    );
    let view = cursor.ivars().view.get().unwrap();
    assert_eq!(view.bounds().size, NSSize::new(44., 44.));
    let key_after: Option<Obj> = send![&app, keyWindow];
    let responder_after: Option<Obj> = send![&*window, firstResponder];
    assert_eq!(
        key.as_ref().map(Retained::as_ptr),
        key_after.as_ref().map(Retained::as_ptr)
    );
    assert_eq!(
        responder.as_ref().map(Retained::as_ptr),
        responder_after.as_ref().map(Retained::as_ptr)
    );
    assert_eq!(active, app.isActive());
    runtime.active(true);
    cursor.tick();
    assert!(!send![&**panel, isVisible]);
    runtime.active(false);
    runtime.menu_tracking(true);
    cursor.tick();
    assert!(!send![&**panel, isVisible]);
    runtime.menu_tracking(false);
    cursor.tick();
    assert!(send![&**panel, isVisible]);
    cursor.configure(Some(Style {
        opacity: 0.,
        ..style
    }));
    cursor.tick();
    assert!(!send![&**panel, isVisible]);
    cursor.configure(Some(Style {
        enabled: false,
        ..style
    }));
    cursor.tick();
    assert!(!send![&**panel, isVisible]);
    cursor.configure(Some(style));
    cursor.tick();
    assert!(send![&**panel, isVisible]);
    // A separate live-timer surface must disappear after the worker executes inactivity Exit.
    {
        let shared = runtime.observations();
        let mut state = shared.lock();
        let config = typing_core::Config::parse_explicit(
            "[common]\nmode_auto_exit=on\nmode_auto_exit_time=0\n[modekeys]\nLMenu=mode\n",
        )
        .unwrap();
        state.session.core = typing_core::Core::new(config);
        state.session.core.restart([]).unwrap();
        for direction in [typing_core::Direction::Down, typing_core::Direction::Up] {
            state.session.input(
                typing_core::KeyEvent {
                    key: typing_core::Key::LEFT_ALT,
                    direction,
                },
                shared.started.elapsed(),
            );
        }
        shared.wake.notify_all();
    }
    let timed = CursorUi::new(main, runtime.clone());
    timed.configure(Some(style));
    timed.tick();
    let timed_panel = timed.ivars().panel.get().unwrap();
    assert!(send![&**timed_panel, isVisible]);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while send![&**timed_panel, isVisible] && std::time::Instant::now() < deadline {
        unsafe {
            crate::native::CFRunLoopRunInMode(crate::native::kCFRunLoopDefaultMode, 0.01, false);
        }
    }
    assert!(
        !send![&**timed_panel, isVisible],
        "native cursor timer must hide after inactivity exits command mode"
    );
    assert!(!runtime.cursor_feedback_active());
    timed.stop();
    println!("Native live cursor timer hides automatically after worker inactivity exit.");
    cursor.stop();
    cursor.tick();
    assert!(!send![&**panel, isVisible]);
    assert!(cursor.ivars().timer.borrow().is_none());
    let weak = Weak::new(&*cursor);
    drop(cursor);
    assert!(weak.load().is_none(), "timer must not retain its owner");
    let _: () = send![&*window,orderOut:None::<&AnyObject>];
    runtime.request(typing_host::Lifecycle::Quit);
    runtime.acknowledge_exit();
    println!(
        "Native cursor panel passed: nonactivation, key/responder preservation, mouse transparency, vector sizing, eligibility, stop and weak-timer destruction."
    );
}

#[cfg(test)]
#[allow(dead_code)]
pub fn verify_sampling() {
    let main = objc2::MainThreadMarker::new().unwrap();
    let runtime = Rc::new(Runtime::new("/nonexistent".into()));
    runtime.active(false);
    let cursor = CursorUi::new(main, runtime.clone());
    let weak = Weak::new(&*cursor);
    let source = crate::native::RunLoopSource::new(true, move || {
        if let Some(cursor) = weak.load() {
            cursor.reconcile();
        }
    });
    runtime
        .observations()
        .presentation_signal(Some(source.wake()));
    let style = Style {
        enabled: true,
        radius: 15.,
        opacity: 0.5,
        color: [255, 224, 192],
    };
    cursor.configure(Some(style));
    assert!(cursor.ivars().timer.borrow().is_none());
    {
        let shared = runtime.observations();
        let mut s = shared.lock();
        let config = typing_core::Config::parse_explicit(
            "[common]\nmode_auto_exit=off\n[modekeys]\nLMenu=mode\n",
        )
        .unwrap();
        s.session.core = typing_core::Core::new(config);
        s.session.core.restart([]).unwrap();
        s.session.admission = true;
        s.session.target = typing_host::Lifecycle::Enable;
        for direction in [typing_core::Direction::Down, typing_core::Direction::Up] {
            s.session.input(
                typing_core::KeyEvent {
                    key: typing_core::Key::LEFT_ALT,
                    direction,
                },
                shared.started.elapsed(),
            );
        }
    }
    unsafe {
        crate::native::CFRunLoopRunInMode(crate::native::kCFRunLoopDefaultMode, 0.1, true);
    }
    assert!(
        cursor.ivars().timer.borrow().is_some(),
        "mode change starts sampling through main source"
    );
    let timer = cursor.ivars().timer.borrow().as_ref().unwrap().clone();
    cursor.configure(Some(Style {
        enabled: false,
        ..style
    }));
    assert!(cursor.ivars().timer.borrow().is_none() && !timer.isValid());
    cursor.configure(Some(style));
    assert!(cursor.ivars().timer.borrow().is_some());
    runtime.menu_tracking(true);
    unsafe {
        crate::native::CFRunLoopRunInMode(crate::native::kCFRunLoopDefaultMode, 0.1, true);
    }
    assert!(
        cursor.ivars().timer.borrow().is_none(),
        "menu interaction stops sampling through main source"
    );
    runtime.menu_tracking(false);
    unsafe {
        crate::native::CFRunLoopRunInMode(crate::native::kCFRunLoopDefaultMode, 0.1, true);
    }
    let timer = cursor.ivars().timer.borrow().as_ref().unwrap().clone();
    let weak = Weak::new(&*cursor);
    drop(cursor);
    assert!(weak.load().is_none() && !timer.isValid());
    runtime.observations().presentation_signal(None);
    println!(
        "Native source-driven cursor eligibility, disabled timer and owner destruction passed."
    );
}

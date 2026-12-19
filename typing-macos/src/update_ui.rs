//! Owned, responsive manual-discovery presentation; no input or profile mutations.
use crate::{guide_render, language, profile_controls::*, update_request::Request};
use objc2::{DefinedClass, MainThreadOnly, define_class, rc::Retained, runtime::AnyObject, sel};
use objc2_foundation::{
    NSObjectProtocol, NSOperatingSystemVersion, NSPoint, NSRect, NSSize, NSString, NSTimer,
};
use std::{
    cell::{Cell, OnceCell, RefCell},
    sync::Arc,
};
use typing_core::{Message, msg};
use typing_host::{
    languages::Snapshot,
    updates::{self, Architecture, Discovery, OsVersion, Platform},
};

#[derive(Default)]
pub struct UpdateState {
    snapshot: OnceCell<Arc<Snapshot>>,
    font: Cell<f64>,
    controls: OnceCell<Vec<Obj>>,
    request: RefCell<Option<Request>>,
    result: RefCell<Option<Discovery>>,
    development: Cell<bool>,
}
define_class!(
 #[unsafe(super(objc2_app_kit::NSView))] #[thread_kind=MainThreadOnly] #[ivars=UpdateState]
 pub struct UpdateView;
 unsafe impl NSObjectProtocol for UpdateView {}
 impl UpdateView {
  #[unsafe(method(isFlipped))] fn flipped(&self)->bool { true }
  #[unsafe(method(drawRect:))] fn draw(&self,rect:NSRect) { let color:Obj=send![objc2::class!(NSColor),windowBackgroundColor]; let _:()=send![&*color,setFill]; let _:()=send![objc2::class!(NSBezierPath),fillRect:rect]; }
  #[unsafe(method(layout))] fn layout(&self) { let _:()=send![super(self),layout]; self.arrange(); }
  #[unsafe(method(checkAgain:))] fn check_again(&self,_sender:Option<&AnyObject>) { self.check(); }
  #[unsafe(method(openRelease:))] fn open_release(&self,_sender:Option<&AnyObject>) { self.launch(); }
  #[unsafe(method(closeUpdates:))] fn close_action(&self,_sender:Option<&AnyObject>) { self.dismiss(); }
  #[unsafe(method(windowShouldClose:))] fn should_close(&self,_window:&AnyObject)->bool { self.dismiss(); false }
  #[unsafe(method(pollUpdates:))] fn poll(&self,_timer:&NSTimer) { self.complete(); }
 }
);
impl UpdateView {
    fn new(snapshot: Arc<Snapshot>, font: f64) -> Retained<Self> {
        let this =
            Self::alloc(objc2::MainThreadMarker::new().unwrap()).set_ivars(UpdateState::default());
        let this: Retained<Self> =
            send![super(this),initWithFrame:NSRect::new(NSPoint::ZERO,NSSize::new(560.,300.))];
        let bundle: Obj = send![objc2::class!(NSBundle), mainBundle];
        let identity: Option<Retained<NSString>> = send![&*bundle, bundleIdentifier];
        this.ivars()
            .development
            .set(identity.is_none_or(|id| id.to_string().ends_with(".dev")));
        this.ivars().font.set(font);
        this.ivars().snapshot.set(snapshot.clone()).ok();
        let info = guide_render::text_view();
        let _: () = send![&*info,setRichText:false];
        let _: () = send![&*info,setDrawsBackground:false];
        let _: () = send![&*info,setTextContainerInset:NSSize::ZERO];
        let check = button(
            &snapshot.render(&msg!("updates.again", "Check Again")),
            &this,
            sel!(checkAgain:),
        );
        let open = button(
            &snapshot.render(&msg!("updates.open", "Open Release Page")),
            &this,
            sel!(openRelease:),
        );
        let close = button(
            &snapshot.render(&msg!("mac.ui.close", "Close")),
            &this,
            sel!(closeUpdates:),
        );
        let _: () = send![&*close,setKeyEquivalent:&*text("\u{1b}")];
        let _: () = send![&*open,setEnabled:false];
        let controls = vec![info, check, open, close];
        for control in &controls {
            add(&this, control);
            set_font(control, font);
        }
        for control in &controls[1..] {
            let cell: Obj = send![&**control, cell];
            let _: () = send![&*cell,setWraps:true];
            let _: () = send![&*cell,setUsesSingleLineMode:false];
        }
        this.ivars().controls.set(controls).ok();
        this
    }
    fn show_message(&self, message: Message) {
        let snapshot = self.ivars().snapshot.get().unwrap();
        let full = msg!(
            "updates.body",
            "Current version: {version}\n\n{result}",
            version = env!("CARGO_PKG_VERSION"),
            result = message
        );
        let _: () = send![&*self.controls()[0],setString:&*text(&snapshot.render(&full))];
        let _: () = send![self,setNeedsLayout:true];
    }
    fn controls(&self) -> &[Obj] {
        self.ivars().controls.get().unwrap()
    }
    fn check(&self) {
        if self.ivars().request.borrow().is_some() {
            return;
        }
        self.ivars().result.borrow_mut().take();
        let _: () = send![&*self.controls()[2],setEnabled:false];
        if self.ivars().development.get() {
            self.show_message(msg!("updates.development", "Update checking is unavailable for this development build. Public-distribution identity and eligibility have not been established."));
            let _: () = send![&*self.controls()[1],setEnabled:false];
            return;
        }
        self.show_message(msg!("updates.checking", "Checking for updates…"));
        let _: () = send![&*self.controls()[1],setEnabled:false];
        *self.ivars().request.borrow_mut() = Some(Request::start());
    }
    fn complete(&self) {
        let result = self
            .ivars()
            .request
            .borrow()
            .as_ref()
            .and_then(Request::take_result);
        let Some(result) = result else {
            return;
        };
        self.ivars().request.borrow_mut().take();
        let info: Obj = send![objc2::class!(NSProcessInfo), processInfo];
        let os: NSOperatingSystemVersion = send![&*info, operatingSystemVersion];
        let architecture = if cfg!(target_arch = "aarch64") {
            Architecture::Arm64
        } else {
            Architecture::X64
        };
        let result = result.and_then(|bytes| {
            updates::discover(
                &bytes,
                env!("CARGO_PKG_VERSION"),
                Platform::Macos,
                architecture,
                OsVersion([
                    os.majorVersion as u32,
                    os.minorVersion as u32,
                    os.patchVersion as u32,
                ]),
            )
        });
        self.present(result);
    }
    fn present(&self, result: Result<Discovery, Message>) {
        match result {
            Ok(result) => {
                self.show_message(result.message());
                let _: () = send![&*self.controls()[2],setEnabled:result.page_url().is_some()];
                *self.ivars().result.borrow_mut() = Some(result);
            }
            Err(error) => self.show_message(msg!(
                "updates.failed",
                "Unable to check for updates.\n\n{error}",
                error = error
            )),
        }
        let _: () = send![&*self.controls()[1],setEnabled:true];
    }
    fn launch(&self) {
        let result = self.ivars().result.borrow();
        let Some(url) = result.as_ref().and_then(Discovery::page_url) else {
            return;
        };
        if !updates::approved_page(url, Platform::Macos) {
            return;
        }
        let opened = open_browser(url);
        if !opened {
            // Discovery remains available for another launch attempt.
            self.show_message(msg!("updates.launch_failed","The update was found, but the release page could not be opened in your default browser. Try Open Release Page again."));
        }
    }
    fn dismiss(&self) {
        self.ivars().request.borrow_mut().take();
        let app: Obj = send![objc2::class!(NSApplication), sharedApplication];
        let _: () = send![&*app,stopModalWithCode:1001isize];
    }
    fn arrange(&self) {
        let Some(controls) = self.ivars().controls.get() else {
            return;
        };
        let parent: Option<Obj> = send![self, superview];
        let Some(parent) = parent else {
            return;
        };
        let viewport: NSRect = send![&*parent, bounds];
        let width = viewport.size.width.max(40.);
        let available = (width - 20.).max(1.);
        let info = &controls[0];
        let container: Obj = send![&**info, textContainer];
        let _: () = send![&*container,setWidthTracksTextView:false];
        let _: () = send![&*container,setContainerSize:NSSize::new(available,f64::MAX)];
        frame(info, 10., 10., available, 1.);
        let layout: Obj = send![&**info, layoutManager];
        let _: () = send![&*layout,ensureLayoutForTextContainer:&*container];
        let used: NSRect = send![&*layout,usedRectForTextContainer:&*container];
        frame(info, 10., 10., available, used.size.height.ceil().max(1.));
        let mut y = 20. + used.size.height.ceil();
        let mut button_width = 0f64;
        for button in &controls[1..] {
            let _: () = send![&**button, sizeToFit];
            let size: NSRect = send![&**button, frame];
            button_width = button_width.max(size.size.width + 20.);
        }
        let button_width = button_width.min(available);
        for button in &controls[1..] {
            let cell: Obj = send![&**button, cell];
            let size: NSSize = send![&*cell,cellSizeForBounds:NSRect::new(NSPoint::ZERO,NSSize::new(button_width,100000.))];
            let height = size.height.ceil().max(self.ivars().font.get() * 1.4 + 12.);
            frame(button, width - button_width - 10., y, button_width, height);
            y += height + 10.;
        }
        let current: NSRect = send![self, frame];
        if (current.size.width - width).abs() > 0.1 || (current.size.height - y).abs() > 0.1 {
            let _: () = send![self,setFrameSize:NSSize::new(width,y.max(viewport.size.height))];
        }
    }
}

fn open_browser(target: &str) -> bool {
    #[cfg(test)]
    if let Some(result) = tests::BROWSER_RESULT.with(Cell::get) {
        return result;
    }
    let url: Obj = send![objc2::class!(NSURL),URLWithString:&*text(target)];
    let workspace: Obj = send![objc2::class!(NSWorkspace), sharedWorkspace];
    send![&*workspace,openURL:&*url]
}

pub fn open(owner: Option<&AnyObject>, font: f64) {
    let view = UpdateView::new(language::snapshot(), font);
    let scroll = new("NSScrollView");
    let _: () = send![&*scroll,setHasVerticalScroller:true];
    let _: () = send![&*scroll,setDocumentView:&*view];
    let _: () = send![&*scroll,setAutoresizingMask:18usize];
    frame(&scroll, 0., 0., 560., 330.);
    let panel = new("NSPanel");
    let _: () = send![&*panel,setStyleMask:11usize];
    let _: () = send![&*panel,setReleasedWhenClosed:false];
    let _: () = send![&*panel,setTitle:&*text(&language::render(&msg!("updates.title","Check for Updates")))];
    let _: () = send![&*panel,setContentMinSize:NSSize::new(240.,160.)];
    let _: () = send![&*panel,setContentSize:NSSize::new(560.,330.)];
    let _: () = send![&*panel,setContentView:&*scroll];
    let _: () = send![&*panel,setDelegate:&*view];
    let _: () = send![&*panel, center];
    if let Some(owner) = owner {
        let _: () = send![owner,addChildWindow:&*panel,ordered:1isize];
    }
    let timer = unsafe {
        NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(
            0.05,
            &view,
            sel!(pollUpdates:),
            None,
            true,
        )
    };
    unsafe {
        objc2_foundation::NSRunLoop::mainRunLoop()
            .addTimer_forMode(&timer, objc2_foundation::NSRunLoopCommonModes);
    }
    let app: Obj = send![objc2::class!(NSApplication), sharedApplication];
    view.check();
    let _: () = send![&*panel,makeKeyAndOrderFront:None::<&AnyObject>];
    #[cfg(test)]
    let _driver = tests::modal_driver();
    let _: isize = send![&*app,runModalForWindow:&*panel];
    timer.invalidate();
    view.ivars().request.borrow_mut().take();
    if let Some(owner) = owner {
        let _: () = send![owner,removeChildWindow:&*panel];
    }
    let _: () = send![&*panel,setDelegate:None::<&AnyObject>];
    let _: () = send![&*panel,orderOut:None::<&AnyObject>];
}

#[cfg(test)]
#[path = "update_ui_tests.rs"]
mod tests;
#[cfg(test)]
#[allow(dead_code)]
pub fn verify() {
    tests::verify();
}

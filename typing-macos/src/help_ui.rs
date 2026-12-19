//! Native Help actions and modal reading surfaces. No keyboard lifecycle ownership.
use crate::{guide_render, language, profile_controls::*};
use objc2::{
    DefinedClass, MainThreadOnly, define_class,
    rc::{Allocated, Retained},
    runtime::AnyObject,
    sel,
};
use objc2_foundation::{NSObject, NSObjectProtocol, NSPoint, NSRange, NSRect, NSSize, NSString};
use std::{
    cell::{Cell, OnceCell, RefCell},
    sync::Arc,
};
use typing_core::{Message, msg};
use typing_host::languages::Snapshot;
const WEBSITE: &str = "https://xdetail.org/typing";
const GITHUB: &str = "https://github.com/aldetl/TypingVE";

#[derive(Default)]
pub struct HelpState {
    view: OnceCell<Obj>,
    font: Cell<f64>,
    modal: Cell<bool>,
    guide: RefCell<Option<Obj>>,
}
define_class!(
 #[unsafe(super(NSObject))] #[thread_kind=MainThreadOnly] #[ivars=HelpState]
 pub struct HelpUi;
 unsafe impl NSObjectProtocol for HelpUi {}
 impl HelpUi {
  #[unsafe(method(openGuide:))] fn guide_action(&self,_sender:&AnyObject){self.open_guide();}
  #[unsafe(method(checkUpdates:))] fn updates_action(&self,_sender:&AnyObject){self.open_updates();}
  #[unsafe(method(openAbout:))] fn about_action(&self,_sender:&AnyObject){self.open_about();}
  #[unsafe(method(closeGuide:))] fn close_guide(&self,_sender:Option<&AnyObject>){if self.ivars().guide.borrow().is_some(){let app:Obj=send![objc2::class!(NSApplication),sharedApplication];let _:()=send![&*app,stopModalWithCode:1001isize];}}
  #[unsafe(method(windowShouldClose:))] fn should_close(&self,_window:&AnyObject)->bool{self.close_guide(sel!(closeGuide:),None);false}
  #[unsafe(method(textView:clickedOnLink:atIndex:))] fn link(&self,_view:&AnyObject,link:&AnyObject,_index:usize)->bool{
   let value:Retained<NSString>=send![link,description];self.open_link(&value.to_string());true
  }
 }
);
struct Modal<'a>(&'a Cell<bool>);
impl Drop for Modal<'_> {
    fn drop(&mut self) {
        self.0.set(false);
    }
}
impl HelpUi {
    pub fn new(main: objc2::MainThreadMarker, reading: &AnyObject) -> Retained<Self> {
        let this = Self::alloc(main).set_ivars(HelpState::default());
        let this: Retained<Self> = send![super(this), init];
        let about = message_button(msg!("mac.help.about", "About"), &this, sel!(openAbout:));
        let guide = message_button(
            msg!("mac.help.open_guide", "Open User Guide…"),
            &this,
            sel!(openGuide:),
        );
        let updates = message_button(
            msg!("updates.action", "Check for Updates…"),
            &this,
            sel!(checkUpdates:),
        );
        for control in [&about, &guide, &updates] {
            let cell: Obj = send![&**control, cell];
            let _: () = send![&*cell,setWraps:true];
            let _: () = send![&*cell,setUsesSingleLineMode:false];
        }
        let caption = message_label(msg!(
            "ui.default_cursor_movement",
            "Default cursor movement key mapping"
        ));
        let data = objc2_foundation::NSData::with_bytes(include_bytes!(
            "../../docs/assets/command-mode-movement.png"
        ));
        let allocated: Allocated<AnyObject> = send![objc2::class!(NSImage), alloc];
        let image: Obj = send![allocated,initWithData:&*data];
        let picture = new("NSImageView");
        let _: () = send![&*picture,setImage:&*image];
        let _: () = send![&*picture,setImageScaling:3usize]; // proportional, including enlargement
        language::bind(
            &picture,
            language::Field::Accessibility,
            msg!(
                "ui.default_cursor_movement_description",
                "Default profile: U Home, I Up, O End, P one word right; H one word left, J Left, K Down, L Right; N Page Up, M Page Down."
            ),
        );
        let reading: Obj = send![reading, documentView];
        let _: () = send![&*reading, removeFromSuperview];
        let _: () = send![&*reading,setTextContainerInset:NSSize::ZERO];
        let _: () = send![&*reading,setDrawsBackground:false];
        let _: () = send![&*reading,setAutoresizingMask:0usize];
        let content = HelpPage::new(main, vec![caption, picture, about, guide, updates, reading]);
        let view = new("NSScrollView");
        let _: () = send![&*view,setHasVerticalScroller:true];
        let _: () = send![&*view,setDocumentView:&*content];
        let _: () = send![&*view,setAutoresizingMask:18usize];
        frame(&view, 0., 0., 640., 440.);
        this.ivars().view.set(view).ok();
        this.set_font(13.);
        this
    }
    pub fn view(&self) -> &AnyObject {
        self.ivars().view.get().unwrap()
    }
    pub fn set_font(&self, size: f64) {
        self.ivars().font.set(size);
        set_font(self.view(), size);
    }
    pub fn dismiss(&self) {
        if self.ivars().modal.get() {
            let app: Obj = send![objc2::class!(NSApplication), sharedApplication];
            let _: () = send![&*app, abortModal];
        }
    }
    fn owner(&self) -> Option<Obj> {
        send![self.view(), window]
    }
    pub fn open_guide(&self) {
        if self.ivars().modal.replace(true) {
            return;
        }
        let _modal = Modal(&self.ivars().modal);
        let snapshot = language::snapshot();
        let main = objc2::MainThreadMarker::new().unwrap();
        let content = GuideView::new(main, snapshot.clone(), self.ivars().font.get(), self);
        let panel = new("NSPanel");
        let _: () = send![&*panel,setStyleMask:11usize];
        let _: () = send![&*panel,setReleasedWhenClosed:false];
        let _: () = send![&*panel,setTitle:&*text(&snapshot.render(&msg!("mac.help.guide_title","TypingVE User Guide")))];
        let _: () = send![&*panel,setContentMinSize:NSSize::new(240.,160.)];
        let _: () = send![&*panel,setContentSize:NSSize::new(720.,500.)];
        let _: () = send![&*panel,setContentView:&*content];
        let _: () = send![&*panel,setDelegate:self];
        let _: () = send![&*panel, center];
        let screen: Option<Obj> = send![&*panel, screen];
        if let Some(screen) = screen {
            let visible: NSRect = send![&*screen, visibleFrame];
            let mut bounds: NSRect = send![&*panel, frame];
            bounds.size.width = bounds.size.width.min(visible.size.width);
            bounds.size.height = bounds.size.height.min(visible.size.height);
            let _: () = send![&*panel,setFrame:bounds,display:false];
        }
        let _: () = send![&*content,setNeedsLayout:true];
        let _: () = send![&*content, layoutSubtreeIfNeeded];
        if let Some(error) = content.ivars().error.borrow().clone() {
            message_alert(error, &[msg!("mac.ui.close", "Close")]);
            return;
        }
        *self.ivars().guide.borrow_mut() = Some(panel.clone());
        let app: Obj = send![objc2::class!(NSApplication), sharedApplication];
        let owner = self.owner();
        if let Some(owner) = &owner {
            let _: () = send![&**owner,addChildWindow:&*panel,ordered:1isize];
        }
        let _: () = send![&*panel,makeKeyAndOrderFront:None::<&AnyObject>];
        let _: bool = send![&*panel,makeFirstResponder:&**content.ivars().text.get().unwrap()];
        #[cfg(test)]
        let _driver = tests::drive_guide(&panel, &content);
        let _: isize = send![&*app,runModalForWindow:&*panel];
        if let Some(owner) = owner {
            let _: () = send![&*owner,removeChildWindow:&*panel];
        }
        let _: () = send![&*panel,setDelegate:None::<&AnyObject>];
        let _: () = send![&*panel,orderOut:None::<&AnyObject>];
        self.ivars().guide.borrow_mut().take();
    }
    pub fn open_updates(&self) {
        if self.ivars().modal.replace(true) {
            return;
        }
        let _modal = Modal(&self.ivars().modal);
        crate::update_ui::open(self.owner().as_deref(), self.ivars().font.get());
    }
    pub fn open_about(&self) {
        if self.ivars().modal.replace(true) {
            return;
        }
        let _modal = Modal(&self.ivars().modal);
        let snapshot = language::snapshot();
        let alert = new("NSAlert");
        let _: () = send![&*alert,setAlertStyle:1usize];
        let _: () = send![&*alert,setMessageText:&*text(&snapshot.render(&msg!("mac.help.about_title","About TypingVE")))];
        let message = msg!(
            "mac.help.about_body",
            "TypingVE {version}\n\nFast Vim and Emacs style cursor movement and convenient key mapping.\n\nWebsite: {website}\nGitHub: {github}",
            version = env!("CARGO_PKG_VERSION"),
            website = WEBSITE,
            github = GITHUB
        );
        let body = snapshot.render(&message);
        let allocated: Allocated<AnyObject> =
            send![objc2::class!(NSMutableAttributedString), alloc];
        let document: Obj = send![allocated,initWithString:&*text(&body)];
        let length: usize = send![&*document, length];
        let font: Obj = send![objc2::class!(NSFont),systemFontOfSize:self.ivars().font.get()];
        let color: Obj = send![objc2::class!(NSColor), labelColor];
        for (key, value) in [("NSFont", &font), ("NSColor", &color)] {
            let _: () = send![&*document,addAttribute:&*text(key),value:&**value,range:NSRange::new(0,length)];
        }
        for target in [WEBSITE, GITHUB] {
            for (offset, _) in body.match_indices(target) {
                let start = body[..offset].encode_utf16().count();
                let url: Obj = send![objc2::class!(NSURL),URLWithString:&*text(target)];
                let _: () = send![&*document,addAttribute:&*text("NSLink"),value:&*url,range:NSRange::new(start,target.encode_utf16().count())];
            }
        }
        let reading = guide_render::text_view();
        let _: () = send![&*reading,setDelegate:self];
        let scroll = new("NSScrollView");
        let _: () = send![&*scroll,setHasVerticalScroller:true];
        let _: () = send![&*scroll,setDocumentView:&*reading];
        let screen: Obj = send![objc2::class!(NSScreen), mainScreen];
        let available: NSRect = send![&*screen, visibleFrame];
        let width = 560f64.min((available.size.width - 120.).max(120.));
        let size = guide_render::install(&reading, &document, width);
        frame(
            &scroll,
            0.,
            0.,
            width,
            size.height.min((available.size.height - 200.).max(100.)),
        );
        let _: () = send![&*alert,setAccessoryView:&*scroll];
        let close: Obj = send![&*alert,addButtonWithTitle:&*text(&snapshot.render(&msg!("mac.ui.close","Close")))];
        let _: () = send![&*close,setKeyEquivalent:&*text("\u{1b}")];
        let panel: Obj = send![&*alert, window];
        let owner = self.owner();
        if let Some(owner) = &owner {
            let _: () = send![&**owner,addChildWindow:&*panel,ordered:1isize];
        }
        #[cfg(test)]
        let _driver = tests::drive_about(&alert, &reading);
        let _: isize = send![&*alert, runModal];
        if let Some(owner) = owner {
            let _: () = send![&*owner,removeChildWindow:&*panel];
        }
        let _: () = send![&*reading,setDelegate:None::<&AnyObject>];
    }
    fn open_link(&self, target: &str) {
        if ![WEBSITE, GITHUB].contains(&target) {
            return;
        }
        #[cfg(test)]
        if let Some(opened) = tests::open_link(target) {
            if !opened {
                message_alert(
                    msg!(
                        "mac.help.link_error",
                        "Unable to open the link in your default browser."
                    ),
                    &[msg!("mac.ui.close", "Close")],
                );
            }
            return;
        }
        let url: Obj = send![objc2::class!(NSURL),URLWithString:&*text(target)];
        let workspace: Obj = send![objc2::class!(NSWorkspace), sharedWorkspace];
        let opened: bool = send![&*workspace,openURL:&*url];
        if !opened {
            message_alert(
                msg!(
                    "mac.help.link_error",
                    "Unable to open the link in your default browser."
                ),
                &[msg!("mac.ui.close", "Close")],
            );
        }
    }
}

/// Help owns its measured picture/action composition; the introduction remains one text view.
#[derive(Default)]
pub struct HelpPageState {
    controls: OnceCell<Vec<Obj>>,
}
define_class!(
 #[unsafe(super(objc2_app_kit::NSView))] #[thread_kind=MainThreadOnly] #[ivars=HelpPageState]
 pub struct HelpPage;
 unsafe impl NSObjectProtocol for HelpPage {}
 impl HelpPage {
  #[unsafe(method(isFlipped))] fn flipped(&self)->bool{true}
  #[unsafe(method(drawRect:))] fn draw(&self,rect:NSRect){let color:Obj=send![objc2::class!(NSColor),windowBackgroundColor];let _:()=send![&*color,setFill];let _:()=send![objc2::class!(NSBezierPath),fillRect:rect];}
  #[unsafe(method(layout))] fn layout(&self){
   let _:()=send![super(self),layout];self.arrange();
  }
 }
);
impl HelpPage {
    fn new(main: objc2::MainThreadMarker, controls: Vec<Obj>) -> Retained<Self> {
        let this = Self::alloc(main).set_ivars(HelpPageState::default());
        let this: Retained<Self> =
            send![super(this),initWithFrame:NSRect::new(NSPoint::ZERO,NSSize::new(640.,440.))];
        let _: () = send![&*this,setAutoresizingMask:2usize];
        for control in &controls {
            add(&this, control);
        }
        this.ivars().controls.set(controls).ok();
        this
    }
    fn arrange(&self) {
        let controls = self.ivars().controls.get().unwrap();
        let [caption, picture, about, guide, updates, reading] = controls.as_slice() else {
            unreachable!()
        };
        let parent: Obj = send![self, superview];
        let viewport: NSRect = send![&*parent, bounds];
        let width = viewport.size.width.max(40.);
        let available = width - 20.;
        let font: Obj = send![&**caption, font];
        let size: f64 = send![&*font, pointSize];
        let image_width = (285. * size / 13.).min(available);
        let image_height = image_width * 930. / 1140.;
        let caption_cell: Obj = send![&**caption, cell];
        let caption_size: NSSize = send![&*caption_cell,cellSizeForBounds:NSRect::new(NSPoint::ZERO,NSSize::new(image_width,100000.))];
        let mut button_width = 0f64;
        for button in [about, guide, updates] {
            let _: () = send![&**button, sizeToFit];
            let natural: NSRect = send![&**button, frame];
            button_width = button_width.max(natural.size.width + 20.);
        }
        button_width = button_width.min(available);
        let heights: Vec<f64> = [about, guide, updates].iter().map(|button| {
            let cell: Obj = send![&***button, cell];
            let measured: NSSize = send![&*cell,cellSizeForBounds:NSRect::new(NSPoint::ZERO,NSSize::new(button_width,100000.))];
            measured.height.max(size * 1.4 + 12.).ceil()
        }).collect();
        frame(caption, 10., 10., image_width, caption_size.height.ceil());
        let image_y = 20. + caption_size.height.ceil();
        frame(picture, 10., image_y, image_width, image_height);
        let beside = image_width + 10. + button_width <= available;
        let action_y = if beside {
            image_y
        } else {
            image_y + image_height + 10.
        };
        let mut action_bottom = action_y;
        for (button, height) in [about, guide, updates].into_iter().zip(&heights) {
            frame(
                button,
                width - 10. - button_width,
                action_bottom,
                button_width,
                *height,
            );
            action_bottom += height + 10.;
        }
        let intro_y = (image_y + image_height).max(action_bottom - 10.) + 10.;
        let container: Obj = send![&**reading, textContainer];
        let _: () = send![&*container,setContainerSize:NSSize::new(available,f64::MAX)];
        frame(reading, 10., intro_y, available, 1.);
        let layout: Obj = send![&**reading, layoutManager];
        let _: () = send![&*layout,ensureLayoutForTextContainer:&*container];
        let used: NSRect = send![&*layout,usedRectForTextContainer:&*container];
        frame(
            reading,
            10.,
            intro_y,
            available,
            used.size.height.ceil().max(1.),
        );
        let needed = intro_y + used.size.height.ceil() + 10.;
        let current: NSRect = send![self, frame];
        if (current.size.width - width).abs() > 0.1 || (current.size.height - needed).abs() > 0.1 {
            let _: () = send![self,setFrameSize:NSSize::new(width,needed)];
        }
    }
}

#[derive(Default)]
pub struct GuideState {
    snapshot: OnceCell<Arc<Snapshot>>,
    font: Cell<f64>,
    scroll: OnceCell<Obj>,
    text: OnceCell<Obj>,
    close: OnceCell<Obj>,
    key: Cell<Option<(u64, u64, u64)>>,
    error: RefCell<Option<Message>>,
}
define_class!(
 #[unsafe(super(objc2_app_kit::NSView))] #[thread_kind=MainThreadOnly] #[ivars=GuideState]
 pub struct GuideView;
 unsafe impl NSObjectProtocol for GuideView {}
 impl GuideView {
  #[unsafe(method(isFlipped))] fn flipped(&self)->bool{true}
  #[unsafe(method(layout))] fn layout(&self){
   let _:()=send![super(self),layout];let bounds=self.bounds();let close=self.ivars().close.get().unwrap();let _:()=send![&**close,sizeToFit];let natural:NSRect=send![&**close,frame];let h=natural.size.height.max(self.ivars().font.get()*1.4+12.);let w=(natural.size.width+20.).min(bounds.size.width-20.);
   frame(close,bounds.size.width-w-10.,bounds.size.height-h-10.,w,h);let scroll=self.ivars().scroll.get().unwrap();frame(scroll,10.,10.,(bounds.size.width-20.).max(1.),(bounds.size.height-h-30.).max(1.));let _:()=send![&**scroll,tile];
   let clip:Obj=send![&**scroll,contentView];let visible:NSRect=send![&*clip,bounds];let snapshot=self.ivars().snapshot.get().unwrap();let key=(visible.size.width.to_bits(),self.ivars().font.get().to_bits(),snapshot.revision);
   if self.ivars().key.replace(Some(key))!=Some(key){match guide_render::markdown(&snapshot.guide,(visible.size.width-20.).max(1.),self.ivars().font.get()){Ok(doc)=>{guide_render::install(self.ivars().text.get().unwrap(),&doc,visible.size.width);},Err(error)=>{*self.ivars().error.borrow_mut()=Some(error);}}}
  }
 }
);
impl GuideView {
    fn new(
        main: objc2::MainThreadMarker,
        snapshot: Arc<Snapshot>,
        font: f64,
        target: &AnyObject,
    ) -> Retained<Self> {
        let this = Self::alloc(main).set_ivars(GuideState::default());
        let this: Retained<Self> =
            send![super(this),initWithFrame:NSRect::new(NSPoint::ZERO,NSSize::new(720.,500.))];
        let _: () = send![&*this,setAutoresizingMask:18usize];
        this.ivars().font.set(font);
        let close = button(
            &snapshot.render(&msg!("mac.ui.close", "Close")),
            target,
            sel!(closeGuide:),
        );
        set_font(&close, font);
        let _: () = send![&*close,setKeyEquivalent:&*text("\u{1b}")];
        let reading = guide_render::text_view();
        let scroll = new("NSScrollView");
        let _: () = send![&*scroll,setHasVerticalScroller:true];
        let _: () = send![&*scroll,setHasHorizontalScroller:true];
        let _: () = send![&*scroll,setDocumentView:&*reading];
        add(&this, &scroll);
        add(&this, &close);
        this.ivars().snapshot.set(snapshot).ok();
        this.ivars().scroll.set(scroll).ok();
        this.ivars().text.set(reading).ok();
        this.ivars().close.set(close).ok();
        this
    }
}

#[cfg(test)]
#[path = "help_ui_tests.rs"]
mod tests;
#[cfg(test)]
#[allow(dead_code)]
pub fn verify() {
    tests::verify();
}

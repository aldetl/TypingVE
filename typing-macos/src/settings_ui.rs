//! Native Settings; language and input-access observations have independent owners.
use crate::{input::Runtime, language, profile_controls::*, startup};
use objc2::{DefinedClass, MainThreadOnly, define_class, rc::Retained, runtime::AnyObject, sel};
use objc2_foundation::{NSObject, NSObjectProtocol};
use std::{
    cell::{OnceCell, RefCell},
    rc::Rc,
};
use typing_core::{Message, msg};
#[derive(Default)]
pub struct TimeoutState {
    field: OnceCell<Obj>,
    stepper: OnceCell<Obj>,
    unit: OnceCell<Obj>,
}
define_class!(
 #[unsafe(super(objc2_app_kit::NSView))] #[thread_kind=MainThreadOnly] #[ivars=TimeoutState]
 struct TimeoutView;
 unsafe impl NSObjectProtocol for TimeoutView {}
 impl TimeoutView {
  #[unsafe(method(sizeToFit))] fn fit(&self) {
   let field=self.ivars().field.get().unwrap();let stepper=self.ivars().stepper.get().unwrap();let unit=self.ivars().unit.get().unwrap();
   let font:Obj=send![&**field,font];let measure=label("00000");let _:()=send![&*measure,setFont:&*font];let _:()=send![&*measure,sizeToFit];
   let measured:objc2_foundation::NSRect=send![&*measure,frame];let cell:Obj=send![&**field,cell];let field_size:objc2_foundation::NSSize=send![&*cell,cellSize];
   let _:()=send![&**stepper,sizeToFit];let step_size:objc2_foundation::NSRect=send![&**stepper,frame];let _:()=send![&**unit,sizeToFit];let unit_size:objc2_foundation::NSRect=send![&**unit,frame];
   let parent:Option<Obj>=send![self,superview];let clip=parent.and_then(|parent|{let clip:Option<Obj>=send![&*parent,superview];clip});
   let available=clip.map(|clip|{let bounds:objc2_foundation::NSRect=send![&*clip,bounds];(bounds.size.width-20.).max(60.)}).unwrap_or(620.);
   let width=(measured.size.width+16.).max(52.).min((available-4.-step_size.size.width-10.-unit_size.size.width).max(52.));
   let wrapped=width+4.+step_size.size.width+10.+unit_size.size.width>available;
   let height=field_size.height.max(step_size.size.height).max(if wrapped {0.} else {unit_size.size.height});
   frame(field,0.,(height-field_size.height)/2.,width,field_size.height);
   frame(stepper,width+4.,(height-step_size.size.height)/2.,step_size.size.width,step_size.size.height);
   let (unit_x,unit_y,total_width,total_height)=if wrapped {(0.,0.,(width+4.+step_size.size.width).max(unit_size.size.width),height+10.+unit_size.size.height)}else{(width+4.+step_size.size.width+10.,(height-unit_size.size.height)/2.,width+4.+step_size.size.width+10.+unit_size.size.width,height)};
   if wrapped {frame(field,0.,unit_size.size.height+10.+(height-field_size.height)/2.,width,field_size.height);frame(stepper,width+4.,unit_size.size.height+10.+(height-step_size.size.height)/2.,step_size.size.width,step_size.size.height);}
   frame(unit,unit_x,unit_y,unit_size.size.width,unit_size.size.height);
   let _:()=send![self,setFrameSize:objc2_foundation::NSSize::new(total_width,total_height)];
  }
 }
);
impl TimeoutView {
    fn new(main: objc2::MainThreadMarker, field: Obj, stepper: Obj, unit: Obj) -> Retained<Self> {
        let this = Self::alloc(main).set_ivars(TimeoutState::default());
        let this: Retained<Self> = send![super(this), init];
        for control in [&field, &stepper, &unit] {
            add(&this, control);
        }
        this.ivars().field.set(field).ok();
        this.ivars().stepper.set(stepper).ok();
        this.ivars().unit.set(unit).ok();
        let _: () = send![&*this, sizeToFit];
        this
    }
}
#[derive(Default)]
pub struct SettingsState {
    view: OnceCell<Obj>,
    popup: OnceCell<Obj>,
    error: OnceCell<Obj>,
    access: OnceCell<Obj>,
    posting: OnceCell<Obj>,
    access_error: OnceCell<Obj>,
    access_operation: RefCell<Option<Message>>,
    cursor_check: OnceCell<Obj>,
    cursor_error: OnceCell<Obj>,
    shortcut_value: OnceCell<Obj>,
    shortcut_record: OnceCell<Obj>,
    shortcut_clear: OnceCell<Obj>,
    shortcut_error: OnceCell<Obj>,
    auto_check: OnceCell<Obj>,
    timeout: OnceCell<Obj>,
    stepper: OnceCell<Obj>,
    auto_error: OnceCell<Obj>,
    ids: RefCell<Vec<String>>,
    operation: RefCell<Option<Message>>,
    startup: OnceCell<startup::Controller>,
    startup_check: OnceCell<Obj>,
    startup_status: OnceCell<Obj>,
    startup_read: std::cell::Cell<Option<std::time::Instant>>,
}
define_class!(
 #[unsafe(super(NSObject))] #[thread_kind=MainThreadOnly] #[ivars=SettingsState]
 pub struct SettingsUi;
 unsafe impl NSObjectProtocol for SettingsUi {}
 impl SettingsUi {
  #[unsafe(method(changeLanguage:))] fn change(&self,_sender:&AnyObject){let index=selected(self.ivars().popup.get().unwrap());let id=self.ivars().ids.borrow().get(index).cloned();if let Some(id)=id{*self.ivars().operation.borrow_mut()=language::select(&id).err();}self.refresh();}
  #[unsafe(method(changeStartup:))] fn change_startup(&self,_sender:&AnyObject){self.ivars().startup.get().unwrap().toggle();self.refresh_startup();}
  #[unsafe(method(openLoginSettings:))] fn open_login_settings(&self,_sender:&AnyObject){self.ivars().startup.get().unwrap().open_settings();}
  #[unsafe(method(openAccessibilitySettings:))] fn open_access_settings(&self,_sender:&AnyObject){
   crate::native::request_access();
   let url:Obj=send![objc2::class!(NSURL),URLWithString:&*text("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")];
   let workspace:Obj=send![objc2::class!(NSWorkspace),sharedWorkspace];
   let opened:bool=send![&*workspace,openURL:&*url];
   *self.ivars().access_operation.borrow_mut()=if opened{None}else{Some(msg!("mac.settings.open_access_error","Unable to open Accessibility settings."))};
   self.tick();
  }
 }
);
impl SettingsUi {
    pub fn new(main: objc2::MainThreadMarker, runtime: Rc<Runtime>) -> Retained<Self> {
        Self::with_startup(
            main,
            runtime,
            startup::Controller::new(Box::new(startup::Native::new())),
        )
    }
    fn with_startup(
        main: objc2::MainThreadMarker,
        _runtime: Rc<Runtime>,
        startup: startup::Controller,
    ) -> Retained<Self> {
        let this = Self::alloc(main).set_ivars(SettingsState::default());
        let this: Retained<Self> = send![super(this), init];
        this.ivars().startup.set(startup).ok();
        let startup_check = message_button(
            msg!("mac.startup.start", "Start at login"),
            &this,
            sel!(changeStartup:),
        );
        let _: () = send![&*startup_check,setButtonType:3usize];
        let _: () = send![&*startup_check,setAllowsMixedState:true];
        let cell: Obj = send![&*startup_check, cell];
        let _: () = send![&*cell,setWraps:true];
        let _: () = send![&*cell,setUsesSingleLineMode:false];
        this.ivars().startup_check.set(startup_check.clone()).ok();
        let startup_status = label("");
        this.ivars().startup_status.set(startup_status.clone()).ok();
        let login_settings = message_button(
            msg!("mac.startup.open_settings", "Open Login Items Settings…"),
            &this,
            sel!(openLoginSettings:),
        );
        let popup = popup(&[]);
        let _: () = send![&*popup,setTarget:&*this];
        let _: () = send![&*popup,setAction:sel!(changeLanguage:)];
        this.ivars().popup.set(popup.clone()).ok();
        let error = label("");
        this.ivars().error.set(error.clone()).ok();
        let access = label("");
        this.ivars().access.set(access.clone()).ok();
        let posting = label("");
        this.ivars().posting.set(posting.clone()).ok();
        let access_error = label("");
        let _: () = send![&*access_error,setHidden:true];
        this.ivars().access_error.set(access_error.clone()).ok();
        let request = message_button(
            msg!(
                "mac.settings.request_access",
                "Open Accessibility Settings…"
            ),
            &this,
            sel!(openAccessibilitySettings:),
        );
        for button in [&login_settings, &request] {
            let cell: Obj = send![&**button, cell];
            let _: () = send![&*cell,setWraps:true];
            let _: () = send![&*cell,setUsesSingleLineMode:false];
        }
        let cursor_check: Obj = send![objc2::class!(NSButton),buttonWithTitle:&*text(""),target:None::<&AnyObject>,action:None::<objc2::runtime::Sel>];
        message_title(
            &cursor_check,
            msg!(
                "mac.cursor.show",
                "Show command-mode indicator near pointer"
            ),
        );
        let _: () = send![&*cursor_check,setButtonType:3usize];
        let _: () = send![&*cursor_check,setEnabled:false];
        let cell: Obj = send![&*cursor_check, cell];
        let _: () = send![&*cell,setWraps:true];
        let _: () = send![&*cell,setUsesSingleLineMode:false];
        let cursor_error = label("");
        let _: () = send![&*cursor_error,setHidden:true];
        this.ivars().cursor_check.set(cursor_check.clone()).ok();
        this.ivars().cursor_error.set(cursor_error.clone()).ok();
        let auto_check: Obj = send![objc2::class!(NSButton),buttonWithTitle:&*text(""),target:None::<&AnyObject>,action:None::<objc2::runtime::Sel>];
        message_title(
            &auto_check,
            msg!("mac.settings.auto_exit", "Auto-exit command mode after"),
        );
        let _: () = send![&*auto_check,setButtonType:3usize];
        let cell: Obj = send![&*auto_check, cell];
        let _: () = send![&*cell,setWraps:true];
        let _: () = send![&*cell,setUsesSingleLineMode:false];
        let _: () = send![&*auto_check,setEnabled:false];
        let timeout = new("NSTextField");
        set_value(&timeout, "5");
        crate::language::bind(
            &timeout,
            crate::language::Field::Accessibility,
            msg!(
                "mac.settings.timeout_label",
                "Inactivity timeout in seconds"
            ),
        );
        let _: () = send![&*timeout,setEnabled:false];
        let stepper = new("NSStepper");
        crate::language::bind(
            &stepper,
            crate::language::Field::Accessibility,
            msg!(
                "mac.settings.timeout_stepper",
                "Increase or decrease inactivity timeout"
            ),
        );
        let _: () = send![&*stepper,setMinValue:f64::from(i32::MIN)];
        let _: () = send![&*stepper,setMaxValue:f64::from(i32::MAX)];
        let _: () = send![&*stepper,setIncrement:1f64];
        let _: () = send![&*stepper,setValueWraps:false];
        let _: () = send![&*stepper,setEnabled:false];
        let duration = TimeoutView::new(
            main,
            timeout.clone(),
            stepper.clone(),
            message_label(msg!("mac.settings.seconds", "seconds")),
        );
        let auto_error = label("");
        let _: () = send![&*auto_error,setHidden:true];
        this.ivars().auto_check.set(auto_check.clone()).ok();
        this.ivars().timeout.set(timeout).ok();
        this.ivars().stepper.set(stepper).ok();
        this.ivars().auto_error.set(auto_error.clone()).ok();
        let shortcut_value = label("");
        let shortcut_record = message_button(
            msg!("mac.shortcut.record", "Record…"),
            &this,
            sel!(changeStartup:),
        );
        let shortcut_clear = message_button(
            msg!("mac.shortcut.clear", "Clear"),
            &this,
            sel!(changeStartup:),
        );
        let shortcut_error = label("");
        let _: () = send![&*shortcut_error,setHidden:true];
        for control in [&shortcut_record, &shortcut_clear] {
            let _: () = send![&**control,setEnabled:false];
        }
        this.ivars().shortcut_value.set(shortcut_value.clone()).ok();
        this.ivars()
            .shortcut_record
            .set(shortcut_record.clone())
            .ok();
        this.ivars().shortcut_clear.set(shortcut_clear.clone()).ok();
        this.ivars().shortcut_error.set(shortcut_error.clone()).ok();
        let content = FlowView::new(
            main,
            vec![
                vec![
                    message_label(msg!("mac.settings.language", "Language:")),
                    popup,
                ],
                vec![error],
                vec![
                    message_label(msg!("mac.shortcut.label", "Enable/disable shortcut:")),
                    shortcut_value,
                    shortcut_record,
                    shortcut_clear,
                ],
                vec![shortcut_error],
                vec![auto_check, duration.into_super().into()],
                vec![auto_error],
                vec![cursor_check],
                vec![cursor_error],
                vec![startup_check],
                vec![startup_status, login_settings],
                vec![access, request],
                vec![posting],
                vec![access_error],
            ],
        );
        content.set_group_gap(9, 20.);
        content.set_group_gap(10, 20.);
        let outer = new("NSScrollView");
        let _: () = send![&*outer,setHasVerticalScroller:true];
        let _: () = send![&*outer,setDocumentView:&*content];
        let _: () = send![&*outer,setAutoresizingMask:18usize];
        frame(&outer, 0., 0., 640., 440.);
        this.ivars().view.set(outer).ok();
        this.shortcut_state(None, None);
        this.refresh();
        this
    }
    pub fn set_shortcut_target(&self, target: &AnyObject) {
        for (control, action) in [
            (
                self.ivars().shortcut_record.get().unwrap(),
                sel!(recordGlobalShortcut:),
            ),
            (
                self.ivars().shortcut_clear.get().unwrap(),
                sel!(clearGlobalShortcut:),
            ),
        ] {
            let _: () = send![&**control,setTarget:target];
            let _: () = send![&**control,setAction:action];
            let _: () = send![&**control,setEnabled:true];
        }
    }
    pub fn shortcut_state(&self, chord: Option<typing_core::Chord>, error: Option<Message>) {
        message_value(
            self.ivars().shortcut_value.get().unwrap(),
            chord
                .map(|c| Message::from(crate::profiles::display_chord(&c.to_string())))
                .unwrap_or(msg!("mac.shortcut.unset", "Not set")),
        );
        message_title(
            self.ivars().shortcut_record.get().unwrap(),
            msg!("mac.shortcut.record", "Record…"),
        );
        let _: () = send![&**self.ivars().shortcut_clear.get().unwrap(),setEnabled:chord.is_some()];
        let empty = error.is_none();
        message_value(
            self.ivars().shortcut_error.get().unwrap(),
            error.unwrap_or_else(|| "".into()),
        );
        let _: () = send![&**self.ivars().shortcut_error.get().unwrap(),setHidden:empty];
        let flow: Obj = send![self.view(), documentView];
        let _: () = send![&*flow,setNeedsLayout:true];
    }
    pub fn shortcut_recording(&self) {
        message_value(
            self.ivars().shortcut_value.get().unwrap(),
            msg!(
                "mac.shortcut.press",
                "Press and release a shortcut; Escape cancels."
            ),
        );
        message_title(
            self.ivars().shortcut_record.get().unwrap(),
            msg!("mac.ui.cancel", "Cancel"),
        );
        let flow: Obj = send![self.view(), documentView];
        let _: () = send![&*flow,setNeedsLayout:true];
        let _: () = send![&*flow, layoutSubtreeIfNeeded];
        let _: () = send![&*flow, displayIfNeeded];
    }
    pub fn set_cursor_target(&self, target: &AnyObject) {
        let control = self.ivars().cursor_check.get().unwrap();
        let _: () = send![&**control,setTarget:target];
        let _: () = send![&**control,setAction:sel!(changeCursorFeedback:)];
        let check = self.ivars().auto_check.get().unwrap();
        let _: () = send![&**check,setTarget:target];
        let _: () = send![&**check,setAction:sel!(changeAutoExit:)];
        for control in [
            self.ivars().timeout.get().unwrap(),
            self.ivars().stepper.get().unwrap(),
        ] {
            let _: () = send![&**control,setTarget:target];
            let _: () = send![&**control,setAction:sel!(changeAutoExit:)];
        }
        let _: () = send![&**self.ivars().timeout.get().unwrap(),setDelegate:target];
    }
    pub fn is_timeout(&self, object: &AnyObject) -> bool {
        std::ptr::eq(object, &**self.ivars().timeout.get().unwrap())
    }
    #[cfg(test)]
    pub fn feedback_controls(&self) -> [Obj; 6] {
        [
            self.ivars().auto_check.get().unwrap().clone(),
            self.ivars().timeout.get().unwrap().clone(),
            self.ivars().stepper.get().unwrap().clone(),
            self.ivars().auto_error.get().unwrap().clone(),
            self.ivars().cursor_check.get().unwrap().clone(),
            self.ivars().cursor_error.get().unwrap().clone(),
        ]
    }
    pub fn requested_auto_exit(&self, sender: &AnyObject) -> Result<(bool, i32), Message> {
        let state: isize = send![&**self.ivars().auto_check.get().unwrap(), state];
        let stepper = self.ivars().stepper.get().unwrap();
        let raw = if std::ptr::eq(sender, &**stepper)
            || std::ptr::eq(sender, &**self.ivars().auto_check.get().unwrap())
        {
            let value: f64 = send![&**stepper, doubleValue];
            value.to_string()
        } else {
            value(self.ivars().timeout.get().unwrap())
        };
        raw.trim()
            .parse::<i32>()
            .map(|seconds| (state == 1, seconds))
            .map_err(|_| {
                msg!(
                    "mac.settings.invalid_timeout",
                    "Enter a whole number of seconds (−2147483648 to 2147483647)."
                )
            })
    }
    pub fn auto_exit_state(
        &self,
        config: &typing_core::Config,
        error: Option<Message>,
        restore: bool,
    ) {
        let _: () = send![&**self.ivars().auto_check.get().unwrap(),setEnabled:true];
        let _: () =
            send![&**self.ivars().auto_check.get().unwrap(),setState:isize::from(config.auto_exit)];
        if restore {
            set_value(
                self.ivars().timeout.get().unwrap(),
                &config.auto_exit_seconds.to_string(),
            );
        }
        let _: () = send![&**self.ivars().stepper.get().unwrap(),setDoubleValue:f64::from(config.auto_exit_seconds)];
        for control in [
            self.ivars().timeout.get().unwrap(),
            self.ivars().stepper.get().unwrap(),
        ] {
            let _: () = send![&**control,setEnabled:config.auto_exit];
        }
        let hidden = error.is_none();
        message_value(
            self.ivars().auto_error.get().unwrap(),
            error.unwrap_or_else(|| "".into()),
        );
        let _: () = send![&**self.ivars().auto_error.get().unwrap(),setHidden:hidden];
        let content: Obj = send![self.view(), documentView];
        let _: () = send![&*content,setNeedsLayout:true];
    }
    pub fn cursor_state(
        &self,
        style: &Result<crate::cursor_feedback::Style, Message>,
        error: Option<Message>,
    ) {
        let control = self.ivars().cursor_check.get().unwrap();
        let _: () = send![&**control,setEnabled:style.is_ok()];
        let checked = style.as_ref().is_ok_and(|s| s.enabled);
        let _: () = send![&**control,setState:isize::from(checked)];
        let error = error.or_else(|| style.as_ref().err().cloned());
        let empty = error.is_none();
        message_value(
            self.ivars().cursor_error.get().unwrap(),
            error.unwrap_or_else(|| "".into()),
        );
        let _: () = send![&**self.ivars().cursor_error.get().unwrap(),setHidden:empty];
        let content: Obj = send![self.view(), documentView];
        let _: () = send![&*content,setNeedsLayout:true];
    }
    pub fn view(&self) -> &AnyObject {
        self.ivars().view.get().unwrap()
    }
    pub fn opened(&self) {
        language::rescan();
        self.refresh();
    }
    pub fn refresh(&self) {
        let (requested, effective, choices) = language::choices();
        let popup = self.ivars().popup.get().unwrap();
        let _: () = send![&**popup, removeAllItems];
        let mut ids = vec!["system".to_owned()];
        let system = language::render(&msg!(
            "mac.settings.system",
            "System default — {language}",
            language = effective
        ));
        let _: () = send![&**popup,addItemWithTitle:&*text(&system)];
        for (id, name) in &choices {
            let name = if choices.iter().filter(|(_, n)| n == name).count() > 1 {
                format!("{name} ({id})")
            } else {
                name.clone()
            };
            let _: () = send![&**popup,addItemWithTitle:&*text(&name)];
            ids.push(id.clone());
        }
        if !ids.iter().any(|id| id.eq_ignore_ascii_case(&requested)) {
            let _: () = send![&**popup,addItemWithTitle:&*text(&language::render(&msg!("mac.settings.unavailable","{id} — unavailable",id=requested.clone())))];
            ids.push(requested.clone());
        }
        choose(
            popup,
            ids.iter()
                .position(|id| id.eq_ignore_ascii_case(&requested))
                .unwrap_or(0),
        );
        *self.ivars().ids.borrow_mut() = ids;
        let notice = self
            .ivars()
            .operation
            .borrow()
            .clone()
            .or_else(language::notice)
            .unwrap_or_else(|| "".into());
        let empty = notice.is_empty();
        message_value(self.ivars().error.get().unwrap(), notice);
        let _: () = send![&**self.ivars().error.get().unwrap(),setHidden:empty];
        self.refresh_startup();
        self.tick();
    }
    fn refresh_startup(&self) {
        let startup = self.ivars().startup.get().unwrap();
        let state = startup.refresh();
        let check = self.ivars().startup_check.get().unwrap();
        let _: () = send![&**check,setState:state.checkbox()];
        let _: () = send![&**check,setEnabled:state.available()];
        message_value(
            self.ivars().startup_status.get().unwrap(),
            startup.message(),
        );
        self.ivars()
            .startup_read
            .set(Some(std::time::Instant::now()));
    }
    pub fn tick(&self) {
        let window: Option<Obj> = send![self.view(), window];
        let visible = window.is_some_and(|window| {
            let shown: bool = send![&*window, isVisible];
            let minimized: bool = send![&*window, isMiniaturized];
            shown && !minimized
        });
        if !visible {
            return;
        }
        if self
            .ivars()
            .startup_read
            .get()
            .is_none_or(|read| read.elapsed() >= std::time::Duration::from_secs(1))
        {
            self.refresh_startup();
        }
        let accessibility = if crate::native::accessibility_trusted() {
            msg!("mac.settings.allowed", "Allowed")
        } else {
            msg!("mac.settings.required", "Required")
        };
        let posting = if crate::native::posting_allowed() {
            msg!("mac.settings.allowed", "Allowed")
        } else {
            msg!("mac.settings.unavailable_access", "Unavailable")
        };
        message_value(
            self.ivars().access.get().unwrap(),
            msg!(
                "mac.settings.access",
                "Accessibility: {accessibility}",
                accessibility = accessibility
            ),
        );
        message_value(
            self.ivars().posting.get().unwrap(),
            msg!(
                "mac.settings.posting",
                "Keyboard posting: {posting}",
                posting = posting
            ),
        );
        let error = self.ivars().access_operation.borrow().clone();
        let empty = error.is_none();
        message_value(
            self.ivars().access_error.get().unwrap(),
            error.unwrap_or_else(|| "".into()),
        );
        let _: () = send![&**self.ivars().access_error.get().unwrap(),setHidden:empty];
    }
    pub fn set_font(&self, size: f64) {
        set_font(self.view(), size);
    }
}

#[cfg(test)]
#[path = "settings_startup_tests.rs"]
mod startup_tests;
#[cfg(test)]
#[allow(dead_code)]
pub fn verify_startup() {
    startup_tests::verify();
}

//! Window-local recording; Caps Lock alone uses filtered HID observation while focused.
//! Ordinary-key recording requires no global capture or input permission.
use crate::profile_controls::*;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadOnly, define_class, sel};
use objc2_foundation::{NSObject, NSObjectProtocol};
use std::cell::{Cell, OnceCell, RefCell};
use typing_core::{Message, msg};
#[derive(Default)]
pub struct Recording {
    pub shared: OnceCell<std::sync::Arc<crate::input::Shared>>,
    pub fields: RefCell<Vec<Obj>>,
    pub buttons: RefCell<Vec<Obj>>,
    pub confirm: RefCell<Option<Obj>>,
    running: Cell<bool>,
    pub diagnostic: RefCell<Option<Obj>>,
    pub kind: RefCell<Option<Obj>>,
    pub actions: RefCell<Option<Obj>>,
    pub action_controls: RefCell<Vec<Obj>>,
    pub parameter_controls: RefCell<Vec<Obj>>,
}
define_class!(
 #[unsafe(super(NSObject))] #[thread_kind=MainThreadOnly] #[ivars=Recording]
 pub struct RecordTarget;
 unsafe impl NSObjectProtocol for RecordTarget {}
 impl RecordTarget {
  #[unsafe(method(confirm:))] fn accept(&self,_sender:&AnyObject){if self.ivars().running.get(){return;}let app:Obj=send![objc2::class!(NSApplication),sharedApplication];let _:()=send![&*app,stopModalWithCode:1000isize];}
  #[unsafe(method(windowShouldClose:))] fn close(&self,sender:&AnyObject)->bool{let _:()=send![self,cancel:sender];false}
  #[unsafe(method(parametersChanged:))] fn changed(&self,_sender:&AnyObject){self.update_parameters();}
  #[unsafe(method(cancel:))] fn cancel(&self,_sender:&AnyObject){self.ivars().running.set(false);let app:Obj=send![objc2::class!(NSApplication),sharedApplication];let _:()=send![&*app,stopModalWithCode:1001isize];}

  #[unsafe(method(record:))] fn record(&self,sender:&AnyObject){
   if self.ivars().running.replace(true){self.ivars().running.set(false);return;}
   let index:isize=send![sender,tag];let index=index as usize;
   for b in self.ivars().buttons.borrow().iter(){let tag:isize=send![&**b,tag];let _:()=send![&**b,setEnabled:tag as usize==index];}
   if let Some(c)=self.ivars().confirm.borrow().as_ref(){let _:()=send![&**c,setEnabled:false];}
   message_title(sender,msg!("mac.ui.stop_recording","Stop recording"));
   let app:Obj=send![objc2::class!(NSApplication),sharedApplication];let window:Option<Obj>=send![sender,window];
   let held:u64=send![objc2::class!(NSEvent),modifierFlags];
   if held&crate::native::MODIFIERS!=0{self.ivars().running.set(false);self.message(&msg!("mac.ui.release_modifiers_before_recording","Release modifiers before recording."));message_title(sender,if index==0{msg!("mac.ui.record_trigger","Record trigger")}else{msg!("mac.ui.record_output","Record output")});for b in self.ivars().buttons.borrow().iter(){let _:()=send![&**b,setEnabled:true];}if let Some(c)=self.ivars().confirm.borrow().as_ref(){let _:()=send![&**c,setEnabled:true];}return;}
   let generation=self.ivars().shared.get().unwrap().lock().generation;
   let controls=self.ivars().fields.borrow().iter().cloned().chain(self.ivars().kind.borrow().iter().cloned()).chain(self.ivars().actions.borrow().iter().cloned()).collect::<Vec<_>>();
   for control in &controls{let _:()=send![&**control,setEnabled:false];}
   if let Some(window)=&window{let _:bool=send![&**window,makeFirstResponder:None::<&AnyObject>];}
   let focus:Option<Obj>=window.as_ref().and_then(|w|send![&**w,firstResponder]);
   self.message(&msg!("mac.ui.press_and_release_a_key_or_shortcut_escape_and_return","Press and release a key or shortcut. Escape and Return are recordable."));
   let mut result=msg!("mac.ui.recording_cancelled_the_field_is_unchanged","Recording cancelled; the field is unchanged.");
   let mut recorder=typing_host::profiles::Recorder::default();
   let shared=self.ivars().shared.get().unwrap();
   let caps=if shared.lock().session.target==typing_host::Lifecycle::Enable { shared.caps.recording_while(|| shared.lock().generation!=generation || !self.ivars().running.get() || !send![&*app,isActive] || !window.as_ref().is_some_and(|w|send![&**w,isKeyWindow])) } else { Err(msg!("mac.recording.disabled", "Enable keyboard handling before recording Caps Lock.")) };

   while self.ivars().running.get(){
    if self.ivars().shared.get().unwrap().lock().generation!=generation{break;}
    let active:bool=send![&*app,isActive];let visible=window.as_ref().is_some_and(|w|send![&**w,isKeyWindow]);if !active||!visible{break;}
    if let Ok(caps)=&caps {
        let mut recorded=None;
        for (down,cancelled) in caps.take() {
            if cancelled { result=msg!("mac.caps.control", "Cannot read or preserve Caps Lock state. Check input access, then Enable again.");self.ivars().running.set(false); break; }
            recorder.input(typing_core::Key::CAPS_LOCK,down);
            if recorder.released() { recorded=recorder.chord.take(); if let Some(error)=recorder.error.take(){result=error;self.ivars().running.set(false);} }

        }
        if let Some(chord)=recorded { set_value(&self.ivars().fields.borrow()[index],&crate::profiles::display_chord(&chord));result=msg!("mac.ui.shortcut_recorded","Shortcut recorded.");break; }
    }
    let date:Obj=send![objc2::class!(NSDate),dateWithTimeIntervalSinceNow:0.1f64];
    let event:Option<Obj>=send![&*app,nextEventMatchingMask:u64::MAX,untilDate:&*date,inMode:objc2_foundation::NSDefaultRunLoopMode,dequeue:true];
    let Some(event)=event else{continue;};let kind:usize=send![&*event,type];
    if matches!(kind,10..=12){let code:u16=send![&*event,keyCode];let flags:u64=send![&*event,modifierFlags];
     let repeat:bool=if kind==10{send![&*event,isARepeat]}else{false};if repeat{result=msg!("mac.ui.release_held_keys_before_recording","Release held keys before recording.");break;}
     let down=kind==10 || kind==12 && flags&crate::capture::side_mask(code)!=0;
     if kind==12 && code==255 {continue;} // Native lock-state notification, not a physical key.
     if code==57 {
         match &caps { Ok(_)=>{if let Err(error)=shared.caps.correct(true){result=error;break;}}, Err(error)=>{result=error.clone();break;} }
         continue;
     }
     let key=crate::capture::key(code);if key==typing_core::Key::NONE{result=msg!("mac.ui.this_key_cannot_be_recorded_on_mac","This key cannot be recorded on Mac.");break;}
     recorder.input(key,down);
     if recorder.released(){if let Some(chord)=recorder.chord.take(){set_value(&self.ivars().fields.borrow()[index],&crate::profiles::display_chord(&chord));result=msg!("mac.ui.shortcut_recorded","Shortcut recorded.");break;}else if let Some(error)=recorder.error.take(){result=error;break;}}
    }else{let _:()=send![&*app,sendEvent:&*event];let current:Option<Obj>=window.as_ref().and_then(|w|send![&**w,firstResponder]);if current.as_ref().map(Retained::as_ptr)!=focus.as_ref().map(Retained::as_ptr){break;}}
   }
   if let Ok(caps)=&caps {while caps.held() {
       self.message(&msg!("mac.caps.release", "Release Caps Lock, then choose Enable or Disable to finish keyboard cleanup."));
       if !crate::native::caps::physical_access() {result=msg!("mac.caps.physical", "Cannot observe physical Caps Lock. Allow Input Monitoring, then Enable again, or use a profile with Left Option only.");break;}
       let date:Obj=send![objc2::class!(NSDate),dateWithTimeIntervalSinceNow:0.1f64];
       let event:Option<Obj>=send![&*app,nextEventMatchingMask:u64::MAX,untilDate:&*date,inMode:objc2_foundation::NSDefaultRunLoopMode,dequeue:true];
       if let Some(event)=event {let _:()=send![&*app,sendEvent:&*event];}
   }}
   for control in &controls{let _:()=send![&**control,setEnabled:true];}
   self.message(&result);
   self.ivars().running.set(false);message_title(sender,if index==0{msg!("mac.ui.record_trigger","Record trigger")}else{msg!("mac.ui.record_output","Record output")});
   for b in self.ivars().buttons.borrow().iter(){let _:()=send![&**b,setEnabled:true];}
   if let Some(c)=self.ivars().confirm.borrow().as_ref(){let _:()=send![&**c,setEnabled:true];}
  }
 }
);
impl RecordTarget {
    pub fn new(
        main: objc2::MainThreadMarker,
        fields: Vec<Obj>,
        shared: std::sync::Arc<crate::input::Shared>,
    ) -> Retained<Self> {
        let this = Self::alloc(main).set_ivars(Recording::default());
        let this: Retained<Self> = send![super(this), init];
        this.ivars().shared.set(shared).ok();
        *this.ivars().fields.borrow_mut() = fields;
        this
    }
    pub fn button(&self, index: usize) -> Obj {
        let b = message_button(
            if index == 0 {
                msg!("mac.ui.record_trigger", "Record trigger")
            } else {
                msg!("mac.ui.record_output", "Record output")
            },
            self,
            sel!(record:),
        );
        let _: () = send![&*b,setTag:index as isize];
        self.ivars().buttons.borrow_mut().push(b.clone());
        b
    }
    pub fn confirm(&self, b: Obj) {
        *self.ivars().confirm.borrow_mut() = Some(b);
    }
}

impl RecordTarget {
    fn message(&self, message: &Message) {
        if let Some(label) = self.ivars().diagnostic.borrow().as_ref() {
            message_value(label, message.clone());
            let parent: Option<Obj> = send![&**label, superview];
            if let Some(parent) = parent {
                let _: () = send![&*parent,setNeedsLayout:true];
            }
        }
    }
    pub fn update_parameters(&self) {
        let mode = self
            .ivars()
            .kind
            .borrow()
            .as_ref()
            .is_some_and(|kind| selected(kind) == 0);
        let parameter = self
            .ivars()
            .actions
            .borrow()
            .as_ref()
            .is_some_and(|action| matches!(selected(action), 20 | 21));
        for control in self.ivars().action_controls.borrow().iter() {
            let _: () = send![&**control,setHidden:mode];
        }
        for control in self.ivars().parameter_controls.borrow().iter() {
            let _: () = send![&**control,setHidden:mode||!parameter];
        }
        if let Some(record) = self.ivars().parameter_controls.borrow().get(2) {
            let count = self
                .ivars()
                .actions
                .borrow()
                .as_ref()
                .is_some_and(|action| selected(action) == 21);
            let _: () = send![&**record,setHidden:mode||!parameter||count];
        }
        if let Some(label) = self.ivars().parameter_controls.borrow().first() {
            message_value(
                label,
                if self
                    .ivars()
                    .actions
                    .borrow()
                    .as_ref()
                    .is_some_and(|action| selected(action) == 21)
                {
                    msg!("mac.ui.count", "Count")
                } else {
                    msg!("mac.ui.shortcut", "Shortcut")
                },
            );
        }
        if let Some(label) = self.ivars().diagnostic.borrow().as_ref() {
            let parent: Option<Obj> = send![&**label, superview];
            if let Some(parent) = parent {
                let _: () = send![&*parent,setNeedsLayout:true];
            }
        }
    }
}

#[cfg(test)]
#[allow(dead_code)]
pub fn verify() {
    let main = objc2::MainThreadMarker::new().unwrap();
    let runtime = crate::input::Runtime::new("/nonexistent".into());
    let field = field("unchanged");
    let recorder = RecordTarget::new(main, vec![field.clone()], runtime.observations());
    let button = recorder.button(0);
    let content = FlowView::new(main, vec![vec![field.clone(), button.clone()]]);
    let window = new("NSWindow");
    let _: () = send![&*window,setStyleMask:11usize];
    let _: () = send![&*window,setReleasedWhenClosed:false];
    let _: () = send![&*window,setContentSize:objc2_foundation::NSSize::new(640.,200.)];
    let _: () = send![&*window,setContentView:&*content];
    let app: Obj = send![objc2::class!(NSApplication), sharedApplication];
    let _: () = send![&*app,activateIgnoringOtherApps:true];
    let _: () = send![&*window,makeKeyAndOrderFront:None::<&AnyObject>];
    unsafe {
        crate::native::CFRunLoopRunInMode(crate::native::kCFRunLoopDefaultMode, 0.1, false);
    }
    let active: bool = send![&*app, isActive];
    let key: bool = send![&*window, isKeyWindow];
    assert!(
        active && key,
        "recording fixture needs foreground ownership (active={active}, key={key})"
    );
    let number: isize = send![&*window, windowNumber];
    let post = |kind: usize, code: u16, flags: u64| {
        let event: Obj = send![objc2::class!(NSEvent),keyEventWithType:kind,location:objc2_foundation::NSPoint::ZERO,modifierFlags:flags,timestamp:0f64,windowNumber:number,context:None::<&AnyObject>,characters:&*text(""),charactersIgnoringModifiers:&*text(""),isARepeat:false,keyCode:code];
        let _: () = send![&*app,postEvent:&*event,atStart:false];
    };
    for (code, expected) in [(53u16, "Escape"), (36, "Enter")] {
        post(12, 255, 0); // Native lock-state notices must not abort recording.
        post(10, code, 0);
        post(11, code, 0);
        let _: () = send![&*recorder,record:&*button];
        assert_eq!(value(&field), expected);
    }
    for (code, bit, expected) in [(58u16, 0x20u64, "Left Option"), (61, 0x40, "Right Option")] {
        post(12, code, (1 << 19) | bit);
        post(12, code, 0);
        let _: () = send![&*recorder,record:&*button];
        assert_eq!(value(&field), expected);
    }
    for (code, bit, expected) in [(55u16, 8u64, "LCommand+C"), (54, 16, "RCommand+C")] {
        post(12, code, (1 << 20) | bit);
        post(10, 8, (1 << 20) | bit);
        post(11, 8, (1 << 20) | bit);
        post(12, code, 0);
        let _: () = send![&*recorder,record:&*button];
        assert_eq!(value(&field), crate::profiles::display_chord(expected));
        let actual = crate::profiles::source_chord(&value(&field))
            .parse::<typing_core::Chord>()
            .unwrap();
        assert_eq!(actual, expected.parse().unwrap());
    }
    let before = value(&field);
    let shared = runtime.observations();
    let interrupt = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(100));
        shared.lock().request(typing_host::Lifecycle::Disable);
        shared.wake.notify_all();
    });
    let _: () = send![&*recorder,record:&*button];
    interrupt.join().unwrap();
    assert_eq!(
        value(&field),
        before,
        "lifecycle interruption must leave the field unchanged"
    );
    assert!(!runtime.observations().lock().session.core.command_mode());
    let _: () = send![&*window,performSelector:sel!(orderOut:),withObject:None::<&AnyObject>,afterDelay:0.1f64];
    let _: () = send![&*recorder,record:&*button];
    assert_eq!(
        value(&field),
        before,
        "focus loss must leave the field unchanged"
    );
    let _: () = send![&*window, close];
    runtime.request(typing_host::Lifecycle::Quit);
    runtime.acknowledge_exit();
    println!(
        "Native local recording preserves Return/Escape and Command sides; lifecycle cancellation preserves the field."
    );
}

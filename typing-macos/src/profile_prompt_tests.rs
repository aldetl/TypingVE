//! Answers only test-owned native alerts while their modal run loop is active.
use crate::profile_controls::*;
use objc2::{DefinedClass, MainThreadOnly, define_class};
use objc2_foundation::{NSObject, NSObjectProtocol, NSTimer};
use std::cell::OnceCell;
#[derive(Default)]
pub struct Choice {
    title: OnceCell<String>,
}
define_class!(
 #[unsafe(super(NSObject))] #[thread_kind=MainThreadOnly] #[ivars=Choice]
 pub struct Prompt;
 unsafe impl NSObjectProtocol for Prompt{}
 impl Prompt{
  #[unsafe(method(answer:))]fn answer(&self,timer:&NSTimer){
   let app:Obj=send![objc2::class!(NSApplication),sharedApplication];let window:Option<Obj>=send![&*app,modalWindow];
   if let Some(window)=window {let view:Obj=send![&*window,contentView];if click(&view,self.ivars().title.get().unwrap()){timer.invalidate();}}
  }
 }
);
fn click(view: &objc2::runtime::AnyObject, title: &str) -> bool {
    if send![view,isKindOfClass:objc2::class!(NSButton)] {
        let t: objc2::rc::Retained<objc2_foundation::NSString> = send![view, title];
        if t.to_string() == title {
            let _: () = send![view,performClick:None::<&objc2::runtime::AnyObject>];
            return true;
        }
    }
    let children: Obj = send![view, subviews];
    let count: usize = send![&*children, count];
    for index in 0..count {
        let child: Obj = send![&*children,objectAtIndex:index];
        if click(&child, title) {
            return true;
        }
    }
    false
}
pub fn choose(title: &str) -> objc2::rc::Retained<Prompt> {
    let p = Prompt::alloc(objc2::MainThreadMarker::new().unwrap()).set_ivars(Choice::default());
    let p: objc2::rc::Retained<Prompt> = send![super(p), init];
    p.ivars().title.set(title.into()).unwrap();
    unsafe {
        let timer = NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(
            0.05,
            &p,
            objc2::sel!(answer:),
            None,
            true,
        );
        objc2_foundation::NSRunLoop::mainRunLoop()
            .addTimer_forMode(&timer, objc2_foundation::NSRunLoopCommonModes);
    }
    p
}

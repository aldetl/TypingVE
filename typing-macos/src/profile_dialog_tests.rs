//! Exercises actual modal selectors and window-local NSEvents on the AppKit thread.
use super::*;
use objc2::{MainThreadOnly, define_class};
use objc2_foundation::{NSObject, NSObjectProtocol, NSTimer};
use std::{
    cell::{Cell, RefCell},
    sync::atomic::{AtomicUsize, Ordering},
};
static SCENARIO: AtomicUsize = AtomicUsize::new(0);
#[derive(Default)]
pub struct DriverState {
    panel: RefCell<Option<Obj>>,
    content: RefCell<Option<objc2::rc::Retained<FlowView>>>,
    record: RefCell<Option<objc2::rc::Retained<crate::profile_record::RecordTarget>>>,
    phase: Cell<usize>,
}
define_class!(
 #[unsafe(super(NSObject))] #[thread_kind=MainThreadOnly] #[ivars=DriverState]
 pub struct Driver;
 unsafe impl NSObjectProtocol for Driver {}
 impl Driver {
  #[unsafe(method(tick:))] fn tick(&self,timer:&NSTimer){self.drive(timer);}
 }
);
pub fn arm(scenario: usize) {
    SCENARIO.store(scenario, Ordering::Relaxed);
}
pub fn start(
    panel: &Obj,
    content: &objc2::rc::Retained<FlowView>,
    record: &objc2::rc::Retained<crate::profile_record::RecordTarget>,
) -> Option<objc2::rc::Retained<Driver>> {
    if SCENARIO.load(Ordering::Relaxed) == 0 {
        return None;
    }
    let d =
        Driver::alloc(objc2::MainThreadMarker::new().unwrap()).set_ivars(DriverState::default());
    let d: objc2::rc::Retained<Driver> = send![super(d), init];
    *d.ivars().panel.borrow_mut() = Some(panel.clone());
    *d.ivars().content.borrow_mut() = Some(content.clone());
    *d.ivars().record.borrow_mut() = Some(record.clone());
    unsafe {
        let timer = NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(
            0.1,
            &d,
            objc2::sel!(tick:),
            None,
            true,
        );
        objc2_foundation::NSRunLoop::mainRunLoop()
            .addTimer_forMode(&timer, objc2_foundation::NSRunLoopCommonModes);
    }
    Some(d)
}
impl Driver {
    fn drive(&self, timer: &NSTimer) {
        let phase = self.ivars().phase.get();
        self.ivars().phase.set(phase + 1);
        let content = self.ivars().content.borrow();
        let content = content.as_ref().unwrap();
        let groups = content.ivars().groups.borrow();
        let record = self.ivars().record.borrow();
        let record = record.as_ref().unwrap();
        let panel = self.ivars().panel.borrow();
        let panel = panel.as_ref().unwrap();
        let app: Obj = send![objc2::class!(NSApplication), sharedApplication];
        if phase == 0 {
            let _: () = send![&*app,activateIgnoringOtherApps:true];
            let _: () = send![&**panel,makeKeyAndOrderFront:None::<&objc2::runtime::AnyObject>];
            set_value(&groups[2][1], "INVALID KEY NAME");
            let _: () = send![&**record,confirm:&*groups[7][0]];
        } else if phase == 1 {
            assert!(
                !value(&groups[6][0]).is_empty(),
                "invalid confirmation must keep the sheet open with a diagnostic"
            );
            let size = if SCENARIO.load(Ordering::Relaxed).is_multiple_of(2) {
                objc2_foundation::NSSize::new(300., 240.)
            } else {
                objc2_foundation::NSSize::new(720., 440.)
            };
            let _: () = send![&**panel,setContentSize:size];
            set_font(
                content,
                if SCENARIO.load(Ordering::Relaxed).is_multiple_of(2) {
                    28.
                } else {
                    13.
                },
            );
            let _: () = send![&**content, layoutSubtreeIfNeeded];
            let _: () = send![&**content, displayIfNeeded];
            let bounds: objc2_foundation::NSRect = send![&**content, bounds];
            let data: objc2::rc::Retained<objc2_foundation::NSData> =
                send![&**content,dataWithPDFInsideRect:bounds];
            let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
                "../target/macos-m6/sheet-{}.pdf",
                SCENARIO.load(Ordering::Relaxed)
            ));
            std::fs::write(path, data.to_vec()).unwrap();
            capture_view(
                content,
                &format!("sheet-{}", SCENARIO.load(Ordering::Relaxed)),
            );
            let confirm: objc2_foundation::NSRect = send![&*groups[7][0], frame];
            let _: bool = send![&**content,scrollRectToVisible:confirm];
            let visible: objc2_foundation::NSRect = send![&**content, visibleRect];
            assert!(
                visible.origin.y + visible.size.height + 1.
                    >= confirm.origin.y + confirm.size.height,
                "Confirm must remain reachable through scrolling"
            );
            set_value(&groups[2][1], "D9");
            let scenario = SCENARIO.load(Ordering::Relaxed);
            if scenario <= 2 {
                choose(&groups[3][1], 1);
            } else {
                let message = if scenario == 3 {
                    typing_core::msg!("command.date", "Date")
                } else {
                    typing_core::msg!("command.time", "Time")
                };
                let title = crate::language::render(&message);
                let _: () = send![&*groups[3][1],selectItemWithTitle:&*text(&title)];
            }
            let _: () = send![&**record,confirm:&*groups[7][0]];
            timer.invalidate();
        } else {
            panic!("modal driver exceeded its steps");
        }
    }
}
#[allow(dead_code)]
pub fn verify() {
    let runtime = crate::input::Runtime::new("/nonexistent".into());
    let document = typing_host::profiles::Document::new("Sheet");
    for scenario in 1..=4 {
        SCENARIO.store(scenario, Ordering::Relaxed);
        let result = edit(None, &document, &runtime, 13., None).unwrap();
        assert_eq!(
            result,
            (
                "modekeys".into(),
                "D9".into(),
                (if scenario <= 2 {
                    "move_right"
                } else if scenario == 3 {
                    "date"
                } else {
                    "time"
                })
                .into(),
                true
            )
        );
    }
    SCENARIO.store(0, Ordering::Relaxed);
    runtime.request(typing_host::Lifecycle::Quit);
    runtime.acknowledge_exit();
    println!("Native Add/Edit validation, modal confirmation and sheet reflow passed.");
}

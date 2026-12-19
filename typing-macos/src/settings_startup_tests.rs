//! Native startup presentation with injected system states; never changes OS registration.
use super::*;
use std::cell::Cell;
#[derive(Default)]
struct Fake {
    state: Cell<isize>,
    reads: Cell<usize>,
    writes: RefCell<Vec<bool>>,
    failure: Cell<bool>,
    opened: Cell<usize>,
}
impl startup::Adapter for Rc<Fake> {
    fn status(&self) -> startup::Status {
        self.reads.set(self.reads.get() + 1);
        startup::Status::from_native(self.state.get())
    }
    fn set_enabled(&self, on: bool) -> Result<(), Message> {
        self.writes.borrow_mut().push(on);
        if self.failure.get() {
            Err("Injected registration failure with a long Unicode path /Users/测试用户/Application Support/TypingVE and a native error that must wrap without hiding the following controls.".into())
        } else {
            self.state.set(if on { 1 } else { 0 });
            Ok(())
        }
    }
    fn open_settings(&self) {
        self.opened.set(self.opened.get() + 1);
    }
}
pub fn verify() {
    let main = objc2::MainThreadMarker::new().unwrap();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../target/macos-m10/ui-{}", std::process::id()));
    std::fs::create_dir_all(root.join("languages")).unwrap();
    for id in ["en", "zh-CN"] {
        std::fs::copy(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join(format!("../resources/languages/{id}.ini")),
            root.join(format!("languages/{id}.ini")),
        )
        .unwrap();
    }
    std::fs::write(root.join("languages/en.md"), language::ENGLISH_GUIDE).unwrap();
    std::fs::write(
        root.join("languages/zh-CN.md"),
        include_str!("../resources/languages/zh-CN.md"),
    )
    .unwrap();
    language::install(language::Adapter {
        resources: root.join("languages"),
        preference: root.join("language.txt"),
        preferred: vec!["en".into()],
    });
    let native = Rc::new(Fake::default());
    let runtime = Rc::new(Runtime::new("/nonexistent".into()));
    let generation = runtime.observations().lock().generation;
    let ui = SettingsUi::with_startup(
        main,
        runtime.clone(),
        startup::Controller::new(Box::new(native.clone())),
    );
    let window = new("NSWindow");
    let _: () = send![&*window,setReleasedWhenClosed:false];
    let _: () = send![&*window,setContentView:ui.view()];
    let _: () = send![&*window,setContentSize:objc2_foundation::NSSize::new(640.,440.)];
    ui.set_font(13.);
    let flow: Retained<FlowView> = send![ui.view(), documentView];
    let _: () = send![&*flow, layoutSubtreeIfNeeded];
    let groups = flow.ivars().groups.borrow();
    let index_of = |control: &Obj| {
        groups
            .iter()
            .position(|group| std::ptr::eq(&*group[0], &**control))
            .unwrap()
    };
    assert!(
        index_of(ui.ivars().auto_check.get().unwrap())
            < index_of(ui.ivars().cursor_check.get().unwrap())
    );
    assert!(
        index_of(ui.ivars().cursor_check.get().unwrap())
            < index_of(ui.ivars().startup_check.get().unwrap())
    );
    let access_index = index_of(ui.ivars().access.get().unwrap());
    for index in [
        index_of(ui.ivars().startup_status.get().unwrap()),
        access_index,
    ] {
        let status: objc2_foundation::NSRect = send![&*groups[index][0], frame];
        let button: objc2_foundation::NSRect = send![&*groups[index][1], frame];
        assert!(
            (status.origin.y + status.size.height / 2. - button.origin.y - button.size.height / 2.)
                .abs()
                < 1.
        );
        assert!((button.origin.x - status.origin.x - status.size.width - 20.).abs() < 1.);
    }
    let action: Option<objc2::runtime::Sel> = send![&*groups[access_index][1], action];
    assert_eq!(action, Some(sel!(openAccessibilitySettings:)));
    drop(groups);
    assert!(!value(ui.ivars().access.get().unwrap()).contains("Keyboard:"));
    let check = ui.ivars().startup_check.get().unwrap();
    assert!(native.writes.borrow().is_empty());
    let _: () = send![&*ui,changeStartup:&*window];
    let state: isize = send![&**check, state];
    assert_eq!(state, 1);
    assert_eq!(*native.writes.borrow(), [true]);
    native.state.set(2);
    ui.refresh_startup();
    let mixed: isize = send![&**check, state];
    assert_eq!(mixed, -1);
    let _: () = send![&*ui,changeStartup:&*window];
    assert_eq!(*native.writes.borrow(), [true, false]);
    native.failure.set(true);
    let _: () = send![&*ui,changeStartup:&*window];
    assert!(
        value(ui.ivars().startup_status.get().unwrap()).contains("Injected registration failure")
    );
    let writes = native.writes.borrow().len();
    for (locale, id) in [("en", "en"), ("zh", "zh-CN")] {
        language::select(id).unwrap();
        ui.refresh();
        assert!(
            value(ui.ivars().startup_status.get().unwrap())
                .contains("Injected registration failure")
        );
        for (name, width, height, font) in [
            ("normal", 640., 440., 13.),
            ("narrow", 240., 160., 13.),
            ("enlarged", 280., 200., 28.),
        ] {
            native.state.set(match name {
                "normal" => 2,
                "narrow" => 99,
                _ => 0,
            });
            ui.refresh_startup();
            ui.set_font(font);
            let _: () = send![&*window,setContentSize:objc2_foundation::NSSize::new(width,height)];
            let _: () = send![ui.view(), layoutSubtreeIfNeeded];
            let content: Obj = send![ui.view(), documentView];
            let _: () = send![&*content,setNeedsLayout:true];
            let _: () = send![&*content, layoutSubtreeIfNeeded];
            let children: Obj = send![&*content, subviews];
            let n: usize = send![&*children, count];
            let bounds: objc2_foundation::NSRect = send![&*content, bounds];
            let mut last_end = 0.;
            for i in 0..n {
                let child: Obj = send![&*children,objectAtIndex:i];
                let hidden: bool = send![&*child, isHidden];
                if hidden {
                    continue;
                }
                let frame: objc2_foundation::NSRect = send![&*child, frame];
                assert!(
                    frame.origin.x >= 9.
                        && frame.origin.x + frame.size.width <= bounds.size.width - 9.
                );
                assert!(frame.origin.y + frame.size.height <= bounds.size.height - 9.);
                if frame.origin.x <= 11. {
                    assert!(frame.origin.y >= last_end, "controls must not overlap");
                }
                last_end = frame.origin.y + frame.size.height;
                if send![&*child,respondsToSelector:sel!(cell)] {
                    let cell: Obj = send![&*child, cell];
                    let measured: objc2_foundation::NSSize = send![&*cell,cellSizeForBounds:objc2_foundation::NSRect::new(objc2_foundation::NSPoint::ZERO,objc2_foundation::NSSize::new(frame.size.width,100000.))];
                    assert!(
                        frame.size.height >= measured.height - 1.,
                        "{locale}/{name}: clipped control {i}"
                    );
                }
            }
            let bottom = objc2_foundation::NSRect::new(
                objc2_foundation::NSPoint::new(10., last_end - 1.),
                objc2_foundation::NSSize::new(1., 1.),
            );
            let _: bool = send![&*content,scrollRectToVisible:bottom];
            let visible: objc2_foundation::NSRect = send![&*content, visibleRect];
            assert!(visible.origin.y + visible.size.height >= last_end - 1.);
            let pdf: Retained<objc2_foundation::NSData> =
                send![&*content,dataWithPDFInsideRect:bounds];
            std::fs::write(
                root.parent()
                    .unwrap()
                    .join(format!("settings-{locale}-{name}.pdf")),
                pdf.to_vec(),
            )
            .unwrap();
            let png: Retained<AnyObject> =
                send![&*content,bitmapImageRepForCachingDisplayInRect:bounds];
            let _: () = send![&*content,cacheDisplayInRect:bounds,toBitmapImageRep:&*png];
            let properties = new("NSDictionary");
            let data: Retained<objc2_foundation::NSData> =
                send![&*png,representationUsingType:4usize,properties:&*properties];
            std::fs::write(
                root.parent()
                    .unwrap()
                    .join(format!("settings-{locale}-{name}.png")),
                data.to_vec(),
            )
            .unwrap();
        }
    }
    assert_eq!(
        native.writes.borrow().len(),
        writes,
        "refresh, layout and language switching must not register"
    );
    native.state.set(99);
    ui.refresh_startup();
    let enabled: bool = send![&**check, isEnabled];
    assert!(!enabled);
    let _: () = send![&*ui,openLoginSettings:&*window];
    assert_eq!(native.opened.get(), 1);
    assert_eq!(native.writes.borrow().len(), writes);
    native.state.set(3);
    native.failure.set(false);
    ui.refresh_startup();
    let enabled: bool = send![&**check, isEnabled];
    assert!(
        enabled,
        "service-not-found permits explicit first registration"
    );
    assert!(value(ui.ivars().startup_status.get().unwrap()).contains(
        if language::snapshot().id == "zh-CN" {
            "未找到服务"
        } else {
            "Service not found"
        }
    ));
    let _: () = send![&*ui,changeStartup:&*window];
    assert!(!value(ui.ivars().startup_status.get().unwrap()).contains("Injected"));
    // The rendered checkbox choice owns intent when System Settings changes it externally.
    let writes = native.writes.borrow().len();
    native.state.set(0);
    let _: () = send![&*ui,changeStartup:&*window];
    assert_eq!(native.writes.borrow().len(), writes);
    let state: isize = send![&**check, state];
    assert_eq!(state, 0);
    native.state.set(1);
    let _: () = send![&*ui,changeStartup:&*window];
    assert_eq!(native.writes.borrow().len(), writes);
    let state: isize = send![&**check, state];
    assert_eq!(state, 1);
    // Poll only a visible window; explicit refresh remains available during initialization.
    let reads = native.reads.get();
    ui.ivars().startup_read.set(None);
    ui.tick();
    assert_eq!(
        native.reads.get(),
        reads,
        "hidden window must not poll startup"
    );
    let _: () = send![&*window,orderFront:None::<&AnyObject>];
    ui.tick();
    assert!(
        native.reads.get() > reads,
        "visible Settings refreshes startup"
    );
    assert_eq!(runtime.observations().lock().generation, generation);
    assert!(!runtime.observations().lock().session.admission);
    let _: () = send![&*window,orderOut:None::<&AnyObject>];
    println!(
        "Native startup Settings passed: confirmed/mixed/unavailable/error states, explicit operations, language/error retention, measured reflow/scrolling and unchanged runtime."
    );
}

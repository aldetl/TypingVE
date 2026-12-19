//! Real registration and local-recording checks; data stays in an isolated fixture.
use super::*;
use std::path::Path;
thread_local! { static FAIL_RELEASES: Cell<usize> = const { Cell::new(0) }; }
unsafe extern "C" fn injected_unregister(reference: Native) -> i32 {
    if FAIL_RELEASES.with(|count| {
        let n = count.get();
        if n > 0 {
            count.set(n - 1);
            true
        } else {
            false
        }
    }) {
        -50
    } else {
        unsafe { UnregisterEventHotKey(reference) }
    }
}
pub fn verify() {
    let main = objc2::MainThreadMarker::new().unwrap();
    let runtime_library = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../target/macos-dev/TypingVE.app/Contents/Frameworks/libinputsim.dylib");
    let runtime = Rc::new(Runtime::new(runtime_library));
    let mut controller = Controller::new(runtime.clone());
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../target/macos-global-shortcut/native-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&root).unwrap();
    let path = root.join("configuration.ini");
    let source =
        "\u{feff}[common]\r\nmode_cursor_tip=on\r\n[profiles]\r\nactive=custom.typing.ini\r\n";
    std::fs::write(&path, source).unwrap();
    let mut application = Application::read(&path).unwrap();
    let old = "Command+Control+Shift+D9".parse::<Chord>().unwrap();
    let replacement = "Command+Control+Shift+D8".parse::<Chord>().unwrap();
    controller.save(&mut application, Some(old)).unwrap();
    let saved = application.source.clone();
    let old_reference = controller.registration.as_ref().unwrap().reference;
    let mut other = Controller::new(runtime.clone());
    assert!(
        other.load(Some(old)).is_err(),
        "exclusive conflict must be reported"
    );
    other.load(Some(replacement)).unwrap();
    assert!(
        controller
            .save(&mut application, Some(replacement))
            .is_err()
    );
    assert_eq!(application.source, saved);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), saved);
    assert_eq!(
        controller.registration.as_ref().unwrap().reference,
        old_reference
    );
    other.stop();
    std::fs::write(&path, format!("{saved}; external change\r\n")).unwrap();
    assert!(
        controller
            .save(&mut application, Some(replacement))
            .is_err(),
        "guarded save conflict"
    );
    assert_eq!(application.source, saved);
    assert_eq!(
        controller.registration.as_ref().unwrap().reference,
        old_reference
    );
    // Failed save released its prepared registration.
    other.load(Some(replacement)).unwrap();
    other.stop();
    std::fs::write(&path, &saved).unwrap();
    assert!(
        controller
            .load(Some("Command+Space".parse().unwrap()))
            .is_err(),
        "default Spotlight shortcut is reserved"
    );
    // Full shutdown removes both registration and Carbon handler, and edits while
    // suspended do not reserve the saved combination. Resume constructs fresh ones.
    controller.suspend().unwrap();
    assert!(controller.registration.is_none() && controller.handler.is_null());
    controller
        .save(&mut application, Some(replacement))
        .unwrap();
    assert!(controller.registration.is_none() && controller.handler.is_null());
    other.load(Some(replacement)).unwrap();
    assert!(controller.resume(Some(replacement)).is_err());
    assert!(controller.registration.is_none() && controller.handler.is_null());
    other.stop();
    controller.resume(Some(replacement)).unwrap();
    assert!(other.load(Some(replacement)).is_err());
    controller.suspend().unwrap();
    controller.save(&mut application, Some(old)).unwrap();
    controller.resume(Some(old)).unwrap();
    // Inject actual native close failures while keeping the OS registrations live.
    controller.unregister = injected_unregister;
    FAIL_RELEASES.with(|count| count.set(2));
    assert!(
        controller
            .save(&mut application, Some(replacement))
            .is_err()
    );
    assert_eq!(application.settings.global_hotkey, Some(replacement));
    assert_eq!(
        controller.pending.len(),
        1,
        "old handle survives a committed replacement"
    );
    assert!(
        other.load(Some(old)).is_err(),
        "old OS registration is still held"
    );
    assert!(controller.suspend().is_err());
    assert!(!controller.native_stopped());
    assert_eq!(controller.pending.len(), 1);
    controller.suspend().unwrap();
    assert!(controller.native_stopped());
    other.load(Some(old)).unwrap();
    other.stop();
    controller.save(&mut application, Some(old)).unwrap();
    controller.resume(Some(old)).unwrap();

    let preceding = application.source.clone();
    let preceding_reference = controller.registration.as_ref().unwrap().reference;
    std::fs::write(&path, format!("{preceding}; external guard conflict\r\n")).unwrap();
    FAIL_RELEASES.with(|count| count.set(2));
    let error = controller
        .save(&mut application, Some(replacement))
        .unwrap_err();
    assert!(
        error.to_string().contains("unregister"),
        "rollback must surface cleanup failure"
    );
    assert_eq!(application.source, preceding);
    assert_eq!(
        controller.registration.as_ref().unwrap().reference,
        preceding_reference
    );
    assert_eq!(
        controller.pending.len(),
        1,
        "failed rollback keeps its prepared handle"
    );
    assert!(other.load(Some(replacement)).is_err());
    assert!(controller.suspend().is_err());
    assert!(!controller.native_stopped());
    controller.suspend().unwrap();
    other.load(Some(replacement)).unwrap();
    other.stop();
    std::fs::write(&path, &preceding).unwrap();
    controller.save(&mut application, Some(old)).unwrap();
    controller.resume(Some(old)).unwrap();
    controller.unregister = UnregisterEventHotKey;
    let app = new_application();
    let _: bool = send![&*app,setActivationPolicy:0isize];
    let window = new("NSWindow");
    let _: () = send![&*window,setStyleMask:15usize];
    let _: () = send![&*window,setReleasedWhenClosed:false];
    title(&window, "TypingVE Global Shortcut Verification");
    let button = button("Record", &app, objc2::sel!(stop:));
    let content: Obj = send![&*window, contentView];
    add(&content, &button);
    frame(&button, 10., 10., 120., 32.);
    let _: () = send![&*window,setContentSize:objc2_foundation::NSSize::new(500.,180.)];
    let _: () = send![&*app,activateIgnoringOtherApps:true];
    let _: () = send![&*window,makeKeyAndOrderFront:None::<&objc2::runtime::AnyObject>];
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while !(send![&*window, isKeyWindow] && send![&*app, isActive])
        && std::time::Instant::now() < deadline
    {
        pump(&app);
    }
    assert!(
        send![&*window, isKeyWindow],
        "recording fixture must own focus"
    );
    for _ in 0..10 {
        pump(&app);
    }
    assert!(
        send![&*app, isActive],
        "recording fixture needs foreground activation"
    );
    let number: isize = send![&*window, windowNumber];
    let post = |kind: usize, code: u16, flags: u64| {
        let event: Obj = send![objc2::class!(NSEvent),keyEventWithType:kind,location:objc2_foundation::NSPoint::ZERO,modifierFlags:flags,timestamp:0f64,windowNumber:number,context:None::<&objc2::runtime::AnyObject>,characters:&*text(""),charactersIgnoringModifiers:&*text(""),isARepeat:false,keyCode:code];
        let _: () = send![&*app,postEvent:&*event,atStart:false];
    };
    post(10, 53, 0);
    post(11, 53, 0);
    assert_eq!(controller.record(&button).unwrap(), None);
    assert_eq!(
        controller.registration.as_ref().unwrap().combination,
        combination(old).unwrap()
    );
    // Wait for our posted Escape release specifically. A general event pump may
    // consume an unrelated window event and leave Escape queued for the next recording.
    let until: Obj = send![objc2::class!(NSDate),dateWithTimeIntervalSinceNow:1f64];
    let released: Option<Obj> = send![&*app,nextEventMatchingMask:1u64<<11,untilDate:&*until,inMode:objc2_foundation::NSDefaultRunLoopMode,dequeue:true];
    let released = released.expect("posted Escape release must be delivered");
    let released_code: u16 = send![&*released, keyCode];
    assert_eq!(released_code, 53);
    post(12, 55, (1 << 20) | 8);
    post(12, 59, (1 << 20) | (1 << 18) | 9);
    post(10, 38, (1 << 20) | (1 << 18) | 9);
    post(11, 38, (1 << 20) | (1 << 18) | 9);
    post(12, 59, (1 << 20) | 8);
    post(12, 55, 0);
    let before = runtime.observations().lock().generation;
    assert_eq!(
        controller.record(&button).unwrap(),
        Some("Command+Control+J".parse().unwrap())
    );
    assert_eq!(
        runtime.observations().lock().generation,
        before,
        "recording cannot toggle"
    );
    let library = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../target/macos-dev/TypingVE.app/Contents/Frameworks/libinputsim.dylib");
    let backend = crate::inputsim::InputSim::load(&library).unwrap();
    let plan = crate::plan::Plan::new(
        &typing_core::Action::Keys {
            keys: old.output_keys().unwrap(),
            count: 1,
            delay: std::time::Duration::ZERO,
        },
        None,
    )
    .unwrap();
    for target in [
        typing_host::Lifecycle::Enable,
        typing_host::Lifecycle::Disable,
    ] {
        assert!(
            send![&*window, isKeyWindow],
            "no native keys outside the fixture"
        );
        assert_eq!(
            crate::native::physical_flags(),
            0,
            "release physical modifiers first"
        );
        let mut output = crate::output::Output::default();
        output
            .execute(
                &plan,
                &mut |key, down, flags| backend.post(key, down, flags, 0x475354455354),
                || !send![&*window, isKeyWindow],
                |_| false,
                || 0,
            )
            .unwrap();
        let expected = if target == typing_host::Lifecycle::Enable {
            "Enabled — typing mode"
        } else {
            "Disabled"
        };
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !runtime.status().contains(expected) && std::time::Instant::now() < deadline {
            pump(&app);
        }
        assert!(
            runtime.status().contains(expected),
            "real registered hotkey must complete {expected}: {}",
            runtime.status()
        );
        // Deliver the native release before a subsequent press.
        for _ in 0..5 {
            pump(&app);
        }
    }
    controller.save(&mut application, None).unwrap();
    assert_eq!(application.source, source);
    assert!(
        Application::read(&path)
            .unwrap()
            .settings
            .global_hotkey
            .is_none()
    );
    other.load(Some(old)).unwrap();
    other.stop();
    let _: () = send![&*window, close];
    runtime.request(typing_host::Lifecycle::Quit);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while runtime.quit_result().is_none() && std::time::Instant::now() < deadline {
        pump(&app);
    }
    assert_eq!(
        runtime.quit_result(),
        Some(None),
        "native cleanup completes"
    );
    runtime.acknowledge_exit();
    let _ = main;
    println!(
        "Native global shortcut passed: exclusive/system conflicts, guarded rollback, prepared-registration cleanup, recording/release/Escape without mode changes, real registered dispatch, full unregistration, injected replacement/rollback cleanup failures and retry, suspended saves, fresh registration, Clear and restart persistence."
    );
}
fn pump(app: &objc2::runtime::AnyObject) {
    let date: Obj = send![objc2::class!(NSDate),dateWithTimeIntervalSinceNow:0.02f64];
    let event: Option<Obj> = send![app,nextEventMatchingMask:u64::MAX,untilDate:&*date,inMode:objc2_foundation::NSDefaultRunLoopMode,dequeue:true];
    if let Some(event) = event {
        let _: () = send![app,sendEvent:&*event];
    }
}

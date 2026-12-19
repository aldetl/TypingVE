//! Cursor Settings integration with the real application owner and isolated user data.
use super::*;
pub fn verify() {
    let main = objc2::MainThreadMarker::new().unwrap();
    let evidence = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/macos-m11");
    let root = evidence.join(format!("ui-{}", std::process::id()));
    let resources = root.join("languages");
    std::fs::create_dir_all(&resources).unwrap();
    for id in ["en", "zh-CN"] {
        std::fs::copy(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join(format!("../resources/languages/{id}.ini")),
            resources.join(format!("{id}.ini")),
        )
        .unwrap();
    }
    crate::language::install(crate::language::Adapter {
        resources,
        preference: root.join("language.txt"),
        preferred: vec!["en".into()],
    });
    let runtime = Rc::new(Runtime::new("/nonexistent".into()));
    let ui = ProfileUi::new(main, root.clone(), runtime.clone(), &label("Help")).unwrap();
    let initial = std::fs::read(root.join("configuration.ini")).unwrap();
    assert!(!String::from_utf8_lossy(&initial).contains("mode_cursor_tip"));
    ui.editor()
        .borrow_mut()
        .document
        .edit(None, "modekeys", "F1", "Left", None)
        .unwrap();
    let draft = ui.editor().borrow().document.text.clone();
    let selected = ui.editor().borrow().application.selected.clone();
    let profile = selected.clone().unwrap();
    let profile_bytes = std::fs::read(&profile).unwrap();
    let generation = runtime.observations().lock().generation;
    runtime.observations().lock().profile_result = Some(Err("Pending profile result".into()));
    let window = new("NSWindow");
    let _: () = send![&*window,setReleasedWhenClosed:false];
    let _: () = send![&*window,setStyleMask:15usize];
    let _: () = send![&*window,setContentView:ui.view()];
    let _: () = send![ui.view(),selectTabViewItemAtIndex:2isize];
    let settings = ui.ivars().settings.get().unwrap();
    let content: Obj = send![settings.view(), documentView];
    let children: Obj = send![&*content, subviews];
    let [auto, timeout, stepper, auto_error, check, error] = settings.feedback_controls();
    let duration: Obj = send![&*timeout, superview];
    let duration_children: Obj = send![&*duration, subviews];
    assert_eq!(value(&timeout), "5");
    set_value(&timeout, "17");
    let notification: Obj = send![objc2::class!(NSNotification),notificationWithName:&*text("NSControlTextDidEndEditingNotification"),object:&*timeout];
    let _: () = send![&*ui,controlTextDidEndEditing:&*notification];
    assert_eq!(
        ui.editor().borrow().application.settings.auto_exit_seconds,
        17
    );
    assert_eq!(
        runtime
            .observations()
            .lock()
            .session
            .core
            .config()
            .auto_exit_seconds,
        17
    );
    // A pending activation must receive the same saved policy without consuming its result.
    runtime.observations().lock().pending_profile = Some(typing_host::profiles::Candidate {
        document: ui.editor().borrow().document.clone(),
        profile: ui.editor().borrow().profile().unwrap(),
        replace_editor: false,
    });
    let _: () = send![&*stepper,setDoubleValue:18f64];
    let _: () = send![&*ui,changeAutoExit:&*stepper];
    assert_eq!(value(&timeout), "18");
    assert_eq!(
        runtime
            .observations()
            .lock()
            .pending_profile
            .as_ref()
            .unwrap()
            .profile
            .config
            .auto_exit_seconds,
        18
    );
    runtime.observations().lock().pending_profile = None;
    let before_invalid = ui.editor().borrow().application.source.clone();
    for invalid in ["", "1.5", "2147483648", "seconds"] {
        set_value(&timeout, invalid);
        let _: () = send![&*ui,changeAutoExit:&*timeout];
        assert!(!send![&*auto_error, isHidden]);
        assert_eq!(ui.editor().borrow().application.source, before_invalid);
        assert_eq!(
            runtime
                .observations()
                .lock()
                .session
                .core
                .config()
                .auto_exit_seconds,
            18
        );
    }
    let _: () = send![&*auto,performClick:None::<&AnyObject>];
    assert!(!send![&*timeout, isEnabled]);
    assert!(!send![&*stepper, isEnabled]);
    assert!(send![&*check, isEnabled]);
    assert!(send![&*auto_error, isHidden]);
    assert_eq!(value(&timeout), "18");
    assert!(
        !runtime
            .observations()
            .lock()
            .session
            .core
            .config()
            .auto_exit
    );
    let _: () = send![&*auto,performClick:None::<&AnyObject>];
    assert!(send![&*timeout, isEnabled]);
    assert!(send![&*stepper, isEnabled]);
    for seconds in [i32::MAX, i32::MIN, 18] {
        set_value(&timeout, &seconds.to_string());
        let _: () = send![&*ui,changeAutoExit:&*timeout];
        assert_eq!(
            runtime
                .observations()
                .lock()
                .session
                .core
                .config()
                .auto_exit_seconds,
            seconds
        );
    }
    let wraps: bool = send![&*stepper, valueWraps];
    assert!(!wraps);
    let title: Retained<NSString> = send![&*check, title];
    assert!(title.to_string().contains("command-mode"));
    assert_eq!(
        {
            let state: isize = send![&*check, state];
            state
        },
        0isize
    );
    assert!(send![&*check, isEnabled]);
    let _: () = send![&*check,performClick:None::<&AnyObject>];
    assert_eq!(
        {
            let state: isize = send![&*check, state];
            state
        },
        1isize
    );
    assert!(
        ui.ivars()
            .cursor
            .get()
            .unwrap()
            .configured_style()
            .unwrap()
            .enabled
    );
    let confirmed = ui.editor().borrow().application.source.clone();
    assert_eq!(
        std::fs::read_to_string(root.join("configuration.ini")).unwrap(),
        confirmed
    );
    assert!(confirmed.contains("mode_cursor_tip=on"));
    let external = format!("{confirmed}; external Unicode change 外部更改 remains intact\n");
    std::fs::write(root.join("configuration.ini"), &external).unwrap();
    set_value(&timeout, "33");
    let _: () = send![&*ui,changeAutoExit:&*timeout];
    assert_eq!(value(&timeout), "18");
    assert!(!send![&*auto_error, isHidden]);
    assert_eq!(
        runtime
            .observations()
            .lock()
            .session
            .core
            .config()
            .auto_exit_seconds,
        18
    );
    let _: () = send![&*check,performClick:None::<&AnyObject>];
    assert_eq!(
        {
            let state: isize = send![&*check, state];
            state
        },
        1isize
    );
    assert!(!send![&*error, isHidden]);
    assert!(value(&error).contains("Cannot save cursor feedback"));
    assert_eq!(ui.editor().borrow().application.source, confirmed);
    assert_eq!(
        std::fs::read_to_string(root.join("configuration.ini")).unwrap(),
        external
    );
    assert!(
        runtime.observations().lock().profile_result.is_some(),
        "feedback actions preserve pending profile results"
    );
    for (locale, id) in [("en", "en"), ("zh", "zh-CN")] {
        runtime.observations().lock().profile_result = Some(Err("Pending profile result".into()));
        crate::language::select(id).unwrap();
        ui.language_changed();
        assert!(
            runtime
                .observations()
                .lock()
                .profile_result
                .take()
                .is_some(),
            "language refresh preserves the pending profile result"
        );
        assert!(!send![&*error, isHidden]);
        assert!(!send![&*auto_error, isHidden]);
        assert!(value(&error).contains(if locale == "en" {
            "Cannot save"
        } else {
            "无法保存"
        }));
        assert!(value(&auto_error).contains(if locale == "en" {
            "Cannot save auto-exit"
        } else {
            "无法保存自动退出"
        }));
        for (name, width, height, font) in [
            ("normal", 640., 440., 13.),
            ("narrow", 240., 160., 13.),
            ("enlarged", 280., 200., 28.),
        ] {
            ui.set_font(font);
            let _: () = send![&*window,setContentSize:objc2_foundation::NSSize::new(width,height)];
            let _: () = send![ui.view(), layoutSubtreeIfNeeded];
            let _: () = send![&*content,setNeedsLayout:true];
            let _: () = send![&*content, layoutSubtreeIfNeeded];
            let bounds: objc2_foundation::NSRect = send![&*content, bounds];
            let count: usize = send![&*children, count];
            let mut end = 0.;
            for i in 0..count {
                let child: Obj = send![&*children,objectAtIndex:i];
                if send![&*child, isHidden] {
                    continue;
                }
                let frame: objc2_foundation::NSRect = send![&*child, frame];
                assert!(
                    frame.origin.x >= 9.
                        && frame.origin.x + frame.size.width <= bounds.size.width - 9.
                );
                if frame.origin.x <= 11. {
                    assert!(
                        frame.origin.y >= end,
                        "{locale}/{name}: overlapping control {i}"
                    );
                }
                end = frame.origin.y + frame.size.height;
                assert!(end <= bounds.size.height - 9.);
                if send![&*child,respondsToSelector:sel!(cell)] {
                    let cell: Obj = send![&*child, cell];
                    let measured: objc2_foundation::NSSize = send![&*cell,cellSizeForBounds:objc2_foundation::NSRect::new(objc2_foundation::NSPoint::ZERO,objc2_foundation::NSSize::new(frame.size.width,100000.))];
                    assert!(
                        frame.size.height >= measured.height - 1.,
                        "{locale}/{name}: clipped {i}"
                    );
                }
            }
            let composite: objc2_foundation::NSRect = send![&*duration, frame];
            let edit: objc2_foundation::NSRect = send![&*timeout, frame];
            let step: objc2_foundation::NSRect = send![&*stepper, frame];
            let unit: Obj = send![&*duration_children,objectAtIndex:2usize];
            let units: objc2_foundation::NSRect = send![&*unit, frame];
            assert!(edit.size.height > 0. && step.size.height > 0.);
            assert!((step.origin.x - edit.size.width - 4.).abs() < 1.);
            assert!(units.origin.x + units.size.width <= composite.size.width);
            let _: bool = send![&*content,scrollRectToVisible:objc2_foundation::NSRect::new(objc2_foundation::NSPoint::new(10.,end-1.),objc2_foundation::NSSize::new(1.,1.))];
            let visible: objc2_foundation::NSRect = send![&*content, visibleRect];
            assert!(visible.origin.y + visible.size.height >= end - 1.);
            let pdf: Retained<objc2_foundation::NSData> =
                send![&*content,dataWithPDFInsideRect:bounds];
            std::fs::write(
                evidence.join(format!("settings-{locale}-{name}.pdf")),
                pdf.to_vec(),
            )
            .unwrap();
            if name == "normal" || name == "enlarged" {
                let png: Retained<AnyObject> =
                    send![&*content,bitmapImageRepForCachingDisplayInRect:bounds];
                let _: () = send![&*content,cacheDisplayInRect:bounds,toBitmapImageRep:&*png];
                let data: Retained<objc2_foundation::NSData> =
                    send![&*png,representationUsingType:4usize,properties:&*new("NSDictionary")];
                std::fs::write(
                    evidence.join(format!("settings-autoexit-{locale}-{name}.png")),
                    data.to_vec(),
                )
                .unwrap();
            }
        }
    }
    runtime.observations().lock().profile_result = Some(Err("Pending profile result".into()));
    // Resolve only the task-created external conflict, then explicitly retry the checkbox.
    std::fs::write(root.join("configuration.ini"), &confirmed).unwrap();
    set_value(&timeout, "19");
    let _: () = send![&*ui,changeAutoExit:&*timeout];
    assert!(send![&*auto_error, isHidden]);
    let _: () = send![&*check,performClick:None::<&AnyObject>];
    assert_eq!(
        {
            let state: isize = send![&*check, state];
            state
        },
        0isize
    );
    assert!(send![&*error, isHidden]);
    assert!(
        !ui.ivars()
            .cursor
            .get()
            .unwrap()
            .configured_style()
            .unwrap()
            .enabled
    );
    assert_eq!(ui.editor().borrow().document.text, draft);
    assert!(ui.editor().borrow().document.dirty());
    assert_eq!(ui.editor().borrow().application.selected, selected);
    assert_eq!(std::fs::read(&profile).unwrap(), profile_bytes);
    assert_eq!(runtime.observations().lock().generation, generation);
    assert!(runtime.observations().lock().profile_result.is_some());
    assert!(!runtime.observations().lock().session.admission);
    let invalid_root = root.join("invalid-appearance");
    let invalid = Editor::load(&invalid_root).unwrap();
    let invalid_source = invalid.application.source + "\n[common]\ntip_radius=999\n";
    std::fs::write(invalid_root.join("configuration.ini"), &invalid_source).unwrap();
    let invalid_runtime = Rc::new(Runtime::new("/nonexistent".into()));
    let invalid_ui = ProfileUi::new(
        main,
        invalid_root.clone(),
        invalid_runtime.clone(),
        &label("Help"),
    )
    .unwrap();
    assert!(
        invalid_ui
            .ivars()
            .cursor
            .get()
            .unwrap()
            .configured_style()
            .is_none()
    );
    assert!(
        invalid_runtime.observations().lock().profile_valid,
        "appearance error must not invalidate a valid keyboard profile"
    );
    let invalid_settings = invalid_ui.ivars().settings.get().unwrap();
    let [_, _, _, _, invalid_check, invalid_error] = invalid_settings.feedback_controls();
    assert!(!send![&*invalid_check, isEnabled]);
    assert!(!send![&*invalid_error, isHidden]);
    assert!(!value(&invalid_error).is_empty());
    assert_eq!(
        std::fs::read_to_string(invalid_root.join("configuration.ini")).unwrap(),
        invalid_source
    );
    invalid_ui.stop_cursor();
    invalid_runtime.request(typing_host::Lifecycle::Quit);
    invalid_runtime.acknowledge_exit();
    ui.stop_cursor();
    let _: () = send![&*window,orderOut:None::<&AnyObject>];
    runtime.request(typing_host::Lifecycle::Quit);
    runtime.acknowledge_exit();
    crate::language::select("en").unwrap();
    println!(
        "Native Settings passed: editable timeout/stepper, independent auto-exit/cursor toggles, validation, live/pending policy, guarded persistence/rollback, retained EN/CN errors and measured normal/narrow/enlarged scrolling; unchanged profile draft, file, pending result and capture generation."
    );
}

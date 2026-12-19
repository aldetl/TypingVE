use super::*;

thread_local! { static DISMISS_MODE: Cell<Option<usize>> = const { Cell::new(None) }; }
thread_local! { pub(super) static BROWSER_RESULT: Cell<Option<bool>> = const { Cell::new(None) }; }
define_class!(
    #[unsafe(super(objc2_foundation::NSObject))] #[thread_kind=MainThreadOnly] #[ivars=usize]
    pub struct UpdateDriver;
    unsafe impl NSObjectProtocol for UpdateDriver {}
    impl UpdateDriver {
        #[unsafe(method(fire:))] fn fire(&self,_timer:&NSTimer) {
            let app:Obj=send![objc2::class!(NSApplication),sharedApplication];
            let panel:Obj=send![&*app,modalWindow];
            match *self.ivars() {
                0 => {
                    let scroll:Obj=send![&*panel,contentView];
                    let view:Obj=send![&*scroll,documentView];
                    let _:()=send![&*view,closeUpdates:None::<&AnyObject>];
                }
                1 => { let _:()=send![&*panel,performClose:None::<&AnyObject>]; }
                _ => { let _:()=send![&*app,abortModal]; }
            }
        }
    }
);
pub fn modal_driver() -> Option<Retained<UpdateDriver>> {
    let mode = DISMISS_MODE.with(Cell::get)?;
    let d = UpdateDriver::alloc(objc2::MainThreadMarker::new().unwrap()).set_ivars(mode);
    let d: Retained<UpdateDriver> = send![super(d), init];
    let timer = unsafe {
        NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(
            0.02,
            &d,
            sel!(fire:),
            None,
            false,
        )
    };
    unsafe {
        objc2_foundation::NSRunLoop::mainRunLoop()
            .addTimer_forMode(&timer, objc2_foundation::NSRunLoopCommonModes);
    }
    Some(d)
}

pub fn verify() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../target/macos-updates-verification");
    std::fs::create_dir_all(&root).unwrap();
    let resources = root.join("languages");
    std::fs::create_dir_all(&resources).unwrap();
    for id in ["en", "zh-CN"] {
        std::fs::copy(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join(format!("../resources/languages/{id}.ini")),
            resources.join(format!("{id}.ini")),
        )
        .unwrap();
    }
    language::install(language::Adapter {
        resources,
        preference: root.join("language.txt"),
        preferred: vec!["en".into()],
    });
    for (locale, id) in [("en", "en"), ("zh", "zh-CN")] {
        language::select(id).unwrap();
        let snapshot = language::snapshot();
        for (name, width, height, font) in [
            ("normal", 560., 330., 13.),
            ("narrow", 240., 160., 13.),
            ("enlarged", 240., 160., 36.),
        ] {
            let view = UpdateView::new(snapshot.clone(), font);
            let scroll = new("NSScrollView");
            let _: () = send![&*scroll,setHasVerticalScroller:true];
            let _: () = send![&*scroll,setDocumentView:&*view];
            frame(&scroll, 0., 0., width, height);
            let panel = new("NSPanel");
            let _: () = send![&*panel,setReleasedWhenClosed:false];
            let _: () = send![&*panel,setStyleMask:11usize];
            let _: () = send![&*panel,setContentSize:NSSize::new(width,height)];
            let _: () = send![&*panel,setContentView:&*scroll];
            let _: () = send![&*panel,makeKeyAndOrderFront:None::<&AnyObject>];
            // Bare test executables and .dev bundles must never contact the feed.
            let _: () = send![&*scroll, tile];
            view.check();
            view.check();
            assert!(view.ivars().development.get());
            assert!(view.ivars().request.borrow().is_none());
            let fixture = br##"{"schema_version":1,"releases":[{"version":"1.6.1-beta","name":"Test fixture","platform":"macos","release_date":"2026-12-18","page_url":"https://xdetail.org/typing/#macos","packages":[{"architecture":"arm64","min_os_version":"26.4","download_url":"https://xdetail.org/downloads/typing/1.6.1-beta/fixture.zip"}]}]}"##;
            let result = updates::discover(
                fixture,
                "1.6.0",
                Platform::Macos,
                Architecture::Arm64,
                OsVersion([26, 4, 0]),
            )
            .unwrap();
            view.present(Ok(result));
            let enabled: bool = send![&*view.controls()[2], isEnabled];
            assert!(enabled);
            BROWSER_RESULT.with(|v| v.set(Some(false)));
            view.launch();
            assert!(
                view.ivars()
                    .result
                    .borrow()
                    .as_ref()
                    .unwrap()
                    .page_url()
                    .is_some()
            );
            let enabled: bool = send![&*view.controls()[2], isEnabled];
            assert!(enabled, "launch failure must allow a separate launch retry");
            BROWSER_RESULT.with(|v| v.set(Some(true)));
            view.launch();
            BROWSER_RESULT.with(|v| v.set(None));
            view.check();
            view.present(Err(crate::update_request::timeout()));
            let contents: Retained<NSString> = send![&*view.controls()[0], string];
            assert!(contents.to_string().contains(env!("CARGO_PKG_VERSION")));
            let _: () = send![&*scroll, layoutSubtreeIfNeeded];
            let _: () = send![&*view, layoutSubtreeIfNeeded];
            let bounds: NSRect = send![&*view, frame];
            let mut bottom = 0.;
            for (i, control) in view.controls().iter().enumerate() {
                let rect: NSRect = send![&**control, frame];
                assert!(
                    rect.origin.x >= 9. && rect.origin.x + rect.size.width <= width - 9.,
                    "{locale}/{name}/{i}: {rect:?}"
                );
                if i > 0 {
                    let cell: Obj = send![&**control, cell];
                    let measured: NSSize = send![&*cell,cellSizeForBounds:NSRect::new(NSPoint::ZERO,NSSize::new(rect.size.width,100000.))];
                    assert!(rect.size.height >= measured.height);
                    assert!(rect.origin.y >= bottom + 9.);
                }
                bottom = rect.origin.y + rect.size.height;
            }
            assert!(bounds.size.height >= bottom + 9.);
            let info = &view.controls()[0];
            let _: () = send![&**info,setSelectedRange:objc2_foundation::NSRange::new(0,5)];
            let range: objc2_foundation::NSRange = send![&**info, selectedRange];
            assert_eq!(range.length, 5);
            let _: () = send![&**info,setSelectedRange:objc2_foundation::NSRange::new(0,0)];
            let content_bounds: NSRect = send![&*view, bounds];
            let bitmap: Obj = send![&*view,bitmapImageRepForCachingDisplayInRect:content_bounds];
            let _: () = send![&*view,cacheDisplayInRect:content_bounds,toBitmapImageRep:&*bitmap];
            let png: Retained<objc2_foundation::NSData> =
                send![&*bitmap,representationUsingType:4usize,properties:&*new("NSDictionary")];
            std::fs::write(root.join(format!("{locale}-{name}.png")), png.to_vec()).unwrap();
            let last: NSRect = send![&*view.controls()[3], frame];
            let _: bool = send![&*view,scrollRectToVisible:NSRect::new(NSPoint::new(last.origin.x,last.origin.y+last.size.height-1.),NSSize::new(1.,1.))];
            let visible: NSRect = send![&*view, visibleRect];
            assert!(
                visible.origin.y + visible.size.height >= last.origin.y + last.size.height - 1.,
                "{locale}/{name}: {last:?} {visible:?}"
            );
            let _: () = send![&*panel,orderOut:None::<&AnyObject>];
        }
    }
    for mode in 0..3 {
        DISMISS_MODE.with(|value| value.set(Some(mode)));
        open(None, 13.);
    }
    DISMISS_MODE.with(|value| value.set(None));
    println!("Close, title-bar close and Quit-style modal abort returned safely.");
    println!(
        "English/Chinese update views: normal/narrow/enlarged wrapping, measured actions, selectable text, scrolling, retry failure and development isolation passed."
    );
    if std::env::var_os("TYPING_MACOS_UPDATE_NETWORK_TEST").is_some() {
        let request = Request::start();
        let deadline = std::time::Instant::now();
        loop {
            if let Some(result) = request.take_result() {
                match result {
                    Ok(bytes) => println!("Native feed request: {} bytes", bytes.len()),
                    Err(error) => println!(
                        "Native feed request returned: {}",
                        language::snapshot().render(&error)
                    ),
                }
                break;
            }
            assert!(deadline.elapsed().as_secs() < 12);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        println!(
            "Native request completed within its bound; transport result is not release/publication qualification."
        );
    }
}

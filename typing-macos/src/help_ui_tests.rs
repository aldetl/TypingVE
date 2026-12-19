//! Native reading, modal, copy, link and reflow scenarios; no external browser dispatch.
use super::*;
use objc2_foundation::{NSData, NSTimer};
thread_local! {
 static SCENARIO:Cell<usize>=const{Cell::new(0)};
 static LINKS:RefCell<Vec<String>>=const{RefCell::new(Vec::new())};
 static FAIL_LINK:Cell<bool>=const{Cell::new(false)};
}
#[derive(Default)]
pub struct DriverState {
    action: RefCell<Option<Box<dyn FnOnce()>>>,
}
define_class!(
 #[unsafe(super(NSObject))] #[thread_kind=MainThreadOnly] #[ivars=DriverState]
 pub struct Driver;
 unsafe impl NSObjectProtocol for Driver {}
 impl Driver {#[unsafe(method(tick:))] fn tick(&self,timer:&NSTimer){timer.invalidate();let action=self.ivars().action.borrow_mut().take();if let Some(action)=action{action();}}}
);
fn schedule(action: impl FnOnce() + 'static) -> Retained<Driver> {
    let d =
        Driver::alloc(objc2::MainThreadMarker::new().unwrap()).set_ivars(DriverState::default());
    let d: Retained<Driver> = send![super(d), init];
    *d.ivars().action.borrow_mut() = Some(Box::new(action));
    unsafe {
        let timer = NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(
            0.02,
            &d,
            sel!(tick:),
            None,
            false,
        );
        objc2_foundation::NSRunLoop::mainRunLoop()
            .addTimer_forMode(&timer, objc2_foundation::NSRunLoopCommonModes);
    }
    d
}
fn content(view: &AnyObject) -> String {
    let s: Retained<NSString> = send![view, string];
    s.to_string()
}
fn assert_fonts(document: &AnyObject, size: f64) {
    let length: usize = send![document, length];
    assert!(length > 0);
    let manager: Obj = send![objc2::class!(NSFontManager), sharedFontManager];
    let mut bold = false;
    let mut index = 0;
    while index < length {
        let mut range = NSRange::new(index, 1);
        let font: Obj =
            send![document,attribute:&*text("NSFont"),atIndex:index,effectiveRange:&mut range];
        let actual: f64 = send![&*font, pointSize];
        assert!(
            (actual - size).abs() < 0.01,
            "run at {index}: {actual} != {size}"
        );
        let family: Retained<NSString> = send![&*font, familyName];
        assert!(!["Segoe UI", "Consolas"].contains(&family.to_string().as_str()));
        let traits: usize = send![&*manager,traitsOfFont:&*font];
        bold |= traits & 2 != 0;
        index = range.location + range.length;
    }
    assert!(bold, "heading/emphasis traits must survive");
}
fn copy_private(view: &AnyObject) {
    let _: () = send![view,setSelectedRange:NSRange::new(0,20)];
    let board: Obj = send![objc2::class!(NSPasteboard), pasteboardWithUniqueName];
    let types: Obj = send![view, writablePasteboardTypes];
    let copied: bool = send![view,writeSelectionToPasteboard:&*board,types:&*types];
    let range: NSRange = send![view, selectedRange];
    assert!(copied, "selection={range:?}, writable={types:?}");
    let selected: Retained<NSString> =
        send![&*board,stringForType:&*text("public.utf8-plain-text")];
    assert_eq!(selected.to_string().encode_utf16().count(), 20);
    let _: () = send![&*board, releaseGlobally];
}
fn capture(view: &AnyObject, name: &str) {
    let bounds: NSRect = send![view, bounds];
    let data: Retained<NSData> = send![view,dataWithPDFInsideRect:bounds];
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../target/macos-help-icon/{name}.pdf"));
    std::fs::write(path, data.to_vec()).unwrap();
    let bitmap: Obj = send![view,bitmapImageRepForCachingDisplayInRect:bounds];
    let _: () = send![view,cacheDisplayInRect:bounds,toBitmapImageRep:&*bitmap];
    let png: Retained<NSData> =
        send![&*bitmap,representationUsingType:4usize,properties:&*new("NSDictionary")];
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../target/macos-help-icon/{name}-native.png"));
    std::fs::write(path, png.to_vec()).unwrap();
}
pub fn drive_guide(panel: &Obj, view: &Retained<GuideView>) -> Option<Retained<Driver>> {
    let scenario = SCENARIO.with(Cell::get);
    if scenario == 0 {
        return None;
    }
    let panel = panel.clone();
    let view = view.clone();
    Some(schedule(move || {
        let size = if scenario % 3 == 2 {
            NSSize::new(280., 240.)
        } else {
            NSSize::new(720., 500.)
        };
        let _: () = send![&*panel,setContentSize:size];
        let _: () = send![&*view,setNeedsLayout:true];
        let _: () = send![&*view, layoutSubtreeIfNeeded];
        let reading = view.ivars().text.get().unwrap();
        let storage: Obj = send![&**reading, textStorage];
        assert_fonts(&storage, view.ivars().font.get());
        let string = content(reading);
        assert!(string.contains("TypingVE"));
        assert!(string.contains(if scenario >= 4 {
            "左 Option"
        } else {
            "Left Option"
        }));
        copy_private(reading);
        let before: NSRange = send![&**reading, selectedRange];
        let _: () = send![&*panel,setContentSize:NSSize::new(size.width+20.,size.height)];
        let _: () = send![&*view,setNeedsLayout:true];
        let _: () = send![&*view, layoutSubtreeIfNeeded];
        let after: NSRange = send![&**reading, selectedRange];
        assert_eq!(before, after, "resize retains selection");
        let scroll = view.ivars().scroll.get().unwrap();
        let clip: Obj = send![&**scroll, contentView];
        let visible: NSRect = send![&*clip, bounds];
        let frame: NSRect = send![&**reading, frame];
        assert!(
            frame.size.height > visible.size.height,
            "full guide remains scrollable"
        );
        let close = view.ivars().close.get().unwrap();
        let close_frame: NSRect = send![&**close, frame];
        assert!(
            close_frame.origin.x >= 9.
                && close_frame.origin.y + close_frame.size.height <= view.bounds().size.height - 9.
        );
        let snapshot = view.ivars().snapshot.get().unwrap().clone();
        let current = language::snapshot();
        language::select(if current.id == "en" { "zh-CN" } else { "en" }).unwrap();
        assert_eq!(
            view.ivars().snapshot.get().unwrap().revision,
            snapshot.revision
        );
        assert_eq!(content(reading), string, "modal keeps opening language");
        capture(&view, &format!("guide-{scenario}"));
        let table_offset = string
            .find(if scenario >= 4 {
                "\n命令模式按键\n"
            } else {
                "\nCommand-mode keys\n"
            })
            .unwrap();
        let table_index = string[..table_offset + 1].encode_utf16().count();
        let style: Obj = send![&*storage,attribute:&*text("NSParagraphStyle"),atIndex:table_index,effectiveRange:std::ptr::null_mut::<NSRange>()];
        let blocks: Obj = send![&*style, textBlocks];
        let count: usize = send![&*blocks, count];
        assert!(count > 0, "RTF table must retain native table structure");
        let _: () = send![&**reading,scrollRangeToVisible:NSRange::new(table_index,1)];
        capture(&view, &format!("guide-{scenario}-table"));
        let _: () =
            send![&**reading,scrollRangeToVisible:NSRange::new(string.encode_utf16().count()-1,1)];
        let visible: NSRect = send![&**reading, visibleRect];
        let bounds: NSRect = send![&**reading, bounds];
        assert!(
            visible.origin.y + visible.size.height >= bounds.size.height - 35.,
            "last guide paragraph remains reachable"
        );
        capture(&view, &format!("guide-{scenario}-bottom"));
        match scenario % 3 {
            1 => {
                let _: () = send![&**close,performClick:None::<&AnyObject>];
            }
            2 => {
                let _: () = send![&*panel,performClose:None::<&AnyObject>];
            }
            _ => {
                let number: isize = send![&*panel, windowNumber];
                let event: Obj = send![objc2::class!(NSEvent),keyEventWithType:10usize,location:NSPoint::ZERO,modifierFlags:0usize,timestamp:0f64,windowNumber:number,context:None::<&AnyObject>,characters:&*text("\u{1b}"),charactersIgnoringModifiers:&*text("\u{1b}"),isARepeat:false,keyCode:53u16];
                let handled: bool = send![&*panel,performKeyEquivalent:&*event];
                assert!(handled, "Escape must dismiss Guide");
            }
        }
    }))
}
pub fn drive_about(alert: &Obj, reading: &Obj) -> Option<Retained<Driver>> {
    let scenario = SCENARIO.with(Cell::get);
    if scenario == 0 {
        return None;
    }
    let alert = alert.clone();
    let reading = reading.clone();
    Some(schedule(move || {
        let body = content(&reading);
        assert!(body.contains(env!("CARGO_PKG_VERSION")));
        let storage: Obj = send![&*reading, textStorage];
        let delegate: Obj = send![&*reading, delegate];
        for target in [WEBSITE, GITHUB] {
            let offset = body.find(target).unwrap();
            let index = body[..offset].encode_utf16().count();
            let link: Obj = send![&*storage,attribute:&*text("NSLink"),atIndex:index,effectiveRange:std::ptr::null_mut::<NSRange>()];
            let handled: bool =
                send![&*delegate,textView:&*reading,clickedOnLink:&*link,atIndex:index];
            assert!(handled);
        }
        let ignored: bool = send![&*delegate,textView:&*reading,clickedOnLink:&*text("https://example.invalid"),atIndex:0usize];
        assert!(ignored);
        assert_eq!(LINKS.with(|v| v.borrow().clone()), [WEBSITE, GITHUB]);
        copy_private(&reading);
        let window: Obj = send![&*alert, window];
        let view: Obj = send![&*window, contentView];
        capture(&view, &format!("about-{scenario}"));
        if scenario == 7 {
            let buttons: Obj = send![&*alert, buttons];
            let close: Obj = send![&*buttons,objectAtIndex:0usize];
            let _: () = send![&*close,performClick:None::<&AnyObject>];
        } else {
            let number: isize = send![&*window, windowNumber];
            let event: Obj = send![objc2::class!(NSEvent),keyEventWithType:10usize,location:NSPoint::ZERO,modifierFlags:0usize,timestamp:0f64,windowNumber:number,context:None::<&AnyObject>,characters:&*text("\u{1b}"),charactersIgnoringModifiers:&*text("\u{1b}"),isARepeat:false,keyCode:53u16];
            let handled: bool = send![&*window,performKeyEquivalent:&*event];
            assert!(handled, "Escape must dismiss About");
        }
    }))
}
pub fn open_link(target: &str) -> Option<bool> {
    if SCENARIO.with(Cell::get) == 0 {
        return None;
    }
    LINKS.with(|l| l.borrow_mut().push(target.into()));
    Some(!FAIL_LINK.with(Cell::get))
}
pub fn verify() {
    let main = objc2::MainThreadMarker::new().unwrap();
    let formatted = guide_render::markdown(
        "# Guide\n\n**bold** and *italic* and `code`\n\n```\n{\\object} 中文 😀\n```",
        300.,
        17.,
    )
    .unwrap();
    assert_fonts(&formatted, 17.);
    let string = content(&formatted);
    assert!(string.contains("{\\object} 中文 😀"));
    let offset = string.find("italic").unwrap();
    let font: Obj = send![&*formatted,attribute:&*text("NSFont"),atIndex:offset,effectiveRange:std::ptr::null_mut::<NSRange>()];
    let manager: Obj = send![objc2::class!(NSFontManager), sharedFontManager];
    let traits: usize = send![&*manager,traitsOfFont:&*font];
    assert!(
        traits & 1 != 0,
        "italic trait must survive native normalization"
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../target/macos-help-icon/native-help");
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
    let window = new("NSWindow");
    let _: () = send![&*window,setReleasedWhenClosed:false];
    let _: () = send![&*window,setContentSize:NSSize::new(640.,440.)];
    let reading = new("NSScrollView");
    let introduction = guide_render::text_view();
    language::bind(
        &introduction,
        language::Field::Text,
        Message::new("mac.help.introduction", "", vec![]),
    );
    let _: () = send![&*reading,setDocumentView:&*introduction];
    let help = HelpUi::new(main, &reading);
    let _: () = send![&*window,setContentView:help.view()];
    let _: () = send![&*window,makeKeyAndOrderFront:None::<&AnyObject>];
    for (locale, id) in [("en", "en"), ("zh", "zh-CN")] {
        language::select(id).unwrap();
        for (name, width, height, font) in [
            ("normal", 640., 440., 13.),
            ("narrow", 240., 160., 13.),
            ("enlarged", 240., 160., 48.),
        ] {
            let _: () = send![&*window,setContentSize:NSSize::new(width,height)];
            help.set_font(font);
            let _: () = send![help.view(), layoutSubtreeIfNeeded];
            let flow: Obj = send![help.view(), documentView];
            let children: Obj = send![&*flow, subviews];
            let mut previous = None;
            for index in 2..5usize {
                let button: Obj = send![&*children,objectAtIndex:index];
                let frame: NSRect = send![&*button, frame];
                let cell: Obj = send![&*button, cell];
                let measured: NSSize = send![&*cell,cellSizeForBounds:NSRect::new(NSPoint::ZERO,NSSize::new(frame.size.width,100000.))];
                assert!(frame.size.height >= measured.height);
                assert!(frame.origin.x >= 9. && frame.origin.x + frame.size.width <= width - 9.);
                if let Some(old) = previous {
                    let old: NSRect = old;
                    assert!(
                        frame.origin.x >= old.origin.x + old.size.width + 9.
                            || frame.origin.y >= old.origin.y + old.size.height + 9.
                    );
                }
                previous = Some(frame);
                let bottom = NSRect::new(
                    NSPoint::new(frame.origin.x, frame.origin.y + frame.size.height - 1.),
                    NSSize::new(frame.size.width, 1.),
                );
                let _: bool = send![&*flow,scrollRectToVisible:bottom];
                let visible: NSRect = send![&*flow, visibleRect];
                assert!(
                    visible.origin.y + visible.size.height
                        >= frame.origin.y + frame.size.height - 1.,
                    "{locale}/{name}/{index}: button={frame:?}, visible={visible:?}"
                );
            }
            let item_frame = |index: usize| -> NSRect {
                let child: Obj = send![&*children,objectAtIndex:index];
                send![&*child, frame]
            };
            let caption = item_frame(0);
            let image = item_frame(1);
            let about = item_frame(2);
            let guide = item_frame(3);
            let updates = item_frame(4);
            let intro = item_frame(5);
            assert!((image.size.width / image.size.height - 1140. / 930.).abs() < 0.001);
            assert!(image.origin.y >= caption.origin.y + caption.size.height + 9.);
            assert!((about.size.width - guide.size.width).abs() < 0.01);
            assert!((updates.size.width - guide.size.width).abs() < 0.01);
            assert!(updates.origin.y >= guide.origin.y + guide.size.height + 9.);
            assert!((about.origin.x + about.size.width - (width - 10.)).abs() < 1.);
            assert!(guide.origin.y >= about.origin.y + about.size.height + 9.);
            if name == "normal" {
                assert!((about.origin.y - image.origin.y).abs() < 1.);
                assert!(about.origin.x >= image.origin.x + image.size.width + 9.);
            } else {
                assert!(about.origin.y >= image.origin.y + image.size.height + 9.);
            }
            assert!(
                intro.origin.y
                    >= (image.origin.y + image.size.height)
                        .max(updates.origin.y + updates.size.height)
                        + 9.
            );
            let bottom = NSRect::new(
                NSPoint::new(intro.origin.x, intro.origin.y + intro.size.height - 1.),
                NSSize::new(1., 1.),
            );
            let _: bool = send![&*flow,scrollRectToVisible:bottom];
            let visible: NSRect = send![&*flow, visibleRect];
            assert!(
                visible.origin.y + visible.size.height >= intro.origin.y + intro.size.height - 1.
            );
            let _: () = send![&*flow,scrollPoint:NSPoint::ZERO];
            capture(help.view(), &format!("help-{locale}-{name}"));
            capture(&flow, &format!("help-{locale}-{name}-full"));
        }
    }
    for scenario in 1..=6 {
        SCENARIO.with(|s| s.set(scenario));
        language::select(if scenario >= 4 { "zh-CN" } else { "en" }).unwrap();
        help.set_font(if scenario % 3 == 0 { 28. } else { 13. });
        help.open_guide();
        assert!(!help.ivars().modal.get());
        assert!(help.ivars().guide.borrow().is_none());
    }
    for (scenario, id, size) in [(7, "en", 13.), (8, "zh-CN", 28.)] {
        SCENARIO.with(|s| s.set(scenario));
        LINKS.with(|l| l.borrow_mut().clear());
        language::select(id).unwrap();
        help.set_font(size);
        help.open_about();
        assert!(!help.ivars().modal.get());
    }
    // Failure follows the same native alert path and leaves the calling surface alive.
    FAIL_LINK.with(|f| f.set(true));
    let _driver = schedule(|| {
        let app: Obj = send![objc2::class!(NSApplication), sharedApplication];
        let modal: Option<Obj> = send![&*app, modalWindow];
        assert!(modal.is_some());
        let _: () = send![&*app,stopModalWithCode:1000isize];
    });
    help.open_link(WEBSITE);
    FAIL_LINK.with(|f| f.set(false));
    SCENARIO.with(|s| s.set(0));
    let _: () = send![&*window,orderOut:None::<&AnyObject>];
    println!(
        "Native Help passed: formatting/Unicode, six Help action layouts, six bilingual Guide table/reflow/copy/close/snapshot cases, two About/link cases and launch-error dismissal."
    );
}

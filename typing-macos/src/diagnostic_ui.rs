//! Visible event history; collection remains foreground-only. Rendering stays off the tap.
use crate::{diagnostics, input::Runtime, profile_controls::*};
use objc2::rc::{Allocated, Retained};
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadOnly, define_class, sel};
use objc2_foundation::{NSObject, NSObjectProtocol, NSString};
use std::{
    cell::{Cell, OnceCell, RefCell},
    rc::Rc,
};
use typing_core::msg;
#[derive(Default)]
pub struct DiagnosticState {
    runtime: OnceCell<Rc<Runtime>>,
    view: OnceCell<Obj>,
    table: OnceCell<Obj>,
    check: OnceCell<Obj>,
    status: OnceCell<Obj>,
    revision: Cell<Option<u64>>,
    rows: RefCell<Vec<[String; 7]>>,
}
define_class!(
    #[unsafe(super(NSObject))] #[thread_kind=MainThreadOnly] #[ivars=DiagnosticState]
    pub struct DiagnosticUi;
    unsafe impl NSObjectProtocol for DiagnosticUi {}
    impl DiagnosticUi {
        #[unsafe(method(numberOfRowsInTableView:))]
        fn count(&self,_table:&AnyObject)->isize{self.ivars().rows.borrow().len() as isize}
        #[unsafe(method(tableView:objectValueForTableColumn:row:))]
        fn cell(&self,_table:&AnyObject,column:&AnyObject,row:isize)->*mut AnyObject{
            let id:Retained<NSString>=send![column,identifier];let index=id.to_string().parse::<usize>().unwrap();let rows=self.ivars().rows.borrow();
            rows.get(row as usize).map(|r|Retained::autorelease_ptr(Retained::into_super(text(&r[index])).into())).unwrap_or(std::ptr::null_mut())
        }
        #[unsafe(method(showEvents:))]
        fn show(&self,_sender:&AnyObject){let enabled:isize=send![&**self.ivars().check.get().unwrap(),state];self.runtime().show_diagnostics(enabled!=0);self.tick();}
        #[unsafe(method(clearEvents:))]
        fn clear(&self,_sender:&AnyObject){self.runtime().clear_diagnostics();self.tick();}
    }
);
impl DiagnosticUi {
    fn runtime(&self) -> &Runtime {
        self.ivars().runtime.get().unwrap()
    }
    pub fn new(main: objc2::MainThreadMarker, runtime: Rc<Runtime>) -> Retained<Self> {
        let this = Self::alloc(main).set_ivars(DiagnosticState::default());
        let this: Retained<Self> = send![super(this), init];
        this.ivars().runtime.set(runtime).ok();
        let check = message_button(
            msg!("mac.ui.show_keyboard_events", "Show keyboard events"),
            &this,
            sel!(showEvents:),
        );
        let _: () = send![&*check,setButtonType:3usize];
        let _: () = send![&*check,setState:0isize];
        this.ivars().check.set(check.clone()).ok();
        let clear = message_button(msg!("mac.ui.clear", "Clear"), &this, sel!(clearEvents:));
        let status = label("");
        this.ivars().status.set(status.clone()).ok();
        let table = new("NSTableView");
        let _: () = send![&*table,setDataSource:&*this];
        let _: () = send![&*table,setColumnAutoresizingStyle:1usize];
        for (i, message) in [
            msg!("mac.ui.event", "Event"),
            msg!("mac.ui.key_code", "Key code"),
            msg!("mac.ui.shift", "Shift"),
            msg!("mac.ui.option", "Option"),
            msg!("mac.ui.control", "Control"),
            msg!("mac.ui.command", "Command"),
            msg!("mac.ui.source", "Source"),
        ]
        .iter()
        .enumerate()
        {
            let heading = crate::language::render(message);
            let alloc: Allocated<AnyObject> = send![objc2::class!(NSTableColumn), alloc];
            let column: Obj = send![alloc,initWithIdentifier:&*text(&i.to_string())];
            let _: () = send![&*column,setTitle:&*text(&heading)];
            let _: () = send![&*column,setEditable:false];
            let _: () = send![&*table,addTableColumn:&*column];
        }
        this.ivars().table.set(table.clone()).ok();
        let scroll = new("NSScrollView");
        let _: () = send![&*scroll,setHasVerticalScroller:true];
        let _: () = send![&*scroll,setHasHorizontalScroller:true];
        let _: () = send![&*scroll,setDocumentView:&*table];
        let content = FlowView::new(main, vec![vec![check, clear], vec![status], vec![scroll]]);
        let outer = new("NSScrollView");
        let _: () = send![&*outer,setHasVerticalScroller:true];
        let _: () = send![&*outer,setDocumentView:&*content];
        let _: () = send![&*outer,setAutoresizingMask:18usize];
        frame(&outer, 0., 0., 640., 440.);
        this.ivars().view.set(outer).ok();
        this.set_font(13.);
        this.tick();
        this
    }
    pub fn view(&self) -> &AnyObject {
        self.ivars().view.get().unwrap()
    }
    pub fn tick(&self) {
        message_value(
            self.ivars().status.get().unwrap(),
            self.runtime().status_message(),
        );
        if let Some(snapshot) = self
            .runtime()
            .diagnostic_snapshot(self.ivars().revision.get())
        {
            self.ivars().revision.set(Some(snapshot.revision));
            let _: () = send![&**self.ivars().check.get().unwrap(),setState:if snapshot.enabled{1isize}else{0}];
            *self.ivars().rows.borrow_mut() = snapshot.events.iter().map(format_event).collect();
            let _: () = send![&**self.ivars().table.get().unwrap(), reloadData];
        }
    }
    pub fn language_changed(&self) {
        self.ivars().revision.set(None);
        self.tick();
    }
    pub fn set_font(&self, size: f64) {
        set_font(self.view(), size);
        let font: Obj = send![objc2::class!(NSFont),systemFontOfSize:size];
        let columns: Obj = send![&**self.ivars().table.get().unwrap(), tableColumns];
        let longest_key = (0..128)
            .map(key_name)
            .chain(["65535".into()])
            .map(|s| measure(&s, size))
            .fold(0f64, f64::max);
        for (i, message) in [
            msg!("mac.ui.event", "Event"),
            msg!("mac.ui.key_code", "Key code"),
            msg!("mac.ui.shift", "Shift"),
            msg!("mac.ui.option", "Option"),
            msg!("mac.ui.control", "Control"),
            msg!("mac.ui.command", "Command"),
            msg!("mac.ui.source", "Source"),
        ]
        .iter()
        .enumerate()
        {
            let heading = crate::language::render(message);
            let column: Obj = send![&*columns,objectAtIndex:i];
            let cell: Obj = send![&*column, dataCell];
            let header: Obj = send![&*column, headerCell];
            let _: () = send![&*cell,setFont:&*font];
            let _: () = send![&*header,setFont:&*font];
            // AppKit's modern header renderer uses attributed text attributes.
            let attributes: Obj = send![objc2::class!(NSDictionary),dictionaryWithObject:&*font,forKey:&*text("NSFont")];
            let allocated: Allocated<AnyObject> = send![objc2::class!(NSAttributedString), alloc];
            let caption: Obj =
                send![allocated,initWithString:&*text(&heading),attributes:&*attributes];
            let _: () = send![&*header,setAttributedStringValue:&*caption];
            let sample = if i == 0 {
                "Flags"
            } else if i == 6 {
                "TypingVE"
            } else {
                "Yes"
            };
            let mut width = measure(&heading, size).max(measure(sample, size));
            if i == 1 {
                width = width.max(longest_key);
            }
            width += 24.;
            let _: () = send![&*column,setMinWidth:width];
            let _: () = send![&*column,setWidth:width];
        }
        let _: () = send![&**self.ivars().table.get().unwrap(),setRowHeight:size*1.4+12.];
        let header: Obj = send![&**self.ivars().table.get().unwrap(), headerView];
        let bounds: objc2_foundation::NSRect = send![&*header, frame];
        let _: () = send![&*header,setFrameSize:objc2_foundation::NSSize::new(bounds.size.width,(size*1.4+12.).ceil())];
        let scroll: Option<Obj> = send![&**self.ivars().table.get().unwrap(), enclosingScrollView];
        if let Some(scroll) = scroll {
            let _: () = send![&*scroll, tile];
        }
    }
}
fn measure(s: &str, size: f64) -> f64 {
    let l = label(s);
    set_font(&l, size);
    let _: () = send![&*l, sizeToFit];
    let rect: objc2_foundation::NSRect = send![&*l, frame];
    rect.size.width
}
fn key_name(code: u16) -> String {
    let key = crate::capture::key(code);
    if key == typing_core::Key::NONE {
        code.to_string()
    } else {
        format!(
            "{} ({code})",
            crate::profiles::display_chord(&key.to_string())
        )
    }
}
fn format_event(event: &diagnostics::Event) -> [String; 7] {
    let yes = |mask| {
        if event.flags & mask != 0 {
            crate::language::render(&msg!("mac.ui.yes", "Yes"))
        } else {
            crate::language::render(&msg!("mac.ui.no", "No"))
        }
    };
    [
        match event.kind {
            10 => crate::language::render(&msg!("mac.ui.down", "Down")),
            11 => crate::language::render(&msg!("mac.ui.up", "Up")),
            _ => crate::language::render(&msg!("mac.ui.flags", "Flags")),
        },
        key_name(event.code),
        yes(1 << 17),
        yes(1 << 19),
        yes(1 << 18),
        yes(1 << 20),
        if event.own {
            crate::language::render(&msg!("mac.ui.typingve", "TypingVE"))
        } else {
            crate::language::render(&msg!("mac.ui.input", "Input"))
        },
    ]
}

#[cfg(test)]
#[allow(dead_code)]
pub fn verify() {
    let main = objc2::MainThreadMarker::new().unwrap();
    let runtime = Rc::new(Runtime::new("/nonexistent".into()));
    let ui = DiagnosticUi::new(main, runtime.clone());
    assert!(ui.ivars().rows.borrow().is_empty());
    runtime.show_diagnostics(true);
    {
        let shared = runtime.observations();
        let mut state = shared.lock();
        for code in 0..1100 {
            state.diagnostics.record(diagnostics::Event {
                kind: 10,
                code,
                flags: (1 << 17) | (1 << 20),
                own: code % 2 == 0,
            });
        }
    }
    ui.tick();
    assert_eq!(ui.ivars().rows.borrow().len(), diagnostics::LIMIT);
    assert_eq!(ui.ivars().rows.borrow()[0][2], "Yes");
    assert_eq!(ui.ivars().rows.borrow()[0][5], "Yes");
    let window = new("NSWindow");
    let _: () = send![&*window,setStyleMask:15usize];
    let _: () = send![&*window,setReleasedWhenClosed:false];
    let _: () = send![&*window,setContentView:ui.view()];
    let _: () = send![&*window,makeKeyAndOrderFront:None::<&AnyObject>];
    let evidence = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/macos-m7");
    std::fs::create_dir_all(&evidence).unwrap();
    let mut normal_widths = Vec::new();
    for (name, width, height, size) in [
        ("normal", 640., 440., 13.),
        ("wide", 1000., 600., 13.),
        ("narrow", 280., 200., 13.),
        ("enlarged", 640., 440., 28.),
    ] {
        ui.set_font(size);
        let _: () = send![&*window,setContentSize:objc2_foundation::NSSize::new(width,height)];
        let _: () = send![ui.view(), layoutSubtreeIfNeeded];
        let content: Obj = send![ui.view(), documentView];
        let _: () = send![&*content,setNeedsLayout:true];
        let _: () = send![&*content, layoutSubtreeIfNeeded];
        let bounds: objc2_foundation::NSRect = send![&*content, bounds];
        let data: Retained<objc2_foundation::NSData> =
            send![&*content,dataWithPDFInsideRect:bounds];
        std::fs::write(
            evidence.join(format!("diagnostics-{name}.pdf")),
            data.to_vec(),
        )
        .unwrap();
        let children: Obj = send![&*content, subviews];
        let n: usize = send![&*children, count];
        for i in 0..n {
            let child: Obj = send![&*children,objectAtIndex:i];
            let frame: objc2_foundation::NSRect = send![&*child, frame];
            assert!(
                frame.origin.x + frame.size.width <= bounds.size.width + 1.,
                "{name}: control width must fit document"
            );
            assert!(
                frame.origin.y + frame.size.height <= bounds.size.height + 1.,
                "{name}: control must remain within scrollable document"
            );
        }
        let columns: Obj = send![&**ui.ivars().table.get().unwrap(), tableColumns];
        let header: Obj = send![&**ui.ivars().table.get().unwrap(), headerView];
        let header_frame: objc2_foundation::NSRect = send![&*header, frame];
        assert!(header_frame.size.height >= size * 1.4 + 12.);
        for index in 0..7usize {
            let column: Obj = send![&*columns,objectAtIndex:index];
            let actual: f64 = send![&*column, width];
            let minimum: f64 = send![&*column, minWidth];
            assert!(actual + 1. >= minimum, "{name}: column minimum violated");
            if name == "normal" {
                normal_widths.push(actual);
            } else if name == "wide" {
                assert!(
                    actual > normal_widths[index],
                    "Every diagnostic column must expand"
                );
            }
        }
    }
    let generation = runtime.observations().lock().generation;
    let _: () = send![&*ui,clearEvents:&*window];
    assert!(ui.ivars().rows.borrow().is_empty());
    assert!(runtime.diagnostic_snapshot(None).unwrap().enabled);
    assert_eq!(generation, runtime.observations().lock().generation);
    let _: () = send![&*window, close];
    runtime.request(typing_host::Lifecycle::Quit);
    runtime.acknowledge_exit();
    println!(
        "Native diagnostic rows, bounds, modifier/source labels, Clear and normal/narrow/enlarged layout passed."
    );
}

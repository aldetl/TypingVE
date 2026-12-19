//! Main-thread AppKit control construction and measured wrapping layout.
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadOnly, class, define_class};
use objc2_app_kit::NSView;
use objc2_foundation::{NSObjectProtocol, NSPoint, NSRect, NSSize, NSString};
use std::cell::RefCell;
pub type Obj = Retained<AnyObject>;
macro_rules! send {($($t:tt)*)=>{unsafe{objc2::msg_send![$($t)*]}}}
pub(crate) use send;
pub fn text(s: &str) -> Retained<NSString> {
    NSString::from_str(s)
}
pub fn new(name: &str) -> Obj {
    let cls = objc2::runtime::AnyClass::get(&std::ffi::CString::new(name).unwrap()).unwrap();
    send![cls, new]
}
pub fn label(s: &str) -> Obj {
    send![class!(NSTextField),wrappingLabelWithString:&*text(s)]
}
pub fn field(s: &str) -> Obj {
    let o = new("NSTextField");
    let _: () = send![&*o,setStringValue:&*text(s)];
    crate::language::bind(
        &o,
        crate::language::Field::Placeholder,
        typing_core::msg!("mac.ui.key_or_shortcut", "Key or shortcut"),
    );
    o
}
pub fn value(o: &AnyObject) -> String {
    let s: Retained<NSString> = send![o, stringValue];
    s.to_string()
}
pub fn set_value(o: &AnyObject, s: &str) {
    let _: () = send![o,setStringValue:&*text(s)];
    let parent: Option<Obj> = send![o, superview];
    if let Some(parent) = parent {
        let _: () = send![&*parent,setNeedsLayout:true];
    }
}
pub fn title(o: &AnyObject, s: &str) {
    let _: () = send![o,setTitle:&*text(s)];
}
pub fn frame(o: &AnyObject, x: f64, y: f64, w: f64, h: f64) {
    let _: () = send![o,setFrame:NSRect::new(NSPoint::new(x,y),NSSize::new(w,h))];
}
pub fn add(parent: &AnyObject, child: &AnyObject) {
    let _: () = send![parent,addSubview:child];
}
pub fn button(name: &str, target: &AnyObject, action: objc2::runtime::Sel) -> Obj {
    let o: Obj = send![class!(NSButton),buttonWithTitle:&*text(name),target:target,action:action];
    let _: () = send![&*o,setBezelStyle:2usize];
    o
}
pub fn popup(items: &[&str]) -> Obj {
    let o = new("NSPopUpButton");
    let _: () = send![&*o,setBezelStyle:2usize];
    for item in items {
        let _: () = send![&*o,addItemWithTitle:&*text(item)];
    }
    o
}
pub fn selected(o: &AnyObject) -> usize {
    let n: isize = send![o, indexOfSelectedItem];
    n.max(0) as usize
}
pub fn choose(o: &AnyObject, index: usize) {
    let _: () = send![o,selectItemAtIndex:index as isize];
}
pub fn alert(message: &str, buttons: &[&str]) -> isize {
    let o = new("NSAlert");
    let _: () = send![&*o,setMessageText:&*text(message)];
    for b in buttons {
        let _: Obj = send![&*o,addButtonWithTitle:&*text(b)];
    }
    send![&*o, runModal]
}
pub fn name_prompt(message: &str, current: &str) -> Option<String> {
    let a = new("NSAlert");
    let f = field(current);
    frame(&f, 0., 0., 360., 28.);
    let _: () = send![&*a,setMessageText:&*text(message)];
    let _: () = send![&*a,setAccessoryView:&*f];
    for message in [
        typing_core::msg!("mac.ui.confirm", "Confirm"),
        typing_core::msg!("mac.ui.cancel", "Cancel"),
    ] {
        let _: Obj = send![&*a,addButtonWithTitle:&*text(&crate::language::render(&message))];
    }
    let r: isize = send![&*a, runModal];
    (r == 1000).then(|| value(&f))
}
pub fn file_panel(save: bool) -> Option<std::path::PathBuf> {
    let panel = new(if save { "NSSavePanel" } else { "NSOpenPanel" });
    if save {
        let _: () = send![&*panel,setNameFieldStringValue:&*text("Profile.typing.ini")];
    }
    let r: isize = send![&*panel, runModal];
    if r != 1 {
        return None;
    }
    let url: Option<Obj> = send![&*panel, URL];
    let path: Option<Retained<NSString>> = send![&*url?, path];
    path.map(|s| s.to_string().into())
}
#[derive(Default)]
pub struct FlowState {
    pub groups: RefCell<Vec<Vec<Obj>>>,
    group_gaps: RefCell<std::collections::BTreeMap<usize, f64>>,
}
define_class!(
 #[unsafe(super(NSView))] #[thread_kind=MainThreadOnly] #[ivars=FlowState]
 pub struct FlowView;
 unsafe impl NSObjectProtocol for FlowView {}
 impl FlowView {
  #[unsafe(method(isFlipped))] fn flipped(&self)->bool{true}
  #[unsafe(method(drawRect:))] fn draw(&self,rect:NSRect){let color:Obj=send![class!(NSColor),windowBackgroundColor];let _:()=send![&*color,setFill];let _:()=send![class!(NSBezierPath),fillRect:rect];}
  #[unsafe(method(layout))] fn layout(&self){
   let _:()=send![super(self),layout];
   let bounds=self.bounds();let parent:Option<Obj>=send![self,superview];
   let width=if let Some(parent)=parent && send![&*parent,isKindOfClass:class!(NSClipView)] {let bounds:NSRect=send![&*parent,bounds];bounds.size.width.max(100.)}else{bounds.size.width.max(100.)};
   let center_row=|row:&[&Obj],y:f64,height:f64|{for control in row{let mut rect:NSRect=send![&***control,frame];rect.origin.y=y+(height-rect.size.height)/2.;let _:()=send![&***control,setFrame:rect];}};
   let mut y=10.;
   for (index,group) in self.ivars().groups.borrow().iter().enumerate(){let mut x=10.;let mut height:f64=0.;let mut row=Vec::new();let gap=self.ivars().group_gaps.borrow().get(&index).copied().unwrap_or(10.);
    for o in group {
     let hidden:bool=send![&**o,isHidden];if hidden{continue;}
     let is_scroll:bool=send![&**o,isKindOfClass:class!(NSScrollView)];
     let can_size:bool=send![&**o,respondsToSelector:objc2::sel!(sizeToFit)];if can_size {let _:()=send![&**o,sizeToFit];}
     let editable:bool=if send![&**o,isKindOfClass:class!(NSTextField)] {send![&**o,isEditable]}else{false};
     let natural:NSRect=send![&**o,frame];
     // AppKit's fitted button width already includes bezel padding. Measure the
     // title separately so the common ten-point padding is applied only once.
     let push_button:bool=send![&**o,isKindOfClass:class!(NSButton)] && send![&**o,isBordered];
     let measured_width=if push_button {
      let title:Retained<NSString>=send![&**o,title];let measurement=label(&title.to_string());
      let font:Obj=send![&**o,font];let _:()=send![&*measurement,setFont:&*font];let _:()=send![&*measurement,sizeToFit];
      let measured:NSRect=send![&*measurement,frame];natural.size.width.max(measured.size.width+20.)
     }else{(natural.size.width+20.).max(if editable{240.}else{65.})};
     let w=if is_scroll || group.len()==1 {width-20.}else{measured_width.min(width-20.)};
     if x+w>width-10. && x>10. {center_row(&row,y,height);row.clear();y+=height+10.;x=10.;height=0.;}
     let font:Option<Obj>=if send![&**o,respondsToSelector:objc2::sel!(font)]{send![&**o,font]}else{None};let size=font.map(|f|send![&*f,pointSize]).unwrap_or(13f64);
     let is_button:bool=send![&**o,isKindOfClass:class!(NSButton)];
     let mut h=if is_button {natural.size.height.max((size*1.4+12.).ceil())}else{natural.size.height};
     if !is_scroll && send![&**o,respondsToSelector:objc2::sel!(cell)] {let cell:Obj=send![&**o,cell];let size:NSSize=send![&*cell,cellSizeForBounds:NSRect::new(NSPoint::ZERO,NSSize::new(w,100000.))];h=h.max(size.height);}
     if is_scroll {let parent:Option<Obj>=send![self,superview];let viewport:NSRect=parent.map(|p|send![&*p,bounds]).unwrap_or(bounds);h=(viewport.size.height-y-10.).max(180.);}
     frame(o,x,y,w,h);row.push(o);if is_scroll{let document:Option<Obj>=send![&**o,documentView];if let Some(table)=document && send![&*table,isKindOfClass:class!(NSTableView)]{let style:usize=send![&*table,columnAutoresizingStyle];if style!=1{let _:()=send![&*table,sizeLastColumnToFit];}}}x+=w+gap;height=height.max(h);
    } if height>0.{center_row(&row,y,height);y+=height+10.;}
   }
   let needed=y+10.;if (bounds.size.height-needed).abs()>1. || (bounds.size.width-width).abs()>1. {self.setFrameSize(NSSize::new(width,needed));}
  }
 }
);
impl FlowView {
    pub fn new(main: objc2::MainThreadMarker, groups: Vec<Vec<Obj>>) -> Retained<Self> {
        let o = Self::alloc(main).set_ivars(FlowState {
            groups: RefCell::new(groups),
            ..FlowState::default()
        });
        let this: Retained<Self> =
            send![super(o),initWithFrame:NSRect::new(NSPoint::ZERO,NSSize::new(640.,440.))];
        let _: () = send![&*this,setAutoresizingMask:2usize];
        for g in this.ivars().groups.borrow().iter() {
            for c in g {
                add(&this, c);
            }
        }
        this
    }
    pub fn set_group_gap(&self, index: usize, gap: f64) {
        self.ivars().group_gaps.borrow_mut().insert(index, gap);
        let _: () = send![self,setNeedsLayout:true];
    }
}

pub fn set_font(view: &AnyObject, size: f64) {
    let font: Obj = send![class!(NSFont),systemFontOfSize:size];
    fn apply(view: &AnyObject, font: &AnyObject) {
        if send![view,respondsToSelector:objc2::sel!(setFont:)] {
            let _: () = send![view,setFont:font];
        }
        let children: Obj = send![view, subviews];
        let count: usize = send![&*children, count];
        for index in 0..count {
            let child: Obj = send![&*children,objectAtIndex:index];
            apply(&child, font);
        }
        let _: () = send![view,setNeedsLayout:true];
    }
    apply(view, &font);
}

#[cfg(test)]
#[allow(dead_code)]
pub fn verify_rows() {
    let main = objc2::MainThreadMarker::new().unwrap();
    let target = new("NSObject");
    let caption = label("Keyboard access:");
    let action_button = button("Open Settings…", &target, objc2::sel!(description));
    let entry = field("Command+J");
    let content = FlowView::new(
        main,
        vec![
            vec![caption.clone(), action_button.clone()],
            vec![
                entry.clone(),
                label("Trigger"),
                button("Record…", &target, objc2::sel!(description)),
            ],
        ],
    );
    let scroll = new("NSScrollView");
    let _: () = send![&*scroll,setDocumentView:&*content];
    for (name, width, font) in [
        ("normal", 640., 13.),
        ("narrow", 180., 13.),
        ("enlarged", 640., 28.),
    ] {
        frame(&scroll, 0., 0., width, 440.);
        let _: () = send![&*scroll, tile];
        set_font(&content, font);
        let _: () = send![&*content, layoutSubtreeIfNeeded];
        let text: NSRect = send![&*caption, frame];
        let action: NSRect = send![&*action_button, frame];
        let cell: Obj = send![&*caption, cell];
        let measured: NSSize = send![&*cell,cellSizeForBounds:NSRect::new(NSPoint::ZERO,NSSize::new(text.size.width,100000.))];
        assert!(
            (text.size.height - measured.height).abs() < 1.,
            "labels use measured text height: {name}"
        );
        if name == "narrow" {
            assert!(
                action.origin.y >= text.origin.y + text.size.height + 9.,
                "wrapped rows retain their gap"
            );
        } else {
            assert!(
                action.origin.x > text.origin.x + text.size.width,
                "mixed controls share the row"
            );
            assert!(
                (text.origin.y + text.size.height / 2. - action.origin.y - action.size.height / 2.)
                    .abs()
                    < 1.,
                "text is centered beside buttons: {name}"
            );
            assert!(
                text.origin.y > action.origin.y,
                "short text does not use a button-height frame"
            );
        }
        for group in content.ivars().groups.borrow().iter() {
            for pair in group.windows(2) {
                let first: NSRect = send![&*pair[0], frame];
                let second: NSRect = send![&*pair[1], frame];
                if second.origin.x > first.origin.x {
                    assert!(
                        (first.origin.y + first.size.height / 2.
                            - second.origin.y
                            - second.size.height / 2.)
                            .abs()
                            < 1.,
                        "mixed field/label/button centers: {name}"
                    );
                }
            }
        }
        capture_view(&content, &format!("centered-rows-{name}"));
    }
    println!(
        "Native mixed rows passed: intrinsic text height, centered label/button/field rows, wrapping gaps and enlarged text."
    );
}
#[cfg(test)]
pub fn capture_view(view: &AnyObject, name: &str) {
    let bounds: NSRect = send![view, bounds];
    let bitmap: Option<Obj> = send![view,bitmapImageRepForCachingDisplayInRect:bounds];
    if let Some(bitmap) = bitmap {
        let context: Obj =
            send![class!(NSGraphicsContext),graphicsContextWithBitmapImageRep:&*bitmap];
        let _: () = send![view,displayRectIgnoringOpacity:bounds,inContext:&*context];
        let properties = new("NSDictionary");
        let data: Option<Retained<objc2_foundation::NSData>> =
            send![&*bitmap,representationUsingType:4usize,properties:&*properties];
        if let Some(data) = data {
            let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join(format!("../target/macos-m6/{name}-native.png"));
            std::fs::write(path, data.to_vec()).unwrap();
        }
    }
}

pub fn message_label(message: typing_core::Message) -> Obj {
    let object = label("");
    crate::language::bind(&object, crate::language::Field::Value, message);
    object
}
pub fn message_button(
    message: typing_core::Message,
    target: &AnyObject,
    action: objc2::runtime::Sel,
) -> Obj {
    let object = button("", target, action);
    crate::language::bind(&object, crate::language::Field::Title, message);
    object
}
pub fn message_title(object: &AnyObject, message: typing_core::Message) {
    crate::language::bind(object, crate::language::Field::Title, message);
}
pub fn message_value(object: &AnyObject, message: typing_core::Message) {
    crate::language::bind(object, crate::language::Field::Value, message);
}
pub fn message_popup(messages: &[typing_core::Message]) -> Obj {
    let object = popup(&[]);
    for message in messages {
        let _: () = send![&*object,addItemWithTitle:&*text(&crate::language::render(message))];
        let item: Obj = send![&*object, lastItem];
        message_title(&item, message.clone());
    }
    object
}

pub fn message_alert(message: typing_core::Message, buttons: &[typing_core::Message]) -> isize {
    let text = crate::language::render(&message);
    let titles = buttons
        .iter()
        .map(crate::language::render)
        .collect::<Vec<_>>();
    alert(
        &text,
        &titles.iter().map(String::as_str).collect::<Vec<_>>(),
    )
}
pub fn message_name_prompt(message: typing_core::Message, current: &str) -> Option<String> {
    name_prompt(&crate::language::render(&message), current)
}

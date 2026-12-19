//! Native rich text from the shared escaped Markdown formatter.
use crate::profile_controls::{Obj, send, text};
use objc2::{rc::Allocated, runtime::AnyObject};
use objc2_foundation::{NSData, NSRange};
use typing_core::{Message, msg};

/// Import shared formatting, then apply native fonts/colors while retaining traits/tables.
pub fn markdown(source: &str, width: f64, size: f64) -> Result<Obj, Message> {
    let rtf = typing_host::help::markdown_rtf(
        source,
        (width.max(1.) * 20.).round() as i32,
        (size * 2.).round() as i32,
    );
    let data = NSData::with_bytes(rtf.as_bytes());
    let allocated: Allocated<AnyObject> = send![objc2::class!(NSMutableAttributedString), alloc];
    let result: Option<Obj> = send![allocated,initWithRTF:&*data,documentAttributes:std::ptr::null_mut::<*mut AnyObject>()];
    let result = result.ok_or_else(|| {
        msg!(
            "mac.help.render_error",
            "Unable to display the formatted User Guide."
        )
    })?;
    let length: usize = send![&*result, length];
    let manager: Obj = send![objc2::class!(NSFontManager), sharedFontManager];
    let base: Obj = send![objc2::class!(NSFont),systemFontOfSize:size];
    let mut index = 0;
    while index < length {
        let mut range = NSRange::new(index, 1);
        let old: Option<Obj> =
            send![&*result,attribute:&*text("NSFont"),atIndex:index,effectiveRange:&mut range];
        let traits: usize = old
            .as_ref()
            .map(|font| send![&*manager,traitsOfFont:&**font])
            .unwrap_or(0)
            & 3;
        let font: Obj = send![&*manager,convertFont:&*base,toHaveTrait:traits];
        let end = range
            .location
            .saturating_add(range.length)
            .min(length)
            .max(index + 1);
        let _: () = send![&*result,addAttribute:&*text("NSFont"),value:&*font,range:NSRange::new(index,end-index)];
        index = end;
    }
    let color: Obj = send![objc2::class!(NSColor), textColor];
    let _: () =
        send![&*result,addAttribute:&*text("NSColor"),value:&*color,range:NSRange::new(0,length)];
    Ok(result)
}

pub fn text_view() -> Obj {
    let view = crate::profile_controls::new("NSTextView");
    let _: () = send![&*view,setEditable:false];
    let _: () = send![&*view,setSelectable:true];
    let _: () = send![&*view,setRichText:true];
    let _: () = send![&*view,setAutomaticLinkDetectionEnabled:false];
    let _: () = send![&*view,setTextContainerInset:objc2_foundation::NSSize::new(10.,10.)];
    let _: () = send![&*view,setVerticallyResizable:true];
    let _: () = send![&*view,setHorizontallyResizable:false];
    let _: () = send![&*view,setMinSize:objc2_foundation::NSSize::ZERO];
    let _: () = send![&*view,setMaxSize:objc2_foundation::NSSize::new(f64::MAX,f64::MAX)];
    let color: Obj = send![objc2::class!(NSColor), textBackgroundColor];
    let _: () = send![&*view,setBackgroundColor:&*color];
    view
}

/// Use the viewport width for wrapping; permit horizontal access to genuine overflow.
pub fn install(view: &AnyObject, document: &AnyObject, width: f64) -> objc2_foundation::NSSize {
    let selected: objc2_foundation::NSRange = send![view, selectedRange];
    let container: Obj = send![view, textContainer];
    let _: () = send![&*container,setWidthTracksTextView:false];
    let _: () = send![&*container,setContainerSize:objc2_foundation::NSSize::new((width-20.).max(1.),f64::MAX)];
    let storage: Obj = send![view, textStorage];
    let _: () = send![&*storage,setAttributedString:document];
    let length: usize = send![&*storage, length];
    let start = selected.location.min(length);
    let _: () = send![view,setSelectedRange:objc2_foundation::NSRange::new(start,selected.length.min(length-start))];
    let layout: Obj = send![view, layoutManager];
    let _: () = send![&*layout,ensureLayoutForTextContainer:&*container];
    let used: objc2_foundation::NSRect = send![&*layout,usedRectForTextContainer:&*container];
    let size = objc2_foundation::NSSize::new(
        width.max(used.origin.x + used.size.width + 20.),
        used.origin.y + used.size.height + 20.,
    );
    let _: () = send![view,setFrameSize:size];
    size
}

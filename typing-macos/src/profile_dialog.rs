//! Native mapping dialog. Shared validation runs before confirming a draft edit.
use super::profile_controls::*;
use objc2::DefinedClass;
use typing_core::msg;
use typing_host::profiles::Entry;
pub fn edit(
    entry: Option<&Entry>,
    document: &typing_host::profiles::Document,
    runtime: &crate::input::Runtime,
    font: f64,
    owner: Option<&objc2::runtime::AnyObject>,
) -> Option<(String, String, String, bool)> {
    let a = new("NSPanel");
    let _: () = send![&*a,setStyleMask:11usize];
    let _: () = send![&*a,setReleasedWhenClosed:false];
    let _: () = send![&*a,setContentSize:objc2_foundation::NSSize::new(720.,440.)];
    message_title(
        &a,
        if entry.is_some() {
            msg!("mac.ui.edit_mapping", "Edit mapping")
        } else {
            msg!("mac.ui.add_mapping", "Add mapping")
        },
    );
    let kind = message_popup(&[
        msg!("mac.ui.mode_key", "Mode key"),
        msg!("mac.ui.command_mode", "Command mode"),
        msg!("mac.ui.hotkey", "Hotkey"),
    ]);
    let enabled = new("NSButton");
    let _: () = send![&*enabled,setButtonType:3usize];
    message_title(&enabled, msg!("mac.ui.enabled", "Enabled"));
    let trigger = field(&crate::profiles::display_chord(
        entry.map_or("", |e| e.input.as_str()),
    ));
    let mut choices = vec![
        (msg!("mac.ui.move_left", "Move left"), "move_left"),
        (msg!("mac.ui.move_right", "Move right"), "move_right"),
        (msg!("mac.ui.move_up", "Move up"), "move_up"),
        (msg!("mac.ui.move_down", "Move down"), "move_down"),
        (
            msg!("mac.ui.previous_word", "Previous word"),
            "move_word_left",
        ),
        (msg!("mac.ui.next_word", "Next word"), "move_word_right"),
        (msg!("mac.ui.line_start", "Line start"), "move_line_start"),
        (msg!("mac.ui.line_end", "Line end"), "move_line_end"),
        (msg!("mac.ui.page_up", "Page up"), "move_page_up"),
        (msg!("mac.ui.page_down", "Page down"), "move_page_down"),
        (msg!("mac.ui.select_left", "Select left"), "select_left"),
        (msg!("mac.ui.select_right", "Select right"), "select_right"),
        (msg!("mac.ui.select_up", "Select up"), "select_up"),
        (msg!("mac.ui.select_down", "Select down"), "select_down"),
        (
            msg!("mac.ui.select_previous_word", "Select previous word"),
            "select_word_left",
        ),
        (
            msg!("mac.ui.select_next_word", "Select next word"),
            "select_word_right",
        ),
        (
            msg!("mac.ui.select_to_line_start", "Select to line start"),
            "select_line_start",
        ),
        (
            msg!("mac.ui.select_to_line_end", "Select to line end"),
            "select_line_end",
        ),
        (
            msg!("mac.ui.select_page_up", "Select page up"),
            "select_page_up",
        ),
        (
            msg!("mac.ui.select_page_down", "Select page down"),
            "select_page_down",
        ),
        (
            msg!("mac.ui.send_keys_shortcut", "Send keys / shortcut"),
            "",
        ),
        (msg!("command.date", "Date"), "date"),
        (msg!("command.time", "Time"), "time"),
        (msg!("mac.ui.movement_count", "Movement count"), "step"),
        (msg!("mac.ui.inverse_movement", "Inverse movement"), "undo"),
        (
            msg!("mac.ui.toggle_selection", "Toggle selection"),
            "shift_onoff",
        ),
        (
            msg!("mac.ui.exit_command_mode", "Exit command mode"),
            "exit",
        ),
    ];
    let old_value = entry
        .map(|e| e.command.configuration_value())
        .unwrap_or_default();
    let old = old_value.as_str();
    let existing = entry.is_some_and(|e| {
        !matches!(
            e.command,
            typing_core::Command::Keys(_)
                | typing_core::Command::Movement(_)
                | typing_core::Command::ModeKey
                | typing_core::Command::Step(_)
        ) && !choices.iter().any(|(_, t)| *t == old)
    });
    if existing {
        choices.push((
            msg!(
                "mac.ui.existing_unsupported_action",
                "Existing unsupported action"
            ),
            old,
        ));
    }
    let actions = message_popup(&choices.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>());
    let parameters = field(&crate::profiles::display_chord(
        old.strip_prefix("step").unwrap_or(old),
    ));
    if let Some(e) = entry {
        choose(
            &kind,
            if e.action == "mode" {
                0
            } else if e.section == "hotkeys" {
                2
            } else {
                1
            },
        );
        choose(
            &actions,
            choices
                .iter()
                .position(|(_, t)| *t == old)
                .unwrap_or(if old.starts_with("step") { 21 } else { 20 }),
        );
    } else {
        choose(&kind, 1);
    }
    let _: () = send![&*enabled,setState:if entry.is_none_or(|e|e.enabled){1isize}else{0}];
    let record = crate::profile_record::RecordTarget::new(
        objc2::MainThreadMarker::new().unwrap(),
        vec![trigger.clone(), parameters.clone()],
        runtime.observations(),
    );
    let explanation = message_label(msg!(
        "mac.ui.move_select_choices_preserve_native_mac_intent_send_keys_uses",
        "Move/Select choices preserve native Mac intent. Send keys uses a literal chord such as Command+C; Movement count uses a positive number. Recording ends after release and is cancelled by focus or lifecycle changes."
    ));
    let diagnostic = label("");
    *record.ivars().diagnostic.borrow_mut() = Some(diagnostic.clone());
    *record.ivars().kind.borrow_mut() = Some(kind.clone());
    *record.ivars().actions.borrow_mut() = Some(actions.clone());
    let action_group = vec![
        message_label(msg!("mac.ui.action", "Action")),
        actions.clone(),
    ];
    let parameter_group = vec![
        message_label(msg!("mac.ui.shortcut", "Shortcut")),
        parameters.clone(),
        record.button(1),
    ];
    *record.ivars().action_controls.borrow_mut() = action_group.clone();
    *record.ivars().parameter_controls.borrow_mut() = parameter_group.clone();
    for popup in [&kind, &actions] {
        let _: () = send![&**popup,setTarget:&*record];
        let _: () = send![&**popup,setAction:objc2::sel!(parametersChanged:)];
    }
    let content = FlowView::new(
        objc2::MainThreadMarker::new().unwrap(),
        vec![
            vec![message_label(msg!("mac.ui.type", "Type")), kind.clone()],
            vec![enabled.clone()],
            vec![
                message_label(msg!("mac.ui.trigger", "Trigger")),
                trigger.clone(),
                record.button(0),
            ],
            action_group,
            parameter_group,
            vec![explanation],
            vec![diagnostic.clone()],
        ],
    );
    content.setFrameSize(objc2_foundation::NSSize::new(720., 440.));
    let _: () = send![&*content, layoutSubtreeIfNeeded];
    let confirm = message_button(
        msg!("mac.ui.confirm", "Confirm"),
        &record,
        objc2::sel!(confirm:),
    );
    let cancel = message_button(
        msg!("mac.ui.cancel", "Cancel"),
        &record,
        objc2::sel!(cancel:),
    );
    let _: () = send![&*confirm,setKeyEquivalent:&*text("\r")];
    let _: () = send![&*cancel,setKeyEquivalent:&*text("\u{1b}")];
    record.confirm(confirm.clone());
    content
        .ivars()
        .groups
        .borrow_mut()
        .push(vec![confirm.clone(), cancel.clone()]);
    add(&content, &confirm);
    add(&content, &cancel);
    let scroll = new("NSScrollView");
    let _: () = send![&*scroll,setHasVerticalScroller:true];
    let _: () = send![&*scroll,setDocumentView:&*content];
    let _: () = send![&*scroll,setAutoresizingMask:18usize];
    let _: () = send![&*a,setContentView:&*scroll];
    let _: () = send![&*a,setDelegate:&*record];
    set_font(&content, font);
    record.update_parameters();
    let app: Obj = send![objc2::class!(NSApplication), sharedApplication];
    let parent = owner;
    #[repr(C)]
    struct NilBlock;
    unsafe impl objc2::encode::RefEncode for NilBlock {
        const ENCODING_REF: objc2::encode::Encoding = objc2::encode::Encoding::Block;
    }
    if let Some(parent) = parent {
        let _: () = send![parent,beginSheet:&*a,completionHandler:std::ptr::null::<NilBlock>()];
    } else {
        let _: () = send![&*a,makeKeyAndOrderFront:None::<&objc2::runtime::AnyObject>];
    }
    #[cfg(test)]
    let _driver = tests::start(&a, &content, &record);
    // Fit the sheet to the current display without changing its scrolling content.
    let screen: Option<Obj> = send![&*a, screen];
    if let Some(screen) = screen {
        let available: objc2_foundation::NSRect = send![&*screen, visibleFrame];
        let mut bounds: objc2_foundation::NSRect = send![&*a, frame];
        bounds.size.width = bounds.size.width.min(available.size.width);
        bounds.size.height = bounds.size.height.min(available.size.height);
        let _: () = send![&*a,setFrame:bounds,display:true];
    }
    let finish = || {
        if let Some(parent) = parent {
            let _: () = send![parent,endSheet:&*a];
        }
        let _: () = send![&*a,orderOut:None::<&objc2::runtime::AnyObject>];
    };
    loop {
        let result: isize = send![&*app, runModalForWindow:&*a];
        if result != 1000 {
            finish();
            return None;
        }
        let token = choices[selected(&actions)].1;
        let action = if selected(&kind) == 0 {
            "mode".into()
        } else if token.is_empty() {
            crate::profiles::source_chord(&value(&parameters))
        } else if token == "step" {
            format!("step{}", value(&parameters))
        } else {
            token.into()
        };
        let section = if selected(&kind) == 2 {
            "hotkeys"
        } else {
            "modekeys"
        };
        let input = crate::profiles::source_chord(&value(&trigger));
        let validation = typing_core::validate_binding(&input, &action).and_then(|_| {
            if section == "hotkeys" && action == "mode" {
                Err(msg!(
                    "mac.ui.mode_keys_belong_in_the_mode_key_type",
                    "Mode keys belong in the Mode key type."
                ))
            } else if token.is_empty()
                && selected(&kind) != 0
                && !matches!(
                    typing_core::validate_binding(&input, &action),
                    Ok((
                        _,
                        typing_core::Command::Keys(_) | typing_core::Command::Movement(_)
                    ))
                )
            {
                Err(msg!(
                    "mac.ui.enter_a_key_or_shortcut_for_send_keys",
                    "Enter a key or shortcut for Send keys."
                ))
            } else {
                let mut candidate = document.clone();
                let row = candidate.edit(entry.map(|e| e.line), section, &input, &action, None)?;
                let enabled: isize = send![&*enabled, state];
                candidate.set_enabled(row, enabled != 0, None)?;
                Ok(())
            }
        });
        if let Err(error) = validation {
            message_value(&diagnostic, error);
            let _: () = send![&*content,setNeedsLayout:true];
            continue;
        }
        let state: isize = send![&*enabled, state];
        finish();
        return Some((section.into(), input, action, state != 0));
    }
}

#[cfg(test)]
#[path = "profile_dialog_tests.rs"]
pub(crate) mod tests;

//! Native profile page; drafts stay on the main thread and activation stays in Runtime.
use crate::{
    input::Runtime,
    profile_controls::*,
    profiles::{Editor, compatibility},
};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadOnly, define_class, sel};
use objc2_foundation::{NSObject, NSObjectProtocol, NSString};
use std::{
    cell::{Cell, OnceCell, RefCell},
    path::PathBuf,
    rc::Rc,
};
use typing_core::{Message, msg};
use typing_host::profiles::{Document, Profile};
#[derive(Default)]
pub struct UiState {
    editor: OnceCell<RefCell<Editor>>,
    runtime: OnceCell<Rc<Runtime>>,
    popup: OnceCell<Obj>,
    status: OnceCell<Obj>,
    table: OnceCell<Obj>,
    view: OnceCell<Obj>,
    rows: RefCell<Vec<(Option<usize>, [Message; 5])>>,
    paths: RefCell<Vec<PathBuf>>,
    sort: RefCell<Option<(usize, bool)>>,
    controls: RefCell<Vec<Obj>>,
    font_size: Cell<f64>,
    diagnostics: OnceCell<Retained<crate::diagnostic_ui::DiagnosticUi>>,
    settings: OnceCell<Retained<crate::settings_ui::SettingsUi>>,
    language_refresh: Cell<bool>,
    cursor: OnceCell<Retained<crate::cursor_ui::CursorUi>>,
    cursor_error: RefCell<Option<Message>>,
    shortcut: OnceCell<RefCell<crate::global_shortcut::Controller>>,
    shortcut_error: RefCell<Option<Message>>,
    auto_exit_error: RefCell<Option<Message>>,
}
define_class!(
 #[unsafe(super(NSObject))] #[thread_kind=MainThreadOnly] #[ivars=UiState]
 pub struct ProfileUi;
 unsafe impl NSObjectProtocol for ProfileUi {}
 impl ProfileUi {
  #[unsafe(method(numberOfRowsInTableView:))] fn count(&self,_table:&AnyObject)->isize{self.ivars().rows.borrow().len() as isize}
  #[unsafe(method(tableView:objectValueForTableColumn:row:))]
  fn cell(&self,_table:&AnyObject,column:&AnyObject,row:isize)->*mut AnyObject{
   let id:Retained<NSString>=send![column,identifier];let index=id.to_string().parse::<usize>().unwrap();
   let rows=self.ivars().rows.borrow();let Some((line,fields))=rows.get(row as usize)else{return std::ptr::null_mut()};
   let object:Obj=if index==0 {if line.is_none(){return std::ptr::null_mut()};send![objc2::class!(NSNumber),numberWithBool:matches!(&fields[0],Message::Literal(s) if s=="Yes")]}else{Retained::into_super(text(&crate::language::render(&fields[index]))).into()};
   Retained::autorelease_ptr(object)
  }
  #[unsafe(method(tableView:setObjectValue:forTableColumn:row:))]
  fn check(&self,_table:&AnyObject,value:&AnyObject,_column:&AnyObject,row:isize){
   if self.busy(){return;}
   let line=self.ivars().rows.borrow().get(row as usize).and_then(|r|r.0);if let Some(line)=line{
    let enabled:bool=send![value,boolValue];let result=self.editor().borrow_mut().document.set_enabled(line,enabled,None);self.result(result);
   }
  }
  #[unsafe(method(tableView:heightOfRow:))]
  fn row_height(&self,_table:&AnyObject,row:isize)->f64 {
   let rows=self.ivars().rows.borrow();let Some((_,fields))=rows.get(row as usize)else{return 28.};
   let columns:Obj=send![_table,tableColumns];let column:Obj=send![&*columns,objectAtIndex:4usize];let width:f64=send![&*column,width];
   let l=label(&crate::language::render(&fields[4]));let font:Obj=send![objc2::class!(NSFont),systemFontOfSize:self.ivars().font_size.get().max(13.)];let _:()=send![&*l,setFont:&*font];let cell:Obj=send![&*l,cell];let size:objc2_foundation::NSSize=send![&*cell,cellSizeForBounds:objc2_foundation::NSRect::new(objc2_foundation::NSPoint::ZERO,objc2_foundation::NSSize::new(width,100000.))];size.height.max(self.ivars().font_size.get().max(13.)+12.)+4.
  }
  #[unsafe(method(tableView:didClickTableColumn:))]
  fn sort_column(&self,_table:&AnyObject,column:&AnyObject){let id:Retained<NSString>=send![column,identifier];let index=id.to_string().parse::<usize>().unwrap();if !(1..=3).contains(&index){return;}let mut sort=self.ivars().sort.borrow_mut();let desc=sort.is_some_and(|(i,d)|i==index&&!d);*sort=Some((index,desc));drop(sort);self.refresh();}
  #[unsafe(method(tabView:didSelectTabViewItem:))] fn tab_changed(&self,_tabs:&AnyObject,_item:&AnyObject){let visible=self.update_diagnostic_interest();if visible && let Some(diagnostics)=self.ivars().diagnostics.get(){diagnostics.tick();}let id:Retained<NSString>=send![_item,identifier];if id.to_string()=="settings"&& let Some(settings)=self.ivars().settings.get(){settings.opened();}}
  #[unsafe(method(changeCursorFeedback:))]
  fn change_cursor(&self, sender: &AnyObject) {
      let state: isize = send![sender,state];
      let result = crate::cursor_feedback::set_enabled(&mut self.editor().borrow_mut().application, state == 1);
      *self.ivars().cursor_error.borrow_mut() = result.err().map(|error|
          msg!("mac.cursor.save_error","Cannot save cursor feedback: {error}",error=error));
      self.refresh_cursor();
  }
  // Global controls keep application persistence with this existing owner.
  #[unsafe(method(recordGlobalShortcut:))]
  fn record_global_shortcut(&self, sender: &AnyObject) {
      let settings=self.ivars().settings.get().unwrap();
      settings.shortcut_recording();
      let result=self.ivars().shortcut.get().unwrap().borrow_mut().record(sender);
      let result=result.and_then(|chord| {
          if let Some(chord)=chord {self.ivars().shortcut.get().unwrap().borrow_mut().save(&mut self.editor().borrow_mut().application,Some(chord))?;}
          Ok(())
      });
      *self.ivars().shortcut_error.borrow_mut()=result.err();
      self.refresh_shortcut();
      // A nested native recording loop may have deferred registration teardown.
      let wanted=self.runtime().resources_wanted();
      let cleanup=self.runtime_resources(wanted);
      self.runtime().shell_ready(wanted,cleanup.err());
  }
  #[unsafe(method(clearGlobalShortcut:))]
  fn clear_global_shortcut(&self, _sender: &AnyObject) {
      let result=self.ivars().shortcut.get().unwrap().borrow_mut().save(&mut self.editor().borrow_mut().application,None);
      *self.ivars().shortcut_error.borrow_mut()=result.err();
      self.refresh_shortcut();
  }
  #[unsafe(method(changeAutoExit:))]
  fn change_auto_exit(&self, sender: &AnyObject) {
      let settings=self.ivars().settings.get().unwrap();
      let request=settings.requested_auto_exit(sender);
      let restore=request.is_ok();
      let result=request.and_then(|(enabled,seconds)| {
          let current=self.editor().borrow();
          let unchanged=current.application.settings.auto_exit==enabled && current.application.settings.auto_exit_seconds==seconds;
          drop(current);
          if unchanged {return Ok(());}
          crate::profiles::set_auto_exit(&mut self.editor().borrow_mut().application,enabled,seconds)
              .map_err(|error|msg!("mac.settings.save_auto_exit","Cannot save auto-exit settings: {error}",error=error))?;
          self.runtime().set_auto_exit(enabled,seconds);
          Ok(())
      });
      *self.ivars().auto_exit_error.borrow_mut()=result.err();
      settings.auto_exit_state(&self.editor().borrow().application.settings,self.ivars().auto_exit_error.borrow().clone(),restore);
  }
  #[unsafe(method(controlTextDidEndEditing:))]
  fn timeout_ended(&self, notification: &AnyObject) {
      let object:Option<Obj>=send![notification,object];
      if let Some(object)=object && self.ivars().settings.get().is_some_and(|settings|settings.is_timeout(&object)) {let _:()=send![self,changeAutoExit:&*object];}
  }
  #[unsafe(method(profileAction:))] fn action(&self,sender:&AnyObject){let tag:isize=send![sender,tag];self.dispatch(tag);}
 }
);
impl ProfileUi {
    fn editor(&self) -> &RefCell<Editor> {
        self.ivars().editor.get().unwrap()
    }
    fn runtime(&self) -> &Runtime {
        self.ivars().runtime.get().unwrap()
    }
    pub fn new(
        main: objc2::MainThreadMarker,
        root: PathBuf,
        runtime: Rc<Runtime>,
        help: &AnyObject,
    ) -> Result<Retained<Self>, Message> {
        // Invalidate the prototype before IO: a startup failure must not enable it.
        runtime.load_profile(
            None,
            &typing_core::Config::parse_explicit("").expect("empty settings are valid"),
        )?;
        let editor = Editor::load(&root)?;
        let startup = if editor.message.is_empty() {
            Some(editor.document.clone())
        } else {
            None
        };
        let startup_error = runtime
            .load_profile(startup, &editor.application.settings)
            .err();
        let this = Self::alloc(main).set_ivars(UiState::default());
        let this: Retained<Self> = send![super(this), init];
        this.ivars().editor.set(RefCell::new(editor)).ok();
        this.ivars().runtime.set(runtime).ok();
        let mut shortcut =
            crate::global_shortcut::Controller::new(this.ivars().runtime.get().unwrap().clone());
        shortcut.suspend()?;
        this.ivars().shortcut.set(RefCell::new(shortcut)).ok();
        this.ivars()
            .cursor
            .set(crate::cursor_ui::CursorUi::new(
                main,
                this.ivars().runtime.get().unwrap().clone(),
            ))
            .ok();
        if let Some(error) = startup_error {
            this.editor().borrow_mut().message = error;
        }
        let popup = popup(&[]);
        let _: () = send![&*popup,setTarget:&*this];
        let _: () = send![&*popup,setAction:sel!(profileAction:)];
        let _: () = send![&*popup,setTag:0isize];
        this.ivars().popup.set(popup.clone()).ok();
        this.ivars().controls.borrow_mut().push(popup.clone());
        let make = |message: Message, tag: isize| {
            let b = message_button(message, &this, sel!(profileAction:));
            let _: () = send![&*b,setTag:tag];
            this.ivars().controls.borrow_mut().push(b.clone());
            b
        };
        let status = label("");
        this.ivars().status.set(status.clone()).ok();
        let table = new("NSTableView");
        let _: () = send![&*table,setColumnAutoresizingStyle:4usize];
        let _: () = send![&*table,setDataSource:&*this];
        let _: () = send![&*table,setDelegate:&*this];
        let _: () = send![&*table,setAllowsMultipleSelection:false];
        for (i, message) in [
            msg!("mac.ui.enabled", "Enabled"),
            msg!("mac.ui.type", "Type"),
            msg!("mac.ui.trigger", "Trigger"),
            msg!("mac.ui.action", "Action"),
            msg!("mac.ui.diagnostics", "Diagnostics"),
        ]
        .iter()
        .enumerate()
        {
            let cls = objc2::class!(NSTableColumn);
            let col: objc2::rc::Allocated<AnyObject> = send![cls, alloc];
            let col: Obj = send![col,initWithIdentifier:&*text(&i.to_string())];
            message_title(&col, message.clone());
            let _: () = send![&*col,setWidth:if i==0{65.}else if i==4{350.}else{150.}];
            let _: () = send![&*col,setEditable:i==0];
            if i == 4 {
                let _: () = send![&*col,setMinWidth:160f64];
            }
            if i == 0 {
                let cell = new("NSButtonCell");
                let _: () = send![&*cell,setButtonType:3usize];
                title(&cell, "");
                let _: () = send![&*col,setDataCell:&*cell];
            }
            let _: () = send![&*table,addTableColumn:&*col];
        }
        this.ivars().table.set(table.clone()).ok();
        let scroll = new("NSScrollView");
        let _: () = send![&*scroll,setHasVerticalScroller:true];
        let _: () = send![&*scroll,setHasHorizontalScroller:true];
        let _: () = send![&*scroll,setDocumentView:&*table];
        frame(&scroll, 0., 0., 600., 260.);
        let groups = vec![
            vec![
                message_label(msg!("mac.ui.profile", "Profile:")),
                popup,
                make(msg!("mac.ui.set_as_active", "Set as active"), 1),
            ],
            vec![
                make(msg!("mac.ui.save", "Save"), 2),
                make(msg!("mac.ui.save_as_dialog", "Save As…"), 3),
                make(msg!("mac.ui.rename_dialog", "Rename…"), 4),
                make(msg!("mac.ui.new_dialog", "New…"), 5),
                make(msg!("mac.ui.copy_dialog", "Copy…"), 6),
                make(msg!("mac.ui.delete", "Delete"), 7),
                make(msg!("mac.ui.import_dialog", "Import…"), 8),
            ],
            vec![status],
            vec![
                message_label(msg!("mac.ui.key_mapping", "Key mapping:")),
                make(msg!("mac.ui.add", "Add"), 9),
                make(msg!("mac.ui.edit", "Edit"), 10),
                make(msg!("mac.ui.delete", "Delete"), 11),
            ],
            vec![scroll],
        ];
        let content = FlowView::new(main, groups);
        let outer = new("NSScrollView");
        let _: () = send![&*outer,setHasVerticalScroller:true];
        let _: () = send![&*outer,setDocumentView:&*content];
        let _: () = send![&*outer,setAutoresizingMask:18usize];
        frame(&outer, 0., 0., 640., 440.);
        let tabs = new("NSTabView");
        frame(&tabs, 0., 0., 640., 440.);
        let _: () = send![&*tabs,setAutoresizingMask:18usize];
        let settings =
            crate::settings_ui::SettingsUi::new(main, this.ivars().runtime.get().unwrap().clone());
        settings.set_cursor_target(&this);
        settings.set_shortcut_target(&this);
        settings.auto_exit_state(&this.editor().borrow().application.settings, None, true);
        let diagnostics = crate::diagnostic_ui::DiagnosticUi::new(
            main,
            this.ivars().runtime.get().unwrap().clone(),
        );
        for (identifier, message, view) in [
            (
                "mapping",
                msg!("mac.ui.mapping_profile", "Mapping Profile"),
                &*outer,
            ),
            (
                "events",
                msg!("mac.ui.event_diagnostics", "Event diagnostics"),
                diagnostics.view(),
            ),
            (
                "settings",
                msg!("mac.ui.settings", "Settings"),
                settings.view(),
            ),
            ("help", msg!("mac.ui.help", "Help"), help),
        ] {
            let item = new("NSTabViewItem");
            crate::language::bind(&item, crate::language::Field::Label, message);
            let _: () = send![&*item,setIdentifier:&*text(identifier)];
            let _: () = send![&*item,setView:view];
            let _: () = send![&*tabs,addTabViewItem:&*item];
        }
        let _: () = send![&*tabs,selectTabViewItemAtIndex:0isize];
        this.ivars().diagnostics.set(diagnostics).ok();
        this.ivars().settings.set(settings).ok();
        let _: () = send![&*tabs,setDelegate:&*this];
        this.ivars().view.set(tabs).ok();
        this.refresh();
        Ok(this)
    }
    fn refresh_shortcut(&self) {
        if let Some(settings) = self.ivars().settings.get() {
            settings.shortcut_state(
                self.editor().borrow().application.settings.global_hotkey,
                self.ivars().shortcut_error.borrow().clone(),
            );
        }
    }
    fn refresh_cursor(&self) {
        let style =
            crate::cursor_feedback::Style::read(&self.editor().borrow().application.settings);
        self.ivars()
            .cursor
            .get()
            .unwrap()
            .configure(style.as_ref().ok().copied());
        if let Some(settings) = self.ivars().settings.get() {
            settings.cursor_state(&style, self.ivars().cursor_error.borrow().clone());
            settings.auto_exit_state(
                &self.editor().borrow().application.settings,
                self.ivars().auto_exit_error.borrow().clone(),
                false,
            );
        }
    }
    pub fn runtime_resources(&self, wanted: bool) -> Result<(), Message> {
        if let Some(cursor) = self.ivars().cursor.get() {
            cursor.set_running(wanted);
        }
        if let Some(shortcut) = self.ivars().shortcut.get() {
            let Ok(mut shortcut) = shortcut.try_borrow_mut() else {
                return if wanted {
                    Ok(())
                } else {
                    Err(msg!(
                        "mac.recording.cleanup",
                        "Shortcut recording is stopping. Retry Enable or Disable after it finishes."
                    ))
                };
            };
            if wanted {
                let chord = self.editor().borrow().application.settings.global_hotkey;
                // Registration conflicts keep their independent Settings error.
                let error = shortcut.resume(chord).err();
                drop(shortcut);
                if *self.ivars().shortcut_error.borrow() != error {
                    *self.ivars().shortcut_error.borrow_mut() = error;
                    self.refresh_shortcut();
                }
            } else {
                shortcut.suspend()?;
            }
        }
        Ok(())
    }
    #[cfg(test)]
    pub fn fixture_shortcut(&self, chord: typing_core::Chord) {
        let recording_borrow = self.ivars().shortcut.get().unwrap().borrow_mut();
        assert!(
            self.runtime_resources(false)
                .unwrap_err()
                .has_id("mac.recording.cleanup")
        );
        drop(recording_borrow);
        self.runtime_resources(false).unwrap();
        self.ivars()
            .shortcut
            .get()
            .unwrap()
            .borrow_mut()
            .save(&mut self.editor().borrow_mut().application, Some(chord))
            .unwrap();
    }
    #[cfg(test)]
    pub fn native_stopped(&self) -> bool {
        self.ivars()
            .shortcut
            .get()
            .unwrap()
            .borrow()
            .native_stopped()
            && self.ivars().cursor.get().unwrap().native_stopped()
    }
    pub fn stop_cursor(&self) {
        if let Some(shortcut) = self.ivars().shortcut.get() {
            shortcut.borrow_mut().stop();
        }
        if let Some(cursor) = self.ivars().cursor.get() {
            cursor.stop();
        }
    }
    pub fn view(&self) -> &AnyObject {
        self.ivars().view.get().unwrap()
    }
    pub fn diagnostic_visibility(&self, visible: bool) {
        self.runtime().diagnostic_view(visible);
    }
    pub fn update_diagnostic_interest(&self) -> bool {
        let Some(view) = self.ivars().view.get() else {
            return false;
        };
        let item: Option<Obj> = send![&**view, selectedTabViewItem];
        let selected = item.is_some_and(|item| {
            let label: Retained<NSString> = send![&*item, identifier];
            label.to_string() == "events"
        });
        let window: Option<Obj> = send![&**view, window];
        let visible = window.is_some_and(|w| send![&*w, isVisible] && !send![&*w, isMiniaturized]);
        self.runtime().diagnostic_view(selected && visible);
        selected && visible
    }
    pub fn allow_leave(&self) -> bool {
        if !self.editor().borrow().document.dirty() {
            return true;
        }
        match message_alert(
            msg!(
                "mac.ui.save_changes_to_the_edited_profile",
                "Save changes to the edited profile?"
            ),
            &[
                msg!("mac.ui.save", "Save"),
                msg!("mac.ui.don_t_save", "Don't Save"),
                msg!("mac.ui.cancel", "Cancel"),
            ],
        ) {
            1000 => {
                let result = self.save(None, false);
                match result {
                    Ok(()) => true,
                    Err(error) => {
                        self.result(Err(error));
                        false
                    }
                }
            }
            1001 => {
                self.editor().borrow_mut().document.discard();
                self.refresh();
                true
            }
            _ => false,
        }
    }
    fn result(&self, result: Result<(), Message>) {
        self.editor().borrow_mut().message = match result {
            Ok(()) => "".into(),
            Err(e) => e,
        };
        self.refresh();
    }
    fn selected_line(&self) -> Option<usize> {
        let row: isize = send![&**self.ivars().table.get().unwrap(), selectedRow];
        self.ivars()
            .rows
            .borrow()
            .get(row as usize)
            .and_then(|r| r.0)
    }
    fn busy(&self) -> bool {
        self.runtime()
            .observations()
            .lock()
            .pending_profile
            .is_some()
    }
    pub fn tick(&self) {
        let diagnostics_visible = self.update_diagnostic_interest();
        if let Some(cursor) = self.ivars().cursor.get() {
            cursor.reconcile();
        }
        if let Some(diagnostics) = self.ivars().diagnostics.get()
            && diagnostics_visible
        {
            diagnostics.tick();
        }
        let ready = self
            .runtime()
            .observations()
            .lock()
            .profile_result
            .is_some();
        if ready {
            self.refresh();
        }
    }
    pub fn poll_settings(&self) {
        let selected: Option<Obj> = send![self.view(), selectedTabViewItem];
        if selected.is_some_and(|item| {
            let id: Retained<NSString> = send![&*item, identifier];
            id.to_string() == "settings"
        }) && let Some(settings) = self.ivars().settings.get()
        {
            settings.tick();
        }
    }
    pub fn refresh(&self) {
        self.refresh_shortcut();
        self.refresh_cursor();
        let outcome = if self.ivars().language_refresh.get() {
            None
        } else {
            self.runtime().observations().lock().profile_result.take()
        };
        if let Some(outcome) = outcome {
            match outcome {
                Ok(doc) => {
                    let result = self
                        .editor()
                        .borrow_mut()
                        .application
                        .remember(doc.path.as_ref().unwrap());
                    let changed = std::fs::read(doc.path.as_ref().unwrap())
                        .is_ok_and(|bytes| bytes != doc.text.as_bytes());
                    let result = match result {
                        Ok(()) => msg!("mac.ui.profile_activated", "Profile activated."),
                        Err(e) => msg!(
                            "mac.profile.active_run",
                            "Active for this run only: {error}",
                            error = e
                        ),
                    };
                    self.editor().borrow_mut().message = if changed {
                        msg!(
                            "mac.profile.changed_disk",
                            "{result} The file changed on disk; the active snapshot is unchanged.",
                            result = result
                        )
                    } else {
                        result
                    };
                }
                Err(e) => self.editor().borrow_mut().message = e,
            }
        }
        let busy = self.busy();
        for control in self.ivars().controls.borrow().iter() {
            let _: () = send![&**control,setEnabled:!busy];
        }
        let old_line = self.selected_line();
        let e = self.editor().borrow();
        let catalog = e.catalog();
        let popup = self.ivars().popup.get().unwrap();
        let _: () = send![&**popup, removeAllItems];
        let mut selected = None;
        let mut paths = Vec::new();
        for (i, p) in catalog.profiles.iter().enumerate() {
            let _: () = send![&**popup,addItemWithTitle:&*text(&p.name)];
            if e.document
                .path
                .as_ref()
                .is_some_and(|path| typing_host::profiles::same_file(path, &p.path))
            {
                selected = Some(i);
            }
            paths.push(p.path.clone());
        }
        if let Some(i) = selected {
            choose(popup, i)
        } else {
            let _: () = send![&**popup,selectItemAtIndex:-1isize];
        }
        *self.ivars().paths.borrow_mut() = paths;
        let active = self.runtime().observations().lock().active_profile.clone();
        let active_name: Message = active
            .as_ref()
            .and_then(|d| Profile::parse(&d.text, None).ok())
            .map(|p| Message::from(p.name))
            .unwrap_or(msg!("mac.ui.no_valid_profile", "No valid profile"));
        let profile = e.profile();
        let name = profile
            .as_ref()
            .map(|p| p.name.as_str())
            .unwrap_or("Untitled");
        let applied = active
            .as_ref()
            .is_some_and(|d| d.text == e.document.text && d.path == e.document.path);
        message_value(
            self.ivars().status.get().unwrap(),
            msg!(
                "mac.profile.status",
                "Active: {active}
Editing: {name} — {saved}; {applied}
{notice}",
                active = active_name,
                name = name,
                saved = if e.document.path.is_none() {
                    msg!("mac.ui.not_saved", "Not saved")
                } else if e.document.dirty() {
                    msg!("mac.ui.unsaved", "Unsaved")
                } else {
                    msg!("mac.ui.saved", "Saved")
                },
                applied = if applied {
                    msg!("mac.ui.applied", "applied")
                } else {
                    msg!("mac.ui.not_applied", "not applied")
                },
                notice = if busy {
                    msg!("mac.ui.switching_profile_dialog", "Switching profile…")
                } else {
                    e.message.clone()
                }
            ),
        );
        let mut rows = Vec::new();
        match profile {
            Ok(p) => {
                let native = compatibility(&p);
                for entry in p.entries {
                    let ty = if entry.action == "mode" {
                        "Mode key"
                    } else if entry.section == "hotkeys" {
                        "Hotkey"
                    } else {
                        "Command mode"
                    };
                    let diag = native
                        .iter()
                        .find(|(n, _)| *n == entry.line)
                        .map(|(_, s)| s.clone())
                        .unwrap_or_else(|| "".into());
                    rows.push((
                        Some(entry.line),
                        [
                            if entry.enabled { "Yes" } else { "No" }.into(),
                            match ty {
                                "Mode key" => msg!("mac.ui.mode_key", "Mode key"),
                                "Hotkey" => msg!("mac.ui.hotkey", "Hotkey"),
                                _ => msg!("mac.ui.command_mode", "Command mode"),
                            },
                            crate::profiles::display_chord(&entry.input).into(),
                            crate::profiles::display_chord(&entry.action).into(),
                            diag,
                        ],
                    ));
                }
                for warning in p.warnings {
                    rows.push((
                        None,
                        [
                            Message::from(""),
                            Message::from(""),
                            Message::from(""),
                            Message::from(""),
                            warning,
                        ],
                    ));
                }
            }
            Err(error) => rows.push((
                None,
                [
                    Message::from(""),
                    Message::from(""),
                    Message::from(""),
                    Message::from(""),
                    error,
                ],
            )),
        }
        for error in catalog.diagnostics {
            rows.push((
                None,
                [
                    Message::from(""),
                    Message::from(""),
                    Message::from(""),
                    Message::from(""),
                    error,
                ],
            ));
        }
        if let Some((i, desc)) = *self.ivars().sort.borrow() {
            rows.sort_by(|a, b| match (a.0, b.0) {
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (Some(_), None) => std::cmp::Ordering::Less,
                _ => {
                    let c = a.1[i]
                        .to_string()
                        .to_lowercase()
                        .cmp(&b.1[i].to_string().to_lowercase());
                    if desc { c.reverse() } else { c }
                }
            });
        }
        let columns: Obj = send![&**self.ivars().table.get().unwrap(), tableColumns];
        for i in 0..5usize {
            let column: Obj = send![&*columns,objectAtIndex:i];
            if i < 4 {
                let header = message_label(
                    [
                        msg!("mac.ui.enabled", "Enabled"),
                        msg!("mac.ui.type", "Type"),
                        msg!("mac.ui.trigger", "Trigger"),
                        msg!("mac.ui.action", "Action"),
                    ][i]
                        .clone(),
                );
                set_font(&header, self.ivars().font_size.get().max(13.));
                let _: () = send![&*header, sizeToFit];
                let bounds: objc2_foundation::NSRect = send![&*header, frame];
                let mut width: f64 = bounds.size.width + 24.;
                for (_, fields) in &rows {
                    let l = label(&crate::language::render(&fields[i]));
                    set_font(&l, self.ivars().font_size.get().max(13.));
                    let _: () = send![&*l, sizeToFit];
                    let bounds: objc2_foundation::NSRect = send![&*l, frame];
                    width = width.max(bounds.size.width + 24.);
                }
                let _: () = send![&*column,setWidth:width];
            } else {
                let cell: Obj = send![&*column, dataCell];
                let _: () = send![&*cell,setWraps:true];
                let _: () = send![&*cell,setScrollable:false];
            }
            let image: Option<Obj> = if self
                .ivars()
                .sort
                .borrow()
                .is_some_and(|(index, _)| index == i)
            {
                let desc = self.ivars().sort.borrow().unwrap().1;
                send![objc2::class!(NSImage),imageNamed:&*text(if desc{"NSDescendingSortIndicator"}else{"NSAscendingSortIndicator"})]
            } else {
                None
            };
            let _: () = send![&**self.ivars().table.get().unwrap(),setIndicatorImage:image.as_deref(),inTableColumn:&*column];
        }
        *self.ivars().rows.borrow_mut() = rows;
        let _: () = send![self.view(),setNeedsLayout:true];
        let _: () = send![&**self.ivars().table.get().unwrap(), reloadData];
        if let Some(line) = old_line
            && let Some(row) = self
                .ivars()
                .rows
                .borrow()
                .iter()
                .position(|r| r.0 == Some(line))
        {
            let indices: Obj = send![objc2::class!(NSIndexSet),indexSetWithIndex:row];
            let _: () = send![&**self.ivars().table.get().unwrap(),selectRowIndexes:&*indices,byExtendingSelection:false];
        }
    }
    pub fn preferences(&self) -> crate::profile_preferences::Preferences {
        crate::profile_preferences::Preferences::read(
            self.editor().borrow().application.path.parent().unwrap(),
        )
    }
    pub fn save_preferences(&self, width: f64, height: f64, font: f64) {
        let root = self
            .editor()
            .borrow()
            .application
            .path
            .parent()
            .unwrap()
            .to_owned();
        if let Err(error) = (crate::profile_preferences::Preferences {
            width,
            height,
            font,
        })
        .save(&root)
        {
            self.result(Err(error));
        }
    }
    pub fn language_changed(&self) {
        if let Some(diagnostics) = self.ivars().diagnostics.get() {
            diagnostics.language_changed();
        }
        self.ivars().language_refresh.set(true);
        let font = self.ivars().font_size.get();
        self.set_font(if font > 0. { font } else { 13. });
        self.ivars().language_refresh.set(false);
        if let Some(settings) = self.ivars().settings.get() {
            settings.refresh();
        }
        self.refresh_cursor();
    }
    pub fn set_font(&self, size: f64) {
        if let Some(settings) = self.ivars().settings.get() {
            settings.set_font(size);
        }
        if let Some(diagnostics) = self.ivars().diagnostics.get() {
            diagnostics.set_font(size);
        }
        self.ivars().font_size.set(size);
        let font: Obj = send![objc2::class!(NSFont),systemFontOfSize:size];
        fn apply(o: &AnyObject, font: &AnyObject) {
            let can: bool = send![o,respondsToSelector:objc2::sel!(setFont:)];
            if can {
                let _: () = send![o,setFont:font];
            }
            let children: Obj = send![o, subviews];
            let n: usize = send![&*children, count];
            for i in 0..n {
                let child: Obj = send![&*children,objectAtIndex:i];
                apply(&child, font);
            }
            let _: () = send![o,setNeedsLayout:true];
        }
        apply(self.view(), &font);
        let columns: Obj = send![&**self.ivars().table.get().unwrap(), tableColumns];
        for i in 0..5usize {
            let column: Obj = send![&*columns,objectAtIndex:i];
            let cell: Obj = send![&*column, dataCell];
            let header: Obj = send![&*column, headerCell];
            let _: () = send![&*cell,setFont:&*font];
            let _: () = send![&*header,setFont:&*font];
            let caption: Retained<NSString> = send![&*column, title];
            let attributes: Obj = send![objc2::class!(NSDictionary),dictionaryWithObject:&*font,forKey:&*text("NSFont")];
            let allocated: objc2::rc::Allocated<AnyObject> =
                send![objc2::class!(NSAttributedString), alloc];
            let text: Obj = send![allocated,initWithString:&*caption,attributes:&*attributes];
            let _: () = send![&*header,setAttributedStringValue:&*text];
        }
        let _: () = send![&**self.ivars().table.get().unwrap(),setRowHeight:size+12.];
        let header: Obj = send![&**self.ivars().table.get().unwrap(), headerView];
        let bounds: objc2_foundation::NSRect = send![&*header, frame];
        let _: () = send![&*header,setFrameSize:objc2_foundation::NSSize::new(bounds.size.width,(size*1.4+12.).ceil())];
        self.refresh();
    }
    fn save(&self, path: Option<&std::path::Path>, overwrite: bool) -> Result<(), Message> {
        let result = self.editor().borrow_mut().save(path, overwrite);
        if result.is_ok() {
            return result;
        }
        let error = result.unwrap_err();
        match message_alert(
            msg!(
                "mac.profile.save_error",
                "{error}\n\nChoose how to resolve this save.",
                error = error
            ),
            &[
                msg!("mac.ui.cancel", "Cancel"),
                msg!("mac.ui.save_as_dialog", "Save As…"),
                msg!("mac.ui.reload_from_disk", "Reload from disk"),
                msg!("mac.ui.overwrite", "Overwrite"),
            ],
        ) {
            1001 => {
                if let Some(path) = file_panel(true) {
                    self.editor().borrow_mut().save(Some(&path), true)
                } else {
                    Err(error)
                }
            }
            1002 => {
                let path = self.editor().borrow().document.path.clone();
                if let Some(path) = path {
                    self.editor().borrow_mut().open(&path)?;
                }
                Err(msg!(
                    "mac.profile.reloaded",
                    "Draft reloaded; retry the original action."
                ))
            }
            1003 => self.editor().borrow_mut().save(path, true),
            _ => Err(error),
        }
    }
    fn dispatch(&self, tag: isize) {
        if self.busy() {
            return;
        }

        let result = (|| -> Result<(), Message> {
            match tag {
                0 => {
                    let index = selected(self.ivars().popup.get().unwrap());
                    let path = self.ivars().paths.borrow().get(index).cloned();
                    if let Some(path) = path {
                        Document::open(&path, None)?;
                        if self.allow_leave() {
                            self.editor().borrow_mut().open(&path)?;
                        }
                    }
                }
                1 => {
                    self.save(None, false)?;
                    let e = self.editor().borrow();
                    self.runtime()
                        .activate(e.document.clone(), &e.application.settings)?;
                }
                2 => self.save(None, false)?,
                3 => {
                    if let Some(path) = file_panel(true) {
                        self.save(Some(&path), true)?;
                    }
                }
                4 => {
                    let name = self.editor().borrow().profile()?.name;
                    if let Some(name) =
                        message_name_prompt(msg!("mac.ui.rename_profile", "Rename profile"), &name)
                    {
                        self.editor().borrow_mut().rename(&name)?;
                    }
                }
                5 | 6 => {
                    let source = self.editor().borrow().document.text.clone();
                    if self.allow_leave()
                        && let Some(name) = message_name_prompt(
                            if tag == 5 {
                                msg!("mac.ui.new_profile", "New profile")
                            } else {
                                msg!("mac.ui.copy_profile", "Copy profile")
                            },
                            "",
                        )
                    {
                        if tag == 6 {
                            let mut copy = Document::untitled(source);
                            copy.rename(&name)?;
                            let mut editor = self.editor().borrow_mut();
                            editor.library.check_name(
                                &name,
                                None,
                                editor.application.settings.global_hotkey,
                            )?;
                            editor.document = copy;
                        } else {
                            self.editor().borrow_mut().named(&name, false)?;
                        }
                    }
                }
                7 => {
                    if self.allow_leave()
                        && message_alert(
                            msg!(
                                "mac.ui.delete_this_inactive_profile",
                                "Delete this inactive profile?"
                            ),
                            &[
                                msg!("mac.ui.delete", "Delete"),
                                msg!("mac.ui.cancel", "Cancel"),
                            ],
                        ) == 1000
                    {
                        let active = self.runtime().observations().lock().active_profile.clone();
                        self.editor()
                            .borrow_mut()
                            .remove(active.as_ref().and_then(|d| d.path.as_deref()))?;
                    }
                }
                8 => {
                    if self.allow_leave()
                        && let Some(path) = file_panel(false)
                        && let Some(name) = message_name_prompt(
                            msg!("mac.ui.imported_profile_name", "Imported profile name"),
                            "",
                        )
                    {
                        self.editor().borrow_mut().import(&path, &name)?;
                    }
                }
                9 | 10 => {
                    let line = if tag == 10 {
                        self.selected_line()
                    } else {
                        None
                    };
                    let entry = self
                        .editor()
                        .borrow()
                        .profile()?
                        .entries
                        .into_iter()
                        .find(|e| Some(e.line) == line);
                    if tag == 10 && entry.is_none() {
                        return Ok(());
                    }
                    let document = self.editor().borrow().document.clone();
                    let owner: Option<Obj> = send![self.view(), window];
                    if let Some((section, trigger, action, enabled)) = crate::profile_dialog::edit(
                        entry.as_ref(),
                        &document,
                        self.runtime(),
                        self.ivars().font_size.get().max(13.),
                        owner.as_deref(),
                    ) {
                        let mut e = self.editor().borrow_mut();
                        let row = e.document.edit(line, &section, &trigger, &action, None)?;
                        e.document.set_enabled(row, enabled, None)?;
                    }
                }
                11 => {
                    if let Some(line) = self.selected_line() {
                        self.editor().borrow_mut().document.delete(line);
                    }
                }
                _ => {}
            }
            Ok(())
        })();
        self.result(result);
    }
}

#[cfg(test)]
#[allow(dead_code)]
pub fn verify() {
    let main = objc2::MainThreadMarker::new().unwrap();
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../target/macos-m6/ui-{}", std::process::id()));
    let runtime = Rc::new(Runtime::new("/nonexistent".into()));
    let help = label("Help");
    let ui = ProfileUi::new(main, root, runtime.clone(), &help).unwrap();
    assert_eq!(
        ui.editor().borrow().profile().unwrap().name,
        "Mac Navigation"
    );
    ui.editor()
        .borrow_mut()
        .document
        .edit(None, "modekeys", "F1", "Left", None)
        .unwrap();
    assert!(ui.editor().borrow().document.dirty());
    let window = new("NSWindow");
    let _: () = send![&*window,setStyleMask:15usize];
    title(&window, "TypingVE Profile Verification");
    let _: () = send![&*window,setReleasedWhenClosed:false];
    let _: () = send![&*window,setContentView:ui.view()];
    let _: () = send![&*window, center];
    let _: () = send![&*window,makeKeyAndOrderFront:None::<&AnyObject>];
    for (name, w, h, font) in [
        ("normal", 640., 440., 13.),
        ("narrow", 280., 200., 13.),
        ("enlarged", 640., 440., 28.),
    ] {
        ui.set_font(font);
        let _: () = send![&*window,setContentSize:objc2_foundation::NSSize::new(w,h)];
        let _: () = send![ui.view(), layoutSubtreeIfNeeded];
        let _: () = send![ui.view(), displayIfNeeded];
        let bounds: objc2_foundation::NSRect = send![ui.view(), bounds];
        let data: Retained<objc2_foundation::NSData> =
            send![ui.view(),dataWithPDFInsideRect:bounds];
        let p = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../target/macos-m6/{name}.pdf"));
        std::fs::write(p, data.to_vec()).unwrap();
        let item: Obj = send![ui.view(), selectedTabViewItem];
        let outer: Obj = send![&*item, view];
        let flow: Obj = send![&*outer, documentView];
        let _: () = send![&*flow,setNeedsLayout:true];
        let _: () = send![&*flow, layoutSubtreeIfNeeded];
        let hidden: bool = send![&*flow, isHiddenOrHasHiddenAncestor];
        assert!(!hidden, "Mapping Profile must be the visible initial tab");
        let _: () = send![&*flow,setNeedsDisplay:true];
        let _: () = send![&*flow, display];
        capture_view(&flow, name);
    }
    ui.set_font(13.);
    let source = ui
        .editor()
        .borrow()
        .profile()
        .unwrap()
        .entries
        .last()
        .unwrap()
        .line;
    let table = ui.ivars().table.get().unwrap();
    let n = ui
        .ivars()
        .rows
        .borrow()
        .iter()
        .position(|r| r.0 == Some(source))
        .unwrap();
    let indices: Obj = send![objc2::class!(NSIndexSet),indexSetWithIndex:n];
    let _: () = send![&**table,selectRowIndexes:&*indices,byExtendingSelection:false];
    let columns: Obj = send![&**table, tableColumns];
    let column: Obj = send![&*columns,objectAtIndex:2usize];
    let _: () = send![&*ui,tableView:&**table,didClickTableColumn:&*column];
    assert_eq!(ui.selected_line(), Some(source));
    let row: isize = send![&**table, selectedRow];
    let no: Obj = send![objc2::class!(NSNumber),numberWithBool:false];
    let _: () = send![&*ui,tableView:&**table,setObjectValue:&*no,forTableColumn:&*column,row:row];
    assert!(
        !ui.editor()
            .borrow()
            .profile()
            .unwrap()
            .entries
            .iter()
            .find(|e| e.line == source)
            .unwrap()
            .enabled
    );
    crate::profile_dialog::tests::arm(1);
    ui.dispatch(9);
    crate::profile_dialog::tests::arm(0);
    assert!(
        ui.editor()
            .borrow()
            .profile()
            .unwrap()
            .entries
            .iter()
            .any(|e| e.input == "D9" && e.action == "move_right")
    );
    let draft = ui.editor().borrow().document.text.clone();
    {
        let _prompt = prompt_tests::choose("Cancel");
        assert!(!ui.allow_leave());
        assert_eq!(ui.editor().borrow().document.text, draft);
    }
    {
        let _prompt = prompt_tests::choose("Don't Save");
        assert!(ui.allow_leave());
        assert!(!ui.editor().borrow().document.dirty());
    }
    ui.editor()
        .borrow_mut()
        .document
        .edit(None, "modekeys", "D8", "move_right", None)
        .unwrap();
    let active = runtime
        .observations()
        .lock()
        .active_profile
        .as_ref()
        .unwrap()
        .text
        .clone();
    {
        let _prompt = prompt_tests::choose("Save");
        assert!(ui.allow_leave());
        assert!(!ui.editor().borrow().document.dirty());
    }
    assert_eq!(
        runtime
            .observations()
            .lock()
            .active_profile
            .as_ref()
            .unwrap()
            .text,
        active,
        "unsaved Save must not activate"
    );
    runtime.active(true);
    ui.update_diagnostic_interest();
    assert!(!runtime.observations().diagnostic_interest());
    let _: () = send![ui.view(),selectTabViewItemAtIndex:1isize];
    assert!(runtime.observations().diagnostic_interest());
    let _: () = send![ui.view(),selectTabViewItemAtIndex:2isize];
    assert!(!runtime.observations().diagnostic_interest());
    let _: () = send![ui.view(),selectTabViewItemAtIndex:1isize];
    assert!(runtime.observations().diagnostic_interest());
    let _: () = send![&*window, close];
    ui.update_diagnostic_interest();
    assert!(!runtime.observations().diagnostic_interest());
    runtime.request(typing_host::Lifecycle::Quit);
    runtime.acknowledge_exit();
    println!("Native profile page creation and layout passed.");
}

#[cfg(test)]
#[path = "profile_prompt_tests.rs"]
mod prompt_tests;

#[cfg(test)]
#[allow(dead_code)]
pub fn verify_language() {
    use crate::language::{self, Adapter};
    let main = objc2::MainThreadMarker::new().unwrap();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../target/macos-m8/native-{}", std::process::id()));
    let resources = root.join("languages");
    std::fs::create_dir_all(&resources).unwrap();
    for code in ["en", "zh-CN"] {
        std::fs::copy(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join(format!("../resources/languages/{code}.ini")),
            resources.join(format!("{code}.ini")),
        )
        .unwrap();
    }
    language::install(Adapter {
        resources: resources.clone(),
        preference: root.join("language.txt"),
        preferred: vec!["en-US".into()],
    });
    let runtime = Rc::new(Runtime::new("/nonexistent".into()));
    let help = message_label(msg!("mac.ui.help", "Help"));
    let ui = ProfileUi::new(main, root.clone(), runtime.clone(), &help).unwrap();
    let window = new("NSWindow");
    let _: () = send![&*window,setStyleMask:15usize];
    let _: () = send![&*window,setReleasedWhenClosed:false];
    let _: () = send![&*window,setContentView:ui.view()];
    let _: () = send![&*window,makeKeyAndOrderFront:None::<&AnyObject>];
    ui.editor()
        .borrow_mut()
        .document
        .edit(None, "modekeys", "F1", "Left", None)
        .unwrap();
    ui.refresh();
    let indices: Obj = send![objc2::class!(NSIndexSet),indexSetWithIndex:0usize];
    let _: () = send![&**ui.ivars().table.get().unwrap(),selectRowIndexes:&*indices,byExtendingSelection:false];
    let selected_line = ui.selected_line();
    let draft = ui.editor().borrow().document.text.clone();
    let configuration = std::fs::read(root.join("configuration.ini")).unwrap();
    runtime.show_diagnostics(true);
    runtime.active(true);
    runtime
        .observations()
        .lock()
        .diagnostics
        .record(crate::diagnostics::Event {
            kind: 10,
            code: 38,
            flags: 0,
            own: false,
        });
    ui.set_font(10.);
    let generation = runtime.observations().lock().generation;
    runtime.observations().lock().profile_result = Some(Err(
        "Pending result must remain owned by the usual refresh".into(),
    ));
    let _: () = send![ui.view(),selectTabViewItemAtIndex:1isize];
    assert!(runtime.observations().diagnostic_interest());
    language::select("zh-CN").unwrap();
    ui.language_changed();
    assert_eq!(ui.ivars().font_size.get(), 10.);
    let item: Obj = send![ui.view(), selectedTabViewItem];
    let caption: Retained<NSString> = send![&*item, label];
    assert_eq!(caption.to_string(), "事件诊断");
    assert!(runtime.observations().diagnostic_interest());
    assert_eq!(runtime.observations().lock().generation, generation);
    assert!(runtime.observations().lock().profile_result.is_some());
    runtime.observations().lock().profile_result = None;
    assert_eq!(ui.editor().borrow().document.text, draft);
    assert!(ui.editor().borrow().document.dirty());
    assert_eq!(ui.selected_line(), selected_line);
    assert_eq!(
        std::fs::read(root.join("configuration.ini")).unwrap(),
        configuration
    );
    assert_eq!(runtime.diagnostic_snapshot(None).unwrap().events.len(), 1);
    assert!(runtime.diagnostic_snapshot(None).unwrap().enabled);
    let _: () = send![ui.view(),selectTabViewItemAtIndex:2isize];
    assert!(!runtime.observations().diagnostic_interest());
    let evidence = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/macos-m8");
    for code in ["en", "zh-CN"] {
        language::select(code).unwrap();
        ui.language_changed();
        for (name, width, height, font) in [
            ("normal", 640., 440., 13.),
            ("narrow", 280., 200., 13.),
            ("enlarged", 640., 440., 28.),
        ] {
            ui.set_font(font);
            let _: () = send![&*window,setContentSize:objc2_foundation::NSSize::new(width,height)];
            let _: () = send![ui.view(), layoutSubtreeIfNeeded];
            let settings = ui.ivars().settings.get().unwrap();
            let content: Obj = send![settings.view(), documentView];
            let _: () = send![&*content,setNeedsLayout:true];
            let _: () = send![&*content, layoutSubtreeIfNeeded];
            let bounds: objc2_foundation::NSRect = send![&*content, bounds];
            let children: Obj = send![&*content, subviews];
            let n: usize = send![&*children, count];
            for i in 0..n {
                let child: Obj = send![&*children,objectAtIndex:i];
                let frame: objc2_foundation::NSRect = send![&*child, frame];
                assert!(frame.origin.x + frame.size.width <= bounds.size.width + 1.);
                assert!(frame.origin.y + frame.size.height <= bounds.size.height + 1.);
            }
            let pdf: Retained<objc2_foundation::NSData> =
                send![&*content,dataWithPDFInsideRect:bounds];
            std::fs::write(
                evidence.join(format!("settings-{code}-{name}.pdf")),
                pdf.to_vec(),
            )
            .unwrap();
        }
    }
    // Missing a selected catalog between discovery and commit restores confirmed UI selection.
    language::select("en").unwrap();
    ui.language_changed();
    let settings = ui.ivars().settings.get().unwrap();
    let content: Obj = send![settings.view(), documentView];
    let children: Obj = send![&*content, subviews];
    let popup: Obj = send![&*children,objectAtIndex:1usize];
    std::fs::rename(resources.join("zh-CN.ini"), resources.join("zh-CN.saved")).unwrap();
    choose(&popup, 2);
    let _: () = send![&**settings,changeLanguage:&*window];
    assert_eq!(language::snapshot().id, "en");
    assert_eq!(selected(&popup), 1);
    assert_eq!(
        std::fs::read_to_string(root.join("language.txt")).unwrap(),
        "en\n"
    );
    std::fs::rename(resources.join("zh-CN.saved"), resources.join("zh-CN.ini")).unwrap();
    language::select("zh-CN").unwrap();
    ui.language_changed();
    crate::profile_dialog::tests::verify();
    {
        let _prompt = prompt_tests::choose("取消");
        assert!(!ui.allow_leave());
        assert_eq!(ui.editor().borrow().document.text, draft);
    }
    language::select("en").unwrap();
    ui.language_changed();
    assert_eq!(runtime.observations().lock().generation, generation);
    let _: () = send![&*window, close];
    runtime.request(typing_host::Lifecycle::Quit);
    runtime.acknowledge_exit();
    println!(
        "Native English/Chinese refresh preserves drafts, row/tab selection, pending results, event history and runtime; Settings rollback, translated modal validation and layouts passed."
    );
}

#[cfg(test)]
#[path = "profile_cursor_tests.rs"]
#[allow(dead_code)]
mod cursor_tests;
#[cfg(test)]
#[allow(dead_code)]
pub fn verify_cursor() {
    cursor_tests::verify();
}

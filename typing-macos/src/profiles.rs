//! Mac storage and drafts. Shared profile services own syntax and guarded writes.
use std::{fs, path::Path};
use typing_core::{Message, msg};
use typing_host::profiles::{
    Application, Catalog, Document, Library, Profile, guarded_write, import_document,
};

// Keep native labels at the presentation boundary; shared profile syntax and
// imported Windows key identities retain their literal meaning.
const MODIFIER_NAMES: &[(&str, &str)] = &[
    ("LMenu", "Left Option"),
    ("RMenu", "Right Option"),
    ("Alt", "Option"),
    ("LShiftKey", "Left Shift"),
    ("RShiftKey", "Right Shift"),
    ("LControlKey", "Left Control"),
    ("RControlKey", "Right Control"),
    ("LCommand", "Left Command"),
    ("RCommand", "Right Command"),
];

pub fn display_chord(source: &str) -> String {
    source
        .split('+')
        .map(|token| {
            MODIFIER_NAMES
                .iter()
                .find(|(stored, _)| *stored == token)
                .map_or(token, |(_, native)| *native)
        })
        .collect::<Vec<_>>()
        .join("+")
}

pub fn source_chord(display: &str) -> String {
    display
        .split('+')
        .map(|token| {
            MODIFIER_NAMES
                .iter()
                .find(|(_, native)| *native == token)
                .map_or(token, |(stored, _)| *stored)
        })
        .collect::<Vec<_>>()
        .join("+")
}

pub struct Editor {
    pub application: Application,
    pub library: Library,
    pub document: Document,
    pub message: Message,
}
/// Save inactivity policy through the same guarded application-file authority.
pub fn set_auto_exit(
    application: &mut Application,
    enabled: bool,
    seconds: i32,
) -> Result<(), Message> {
    let source = &application.source;
    let ending = if source.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let entries = format!(
        "mode_auto_exit={}{ending}mode_auto_exit_time={seconds}{ending}",
        if enabled { "on" } else { "off" }
    );
    let mut output = String::new();
    let mut common = false;
    let mut inserted = false;
    for line in source.split_inclusive('\n') {
        let trimmed = line.trim_start_matches('\u{feff}').trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            common = trimmed == "[common]";
            output.push_str(line);
            if common && !inserted {
                if !output.ends_with('\n') {
                    output.push_str(ending);
                }
                output.push_str(&entries);
                inserted = true;
            }
        } else if !(common
            && trimmed.split_once('=').is_some_and(|(key, _)| {
                matches!(key.trim(), "mode_auto_exit" | "mode_auto_exit_time")
            }))
        {
            output.push_str(line);
        }
    }
    if !inserted {
        if !output.is_empty() && !output.ends_with('\n') {
            output.push_str(ending);
        }
        output.push_str("[common]");
        output.push_str(ending);
        output.push_str(&entries);
    }
    let candidate = Application::parse(application.path.clone(), output)?;
    guarded_write(
        &application.path,
        candidate.source.as_bytes(),
        Some(source.as_bytes()),
        false,
    )?;
    *application = candidate;
    Ok(())
}
#[cfg(test)]
mod auto_exit_tests {
    use super::*;
    #[test]
    fn guarded_inactivity_save_preserves_source_and_rolls_back_conflicts_and_io_failures() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
            "../target/macos-settings-autoexit/storage-{}",
            std::process::id()
        ));
        fs::create_dir_all(&root).unwrap();
        let path = root.join("configuration.ini");
        for source in [
            "\u{feff}; note\r\n[profiles]\r\nactive=profiles/mine.typing.ini\r\n[common]\r\nmode_cursor_tip=on\r\nmode_auto_exit=on\r\nmode_auto_exit_time=5\r\n; retained\r\n",
            "[profiles]\nactive=mine.typing.ini",
            "[common]",
            "[common]\nmode_auto_exit=on\nmode_auto_exit_time=2\n[common]\nmode_auto_exit=off\n",
        ] {
            fs::write(&path, source).unwrap();
            let mut app = Application::read(&path).unwrap();
            let selected = app.selected.clone();
            set_auto_exit(&mut app, false, 17).unwrap();
            assert_eq!(app.selected, selected);
            assert!(!app.settings.auto_exit);
            assert_eq!(app.settings.auto_exit_seconds, 17);
            assert_eq!(app.source.matches("mode_auto_exit=").count(), 1);
            assert_eq!(app.source.matches("mode_auto_exit_time=").count(), 1);
            if source.starts_with('\u{feff}') {
                assert!(app.source.starts_with("\u{feff}; note\r\n"));
                assert!(app.source.contains("mode_cursor_tip=on\r\n"));
                assert!(app.source.contains("; retained\r\n"));
            }
            let confirmed = app.source.clone();
            let external = format!("{confirmed}; external\n");
            fs::write(&path, &external).unwrap();
            assert!(set_auto_exit(&mut app, true, 1).is_err());
            assert_eq!(app.source, confirmed);
            assert_eq!(fs::read_to_string(&path).unwrap(), external);
            fs::write(&path, &confirmed).unwrap();
            let permissions = fs::metadata(&path).unwrap().permissions();
            let mut readonly = permissions.clone();
            readonly.set_readonly(true);
            fs::set_permissions(&path, readonly).unwrap();
            let result = set_auto_exit(&mut app, true, 1);
            fs::set_permissions(&path, permissions).unwrap();
            assert!(result.is_err());
            assert_eq!(app.source, confirmed);
            assert_eq!(fs::read_to_string(&path).unwrap(), confirmed);
            set_auto_exit(&mut app, true, i32::MIN).unwrap();
            let reloaded = Application::read(&path).unwrap();
            assert!(reloaded.settings.auto_exit);
            assert_eq!(reloaded.settings.auto_exit_seconds, i32::MIN);
        }
    }
}
impl Editor {
    pub fn load(root: &Path) -> Result<Self, Message> {
        fs::create_dir_all(root.join("profiles")).map_err(|e| Message::from(e.to_string()))?;
        let path = root.join("configuration.ini");
        if !path.exists() {
            let library = Library {
                directory: root.join("profiles"),
            };
            let mut selection = String::new();
            if library.scan(None).profiles.is_empty()
                && fs::read_dir(&library.directory)
                    .map_err(|e| Message::from(e.to_string()))?
                    .next()
                    .is_none()
            {
                let default = library.directory.join("mac-default.typing.ini");
                guarded_write(
                    &default,
                    include_bytes!("../resources/prototype.typing.ini"),
                    None,
                    false,
                )?;
                selection = "profiles/mac-default.typing.ini".into();
            }
            guarded_write(
                &path,
                format!("[common]\n\n[profiles]\nactive={selection}\n").as_bytes(),
                None,
                false,
            )?;
        }
        let application = Application::read(&path)?;
        let (document, message) = match application.selected.as_deref() {
            Some(p) => match Document::open(p, None) {
                Ok(d) => (d, Message::from("")),
                Err(e) => (Document::new("Untitled"), e),
            },
            None => (
                Document::new("Untitled"),
                msg!(
                    "mac.message.choose_or_create_a_profile_then_set_as_active",
                    "Choose or create a profile, then Set as active."
                ),
            ),
        };
        Ok(Self {
            application,
            library: Library {
                directory: root.join("profiles"),
            },
            document,
            message,
        })
    }
    pub fn catalog(&self) -> Catalog {
        self.library.scan(self.application.settings.global_hotkey)
    }
    pub fn profile(&self) -> Result<Profile, Message> {
        Profile::parse(&self.document.text, self.application.settings.global_hotkey)
    }
    pub fn open(&mut self, path: &Path) -> Result<(), Message> {
        self.document = Document::open(path, self.application.settings.global_hotkey)?;
        Ok(())
    }
    pub fn save(&mut self, path: Option<&Path>, overwrite: bool) -> Result<(), Message> {
        let destination = match path {
            Some(p) => p.to_path_buf(),
            None => match &self.document.path {
                Some(p) => p.clone(),
                None => self.library.destination(
                    &self.profile()?.name,
                    self.application.settings.global_hotkey,
                )?,
            },
        };
        self.library.save(
            &mut self.document,
            &destination,
            overwrite,
            self.application.settings.global_hotkey,
        )
    }
    pub fn named(&mut self, name: &str, copy: bool) -> Result<(), Message> {
        self.library
            .check_name(name, None, self.application.settings.global_hotkey)?;
        let mut doc = if copy {
            Document::untitled(self.document.text.clone())
        } else {
            Document::new(name)
        };
        doc.rename(name)?;
        self.document = doc;
        Ok(())
    }
    pub fn rename(&mut self, name: &str) -> Result<(), Message> {
        self.library.check_name(
            name,
            self.document.path.as_deref(),
            self.application.settings.global_hotkey,
        )?;
        self.document.rename(name)
    }
    pub fn import(&mut self, path: &Path, name: &str) -> Result<(), Message> {
        self.library
            .check_name(name, None, self.application.settings.global_hotkey)?;
        self.document = import_document(
            &fs::read_to_string(path).map_err(|e| Message::from(e.to_string()))?,
            path.file_name()
                .is_some_and(|n| n.to_string_lossy().ends_with(".typing.ini")),
            name,
            self.application.settings.global_hotkey,
        )?;
        Ok(())
    }
    pub fn remove(&mut self, active: Option<&Path>) -> Result<(), Message> {
        self.library.remove(&self.document, active)?;
        self.document = Document::new("Untitled");
        Ok(())
    }
}
pub fn compatibility(profile: &Profile) -> Vec<(usize, Message)> {
    profile
        .entries
        .iter()
        .filter_map(|entry| {
            let single = format!(
                "[profile]\nversion=1\nname=Check\n[modekeys]\n{}\n[hotkeys]\n{}\n",
                if entry.section == "modekeys" {
                    format!("{}={}", entry.input, entry.action)
                } else {
                    String::new()
                },
                if entry.section == "hotkeys" {
                    format!("{}={}", entry.input, entry.action)
                } else {
                    String::new()
                }
            );
            let trigger = entry.chord;
            let m = trigger.modifiers;
            use typing_core::{Command, Key, Modifiers as M};
            let reserved = [
                M::CONTROL,
                M::LEFT_CONTROL,
                M::RIGHT_CONTROL,
                M::COMMAND,
                M::LEFT_COMMAND,
                M::RIGHT_COMMAND,
                M::ALT,
                M::RIGHT_ALT,
            ]
            .into_iter()
            .any(|f| m.contains(f));
            let option = m.contains(M::LEFT_ALT);
            let shift = [M::SHIFT, M::LEFT_SHIFT, M::RIGHT_SHIFT]
                .into_iter()
                .any(|f| m.contains(f));
            let output_flags = match &entry.command {
                Command::Keys(c) | Command::Movement(c) => c
                    .output_keys()
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(|k| crate::plan::native(k).ok())
                    .fold(0, |f, k| f | crate::plan::modifier(k)),
                Command::Navigate(n) => {
                    (if n.select { 1 << 17 } else { 0 })
                        | (if matches!(
                            n.movement,
                            typing_core::Navigation::WordLeft | typing_core::Navigation::WordRight
                        ) {
                            1 << 19
                        } else {
                            0
                        })
                }
                _ => 0,
            };
            let trigger_error = if matches!(entry.command, Command::ModeKey)
                && (!matches!(trigger.key, Key::LEFT_ALT | Key::CAPS_LOCK) || m != M::default())
            {
                Some(msg!(
                    "mac.trigger.option",
                    "Only Caps Lock and Left Option mode gestures are supported on Mac."
                ))
            } else if trigger.key == Key::CAPS_LOCK && !matches!(entry.command, Command::ModeKey)
                || m.contains(M::CAPS_LOCK) && !profile.config.mode_keys().contains(&Key::CAPS_LOCK)
            {
                Some(msg!(
                    "mac.caps.mode_required",
                    "Use Caps Lock as a Mode key before configuring Caps Lock chords."
                ))
            } else if reserved || option && !matches!(trigger.key, Key::BACK | Key::DELETE) {
                Some(msg!(
                    "mac.trigger.reserved",
                    "This modifier trigger is reserved for native Mac shortcuts."
                ))
            } else if shift
                && !matches!(
                    entry.command,
                    Command::Navigate(typing_core::NavigationAction { select: true, .. })
                        | Command::Step(_)
                        | Command::ToggleSelection
                        | Command::Exit
                )
                && output_flags & (1 << 17) == 0
            {
                Some(msg!(
                    "mac.trigger.shift",
                    "A Shift trigger requires selection or an output containing Shift."
                ))
            } else if option && output_flags & (1 << 19) == 0 {
                Some(msg!(
                    "mac.trigger.deletion",
                    "Option deletion triggers require an Option output chord."
                ))
            } else {
                None
            };
            let result =
                Profile::parse(&single, None).and_then(|p| crate::plan::validate(&p.config));
            trigger_error.or_else(|| result.err()).map(|error| {
                (
                    entry.line,
                    if entry.enabled {
                        error
                    } else {
                        msg!("mac.entry.disabled", "Disabled: {error}", error = error)
                    },
                )
            })
        })
        .collect()
}

pub fn validate_native(profile: &Profile) -> Result<(), Message> {
    let issues = compatibility(profile);
    let errors = profile
        .entries
        .iter()
        .filter(|e| e.enabled)
        .filter_map(|e| {
            issues
                .iter()
                .find(|(line, _)| *line == e.line)
                .map(|(_, message)| {
                    msg!(
                        "mac.entry.line",
                        "Line {line}: {error}",
                        line = e.line,
                        error = message
                    )
                })
        })
        .collect::<Vec<_>>();
    if errors.is_empty() {
        crate::plan::validate(&profile.config)
    } else {
        Err(Message::join(errors, "\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_chord_labels_preserve_literal_profile_meanings() {
        for (source, native) in [
            ("LMenu", "Left Option"),
            ("RMenu+Back", "Right Option+Back"),
            ("Alt+Delete", "Option+Delete"),
            ("LCommand+LShiftKey+C", "Left Command+Left Shift+C"),
            (
                "RControlKey+RShiftKey+RCommand+C",
                "Right Control+Right Shift+Right Command+C",
            ),
            ("Control+C", "Control+C"),
            ("LWin+C", "LWin+C"),
        ] {
            assert_eq!(display_chord(source), native);
            let restored = source_chord(native);
            assert_eq!(restored, source);
            assert_eq!(
                restored.parse::<typing_core::Chord>().unwrap(),
                source.parse().unwrap()
            );
            assert_eq!(source_chord(source), source);
        }
        assert_eq!(display_chord("move_left"), "move_left");
    }

    fn root() -> std::path::PathBuf {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let p = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
            "../target/macos-m6/model-{}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&p).unwrap();
        p
    }
    #[test]
    fn bootstrap_restart_guarded_save_and_external_identity() {
        let root = root();
        let mut e = Editor::load(&root).unwrap();
        let original = e.document.text.clone();
        assert_eq!(e.profile().unwrap().name, "Mac Navigation");
        assert!(e.application.selected.as_ref().unwrap().starts_with(&root));
        e.document
            .edit(None, "modekeys", "F1", "Left", None)
            .unwrap();
        e.save(None, false).unwrap();
        assert_ne!(e.document.text, original);
        let reload = Editor::load(&root).unwrap();
        assert_eq!(reload.document.text, e.document.text);
        let path = e.document.path.clone().unwrap();
        std::fs::write(&path, original).unwrap();
        e.document.rename("Changed").unwrap();
        assert!(e.save(None, false).is_err());
        assert!(e.document.dirty());
        let external = root.join("external.typing.ini");
        e.save(Some(&external), false).unwrap();
        assert_eq!(e.document.path, Some(external));
    }
    #[test]
    fn unsupported_import_is_preserved_and_can_be_disabled() {
        let source = "[profile]\nversion=1\nname=Windows\n[modekeys]\nCapsLock=mode\nT=switch_win1\n[hotkeys]\n";
        let profile = Profile::parse(source, None).unwrap();
        assert!(validate_native(&profile).is_err());
        let mut document = Document::untitled(source.into());
        for line in [5, 6] {
            document.set_enabled(line, false, None).unwrap();
        }
        let profile = Profile::parse(&document.text, None).unwrap();
        validate_native(&profile).unwrap();
        assert_eq!(profile.entries.len(), 2);
        assert!(profile.entries.iter().all(|e| !e.enabled));
    }
    #[test]
    fn caps_mode_chords_and_output_validate_together_without_rewriting_source() {
        let source = "[profile]\nversion=1\nname=Caps\n[modekeys]\nCapsLock=mode\nLMenu=mode\n[hotkeys]\nCapsLock+J=move_left\nCapsLock+Space=CapsLock\n";
        let profile = Profile::parse(source, None).unwrap();
        validate_native(&profile).unwrap();
        assert!(compatibility(&profile).is_empty());
        let missing = source.replace("CapsLock=mode\n", "");
        assert!(validate_native(&Profile::parse(&missing, None).unwrap()).is_err());
    }
    #[test]
    fn selected_missing_profile_does_not_fall_back() {
        let root = root();
        let mut e = Editor::load(&root).unwrap();
        e.application
            .remember(&root.join("missing.typing.ini"))
            .unwrap();
        let e = Editor::load(&root).unwrap();
        assert!(!e.message.is_empty());
        assert!(e.document.path.is_none());
    }
    #[test]
    fn all_file_actions_keep_saved_and_active_identities_separate() {
        let root = root();
        let mut e = Editor::load(&root).unwrap();
        let original = e.document.clone();
        let remembered = e.application.selected.clone();
        e.named("Empty", false).unwrap();
        assert!(e.profile().unwrap().entries.is_empty());
        e.document
            .edit(None, "modekeys", "J", "move_right", None)
            .unwrap();
        e.save(None, false).unwrap();
        let saved = e.document.clone();
        assert_eq!(e.application.selected, remembered, "Save must not activate");
        e.named("Copied", true).unwrap();
        assert_eq!(e.profile().unwrap().entries.len(), 1);
        e.rename("Renamed").unwrap();
        e.save(None, false).unwrap();
        assert!(e.rename("Mac Navigation").is_err());
        e.remove(None).unwrap();
        assert!(!e.catalog().profiles.iter().any(|p| p.name == "Renamed"));
        e.open(original.path.as_ref().unwrap()).unwrap();
        assert!(e.remove(e.application.selected.clone().as_deref()).is_err());
        e.import(saved.path.as_ref().unwrap(), "Imported").unwrap();
        e.save(None, false).unwrap();
        assert!(saved.path.as_ref().unwrap().exists());
        assert!(e.import(saved.path.as_ref().unwrap(), "Empty").is_err());
        assert_eq!(e.application.selected, remembered);
    }
    #[test]
    fn native_capabilities_preserve_control_and_reserved_trigger_meanings() {
        let source = "[profile]\nversion=1\nname=Literal\n[modekeys]\nLMenu=mode\nC=Control+C\n[hotkeys]\nCommand+J=Left\n";
        let mut d = Document::untitled(source.into());
        let p = Profile::parse(&d.text, None).unwrap();
        assert_eq!(compatibility(&p).len(), 1);
        assert!(validate_native(&p).is_err());
        d.set_enabled(8, false, None).unwrap();
        let p = Profile::parse(&d.text, None).unwrap();
        validate_native(&p).unwrap();
        assert!(d.text.contains("Control+C"));
    }
}

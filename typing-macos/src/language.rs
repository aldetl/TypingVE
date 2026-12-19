//! Main-thread language adapter and weak native text bindings; no input ownership.
use crate::profile_controls::{Obj, send, text};
use objc2::{rc::Weak, runtime::AnyObject};
use objc2_foundation::NSString;
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
};
use typing_core::{Message, msg};
use typing_host::languages::{Platform, Service, Snapshot};

pub struct Adapter {
    pub resources: PathBuf,
    pub preference: PathBuf,
    pub preferred: Vec<String>,
}
pub const ENGLISH_GUIDE: &str = include_str!("../../docs/USER_GUIDE_MACOS.md");
impl Platform for Adapter {
    fn english_guide(&self) -> &str {
        ENGLISH_GUIDE
    }
    fn language_directory(&self) -> &Path {
        &self.resources
    }
    fn preferred_languages(&self) -> Vec<String> {
        self.preferred.clone()
    }
    fn read_selection(&self) -> Result<Option<String>, Message> {
        match std::fs::read_to_string(&self.preference) {
            Ok(v) => Ok(Some(v)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(msg!(
                "mac.language.read",
                "Cannot read the language preference: {error}",
                error = e.to_string()
            )),
        }
    }
    fn write_selection(&self, id: &str) -> Result<(), Message> {
        let old = match std::fs::read(&self.preference) {
            Ok(b) => Some(b),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => {
                return Err(msg!(
                    "mac.language.read",
                    "Cannot read the language preference: {error}",
                    error = e.to_string()
                ));
            }
        };
        std::fs::create_dir_all(self.preference.parent().unwrap()).map_err(|e| {
            msg!(
                "mac.language.write",
                "Cannot save the language preference: {error}",
                error = e.to_string()
            )
        })?;
        typing_host::profiles::guarded_write(
            &self.preference,
            format!("{id}\n").as_bytes(),
            old.as_deref(),
            false,
        )
        .map_err(|e| {
            msg!(
                "mac.language.write",
                "Cannot save the language preference: {error}",
                error = e
            )
        })
    }
}
struct Language {
    adapter: Adapter,
    service: Service,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Title,
    Label,
    Value,
    Placeholder,
    Text,
    Tip,
    Accessibility,
}
struct Binding {
    object: Weak<AnyObject>,
    field: Field,
    message: Message,
}
thread_local! {
 static CURRENT:RefCell<Option<Language>>=const{RefCell::new(None)};
 static BINDINGS:RefCell<Vec<Binding>>=const{RefCell::new(Vec::new())};
 static TARGET:RefCell<Option<Weak<AnyObject>>>=const{RefCell::new(None)};
}
pub fn initialize(root: &Path, bundle_resources: &Path) {
    let bundle: Obj = send![objc2::class!(NSBundle), mainBundle];
    let resource: Option<Obj> = send![&*bundle, resourceURL];
    let path: Option<objc2::rc::Retained<NSString>> = resource.and_then(|url| send![&*url, path]);
    let resources = path
        .map(|p| PathBuf::from(p.to_string()).join("languages"))
        .unwrap_or_else(|| bundle_resources.to_path_buf());
    let languages: Obj = send![objc2::class!(NSLocale), preferredLanguages];
    let n: usize = send![&*languages, count];
    let preferred = (0..n)
        .map(|i| {
            let value: objc2::rc::Retained<NSString> = send![&*languages,objectAtIndex:i];
            value.to_string().replace('_', "-")
        })
        .collect();
    install(Adapter {
        resources,
        preference: root.join("language.txt"),
        preferred,
    });
}
pub fn install(adapter: Adapter) {
    let service = Service::initialize(&adapter);
    CURRENT.with(|c| *c.borrow_mut() = Some(Language { adapter, service }));
}
pub fn snapshot() -> std::sync::Arc<Snapshot> {
    CURRENT.with(|c| {
        c.borrow()
            .as_ref()
            .map(|l| l.service.snapshot.clone())
            .unwrap_or_else(|| std::sync::Arc::new(Snapshot::english_with_guide(0, ENGLISH_GUIDE)))
    })
}
pub fn render(message: &Message) -> String {
    snapshot().render(message)
}
pub fn notice() -> Option<Message> {
    CURRENT.with(|c| {
        let c = c.borrow();
        let l = c.as_ref()?;
        let messages = l
            .service
            .notice
            .iter()
            .cloned()
            .chain(l.service.catalog.diagnostics.iter().cloned())
            .collect::<Vec<_>>();
        (!messages.is_empty()).then(|| Message::join(messages, "\n"))
    })
}
pub fn choices() -> (String, String, Vec<(String, String)>) {
    CURRENT.with(|c| {
        let c = c.borrow();
        if let Some(l) = c.as_ref() {
            (
                l.service.requested.clone(),
                l.service.snapshot.name.clone(),
                l.service
                    .catalog
                    .choices
                    .iter()
                    .map(|c| (c.id.clone(), c.name.clone()))
                    .collect(),
            )
        } else {
            (
                "system".into(),
                "English".into(),
                vec![("en".into(), "English".into())],
            )
        }
    })
}
pub fn rescan() {
    CURRENT.with(|c| {
        if let Some(l) = c.borrow_mut().as_mut() {
            l.service.rescan(&l.adapter);
        }
    });
}
pub fn select(id: &str) -> Result<(), Message> {
    CURRENT.with(|c| {
        let mut c = c.borrow_mut();
        let l = c.as_mut().expect("language adapter initialized");
        let prepared = l.service.prepare(id, &l.adapter)?;
        l.service.commit(prepared, &l.adapter)
    })?;
    refresh();
    TARGET.with(|t| {
        if let Some(target) = t.borrow().as_ref().and_then(Weak::load) {
            let _: () = send![&*target,languageChanged:None::<&AnyObject>];
        }
    });
    Ok(())
}
pub fn refresh_target(target: &AnyObject) {
    TARGET.with(|t| *t.borrow_mut() = Some(Weak::new(target)));
}
fn apply(object: &AnyObject, field: Field, value: &str) {
    let value = text(value);
    match field {
        Field::Title => {
            let _: () = send![object,setTitle:&*value];
        }
        Field::Label => {
            let _: () = send![object,setLabel:&*value];
        }
        Field::Value => {
            let _: () = send![object,setStringValue:&*value];
        }
        Field::Placeholder => {
            let _: () = send![object,setPlaceholderString:&*value];
        }
        Field::Text => {
            let selection: objc2_foundation::NSRange = send![object, selectedRange];
            let scroll: Option<Obj> = send![object, enclosingScrollView];
            let clip: Option<Obj> = scroll.as_ref().map(|s| send![&**s, contentView]);
            let origin: Option<objc2_foundation::NSRect> =
                clip.as_ref().map(|c| send![&**c, bounds]);
            let _: () = send![object,setString:&*value];
            let length = value.length();
            let start = selection.location.min(length);
            let _: () = send![object,setSelectedRange:objc2_foundation::NSRange::new(start,selection.length.min(length-start))];
            if let (Some(clip), Some(bounds)) = (clip, origin) {
                let _: () = send![&*clip,scrollToPoint:bounds.origin];
            }
        }
        Field::Tip => {
            let _: () = send![object,setToolTip:&*value];
        }
        Field::Accessibility => {
            let _: () = send![object,setAccessibilityLabel:&*value];
        }
    }
    if send![object,respondsToSelector:objc2::sel!(setNeedsLayout:)] {
        let _: () = send![object,setNeedsLayout:true];
    }
    if send![object,respondsToSelector:objc2::sel!(superview)] {
        let parent: Option<Obj> = send![object, superview];
        if let Some(parent) = parent {
            let _: () = send![&*parent,setNeedsLayout:true];
        }
    }
}
pub fn bind(object: &AnyObject, field: Field, message: Message) {
    let unchanged = BINDINGS.with(|b| {
        b.borrow().iter().any(|v| {
            v.field == field
                && v.message == message
                && v.object.load().is_some_and(|o| std::ptr::eq(&*o, object))
        })
    });
    if unchanged {
        return;
    }
    apply(object, field, &render(&message));
    BINDINGS.with(|b| {
        let mut b = b.borrow_mut();
        b.retain(|v| {
            v.object
                .load()
                .is_some_and(|o| !(std::ptr::eq(&*o, object) && v.field == field))
        });
        b.push(Binding {
            object: Weak::new(object),
            field,
            message,
        });
    });
}
pub fn refresh() {
    let snapshot = snapshot();
    BINDINGS.with(|b| {
        b.borrow_mut().retain(|binding| {
            if let Some(o) = binding.object.load() {
                apply(&o, binding.field, &snapshot.render(&binding.message));
                true
            } else {
                false
            }
        })
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    fn root() -> PathBuf {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
            "../target/macos-m9/language-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&root).unwrap();
        root
    }
    fn adapter(root: &Path) -> Adapter {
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
        std::fs::write(resources.join("en.md"), ENGLISH_GUIDE).unwrap();
        std::fs::write(
            resources.join("zh-CN.md"),
            include_str!("../resources/languages/zh-CN.md"),
        )
        .unwrap();
        Adapter {
            resources,
            preference: root.join("language.txt"),
            preferred: vec!["en-US".into()],
        }
    }
    #[test]
    fn mac_adapter_switch_restart_failure_and_catalog_completeness() {
        let root = root();
        install(adapter(&root));
        assert_eq!(snapshot().id, "en");
        assert_eq!(snapshot().guide, ENGLISH_GUIDE);
        assert_eq!(choices().0, "system");
        select("zh-CN").unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("language.txt")).unwrap(),
            "zh-CN\n"
        );
        assert_eq!(
            render(&msg!("mac.settings.language", "Language:")),
            "语言："
        );
        assert_eq!(
            snapshot().guide,
            include_str!("../resources/languages/zh-CN.md")
        );
        let revision = snapshot().revision;
        assert!(select("unavailable").is_err());
        assert_eq!(snapshot().revision, revision);
        assert_eq!(choices().0, "zh-CN");
        install(adapter(&root));
        assert_eq!(snapshot().id, "zh-CN");
        let baseline = typing_host::languages::english();
        let chinese = typing_host::languages::Profile::parse(
            &std::fs::read_to_string(adapter(&root).resources.join("zh-CN.ini")).unwrap(),
            Some(baseline),
        )
        .unwrap();
        for (id, english) in baseline
            .strings
            .iter()
            .filter(|(id, _)| id.starts_with("mac."))
        {
            assert!(!english.is_empty());
            assert!(
                chinese.strings.get(id).is_some_and(|s| !s.is_empty()),
                "{id}"
            );
        }
        assert!(render(&Message::new("mac.help.introduction", "", vec![])).contains("Vim 风格"));
        // An unusable preference destination must not publish a prepared language.
        CURRENT.with(|c| {
            let mut c = c.borrow_mut();
            let l = c.as_mut().unwrap();
            l.adapter.preference = root.join("blocked");
            std::fs::create_dir(&l.adapter.preference).unwrap();
        });
        let before = snapshot();
        assert!(select("en").is_err());
        assert_eq!(snapshot().revision, before.revision);
        assert_eq!(choices().0, "zh-CN");
        assert_eq!(
            std::fs::read_to_string(root.join("language.txt")).unwrap(),
            "zh-CN\n"
        );
    }
    #[test]
    fn mac_adapter_invalid_preference_and_missing_resources_use_nonfatal_english() {
        let root = root();
        std::fs::write(root.join("language.txt"), "bad/preference").unwrap();
        let mut native = adapter(&root);
        native.resources = root.join("absent");
        install(native);
        assert_eq!(snapshot().id, "en");
        assert_eq!(snapshot().guide, ENGLISH_GUIDE);
        assert!(notice().is_some());
        assert_eq!(
            std::fs::read_to_string(root.join("language.txt")).unwrap(),
            "bad/preference"
        );
        select("en").unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("language.txt")).unwrap(),
            "en\n"
        );
    }
}

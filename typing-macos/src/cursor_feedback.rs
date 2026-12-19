//! Mac feedback configuration and geometry; the application remains the single store.
use typing_core::{Config, Message, msg};
use typing_host::{
    Feedback,
    profiles::{Application, guarded_write},
};
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub enabled: bool,
    pub radius: f64,
    pub opacity: f64,
    pub color: [u8; 3],
}
impl Style {
    pub fn read(config: &Config) -> Result<Self, Message> {
        let feedback = Feedback::from_config(config).map_err(|error| {
            msg!(
                "mac.cursor.invalid",
                "Cursor feedback settings are invalid: {error}",
                error = error
            )
        })?;
        Ok(Self {
            enabled: feedback.command_tip
                && (config.common.contains_key("mode_cursor_tip")
                    || config.common.contains_key("mode_mouse_tip")),
            radius: f64::from(feedback.radius),
            opacity: f64::from(feedback.opacity) / 100.,
            color: feedback.command_color,
        })
    }
}
/// Update only the preferred feedback key, keeping unrelated source bytes and line endings.
fn source_with_enabled(source: &str, enabled: bool) -> String {
    let ending = if source.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let value = if enabled { "on" } else { "off" };
    let entry = format!("mode_cursor_tip={value}{ending}");
    let lines = source.split_inclusive('\n').collect::<Vec<_>>();
    let mut common = false;
    let mut header = None;
    let mut keys = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let line = line.trim_start_matches('\u{feff}').trim();
        if line.starts_with('[') && line.ends_with(']') {
            common = line == "[common]";
            if common {
                header = Some(i);
            }
        } else if common
            && line
                .split_once('=')
                .is_some_and(|(key, _)| key.trim() == "mode_cursor_tip")
        {
            keys.push(i);
        }
    }
    let mut output = String::new();
    for (i, line) in lines.iter().enumerate() {
        if keys.contains(&i) {
            if keys.last() == Some(&i) {
                output.push_str(&entry);
            }
            continue;
        }
        output.push_str(line);
        if keys.is_empty() && header == Some(i) {
            if !output.ends_with('\n') {
                output.push_str(ending);
            }
            output.push_str(&entry);
        }
    }
    if header.is_none() {
        if !output.is_empty() && !output.ends_with('\n') {
            output.push_str(ending);
        }
        output.push_str("[common]");
        output.push_str(ending);
        output.push_str(&entry);
    }
    output
}
pub fn set_enabled(application: &mut Application, enabled: bool) -> Result<Style, Message> {
    let source = source_with_enabled(&application.source, enabled);
    let candidate = Application::parse(application.path.clone(), source)?;
    let style = Style::read(&candidate.settings)?;
    guarded_write(
        &application.path,
        candidate.source.as_bytes(),
        Some(application.source.as_bytes()),
        false,
    )?;
    *application = candidate;
    Ok(style)
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}
impl Rect {
    fn valid(self) -> bool {
        [
            self.x,
            self.y,
            self.width,
            self.height,
            self.x + self.width,
            self.y + self.height,
        ]
        .into_iter()
        .all(f64::is_finite)
            && self.width > 0.
            && self.height > 0.
    }
}
pub fn bounds(point: (f64, f64), screens: &[Rect], radius: f64) -> Option<Rect> {
    if !point.0.is_finite() || !point.1.is_finite() || !radius.is_finite() || radius <= 0. {
        return None;
    }
    let screen = screens.iter().copied().find(|s| {
        s.valid()
            && point.0 >= s.x
            && point.0 < s.x + s.width
            && point.1 >= s.y
            && point.1 < s.y + s.height
    })?;
    let side = (radius * 2.).min(screen.width).min(screen.height);
    if !side.is_finite() || side <= 0. {
        return None;
    }
    Some(Rect {
        x: point.0.clamp(screen.x, screen.x + screen.width - side),
        y: (point.1 - side).clamp(screen.y, screen.y + screen.height - side),
        width: side,
        height: side,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mac_default_alias_and_appearance() {
        let parse = |s: &str| Style::read(&Config::parse_explicit(s).unwrap());
        let off = parse("").unwrap();
        assert!(!off.enabled);
        assert_eq!(
            (off.radius, off.opacity, off.color),
            (15., 0.5, [255, 224, 192])
        );
        let on =
            parse("[common]\nmode_mouse_tip=on\ntip_radius=24\ntip_opacity=60\ntip_color_r=1\n")
                .unwrap();
        assert!(on.enabled);
        assert_eq!((on.radius, on.opacity, on.color), (24., 0.6, [1, 224, 192]));
        assert!(
            !parse("[common]\nmode_cursor_tip=off\nmode_mouse_tip=on")
                .unwrap()
                .enabled
        );
        assert!(parse("[common]\nmode_cursor_tip=on\nmode_mouse_tip=bad").is_err());
        assert!(parse("[common]\ntip_radius=999").is_err());
    }
    #[test]
    fn guarded_setting_save_preserves_source_selection_and_external_changes() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../target/macos-m11/config-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("configuration.ini");
        let source = "\u{feff}; note\r\n[profiles]\r\nactive=profiles/custom.typing.ini\r\n[common]\r\nmode_mouse_tip=off\r\ntip_radius=22\r\n; retained\r\n";
        std::fs::write(&path, source).unwrap();
        let mut app = Application::read(&path).unwrap();
        let selected = app.selected.clone();
        let style = set_enabled(&mut app, true).unwrap();
        assert!(style.enabled);
        assert_eq!(style.radius, 22.);
        assert_eq!(app.selected, selected);
        assert!(app.source.starts_with("\u{feff}; note\r\n"));
        assert!(
            app.source
                .contains("mode_mouse_tip=off\r\ntip_radius=22\r\n; retained\r\n")
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), app.source);
        let before = app.source.clone();
        std::fs::write(&path, format!("{before}; external\r\n")).unwrap();
        assert!(set_enabled(&mut app, false).is_err());
        assert_eq!(app.source, before);
        assert!(
            std::fs::read_to_string(&path)
                .unwrap()
                .ends_with("; external\r\n")
        );
        std::fs::write(&path, &before).unwrap();
        let permissions = std::fs::metadata(&path).unwrap().permissions();
        let mut readonly = permissions.clone();
        readonly.set_readonly(true);
        std::fs::set_permissions(&path, readonly).unwrap();
        let failed = set_enabled(&mut app, false);
        std::fs::set_permissions(&path, permissions).unwrap();
        assert!(failed.is_err());
        assert_eq!(app.source, before);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
        for source in [
            "[profiles]\nactive=x",
            "[common]",
            "[common]\nmode_cursor_tip=off\n[profiles]\nactive=x\n",
            "[common]\nmode_cursor_tip=off\nmode_cursor_tip=off\n",
        ] {
            let result = source_with_enabled(source, true);
            assert_eq!(result.matches("mode_cursor_tip=").count(), 1);
            assert!(result.contains("mode_cursor_tip=on"));
        }
    }
    #[test]
    fn pointer_bounds_cover_edges_negative_origins_gaps_and_small_displays() {
        let screens = [
            Rect {
                x: 0.,
                y: 0.,
                width: 1920.,
                height: 1080.,
            },
            Rect {
                x: -1280.,
                y: -200.,
                width: 1280.,
                height: 800.,
            },
            Rect {
                x: 200.,
                y: 1080.,
                width: 1000.,
                height: 800.,
            },
        ];
        assert_eq!(
            bounds((100., 100.), &screens, 15.),
            Some(Rect {
                x: 100.,
                y: 70.,
                width: 30.,
                height: 30.
            })
        );
        for point in [
            (0., 0.),
            (1919., 1079.),
            (-1280., -200.),
            (-1., 599.),
            (1199., 1879.),
        ] {
            let b = bounds(point, &screens, 15.).unwrap();
            assert!(screens.iter().any(|s| b.x >= s.x
                && b.y >= s.y
                && b.x + b.width <= s.x + s.width
                && b.y + b.height <= s.y + s.height));
        }
        assert!(bounds((-10., 900.), &screens, 15.).is_none());
        assert!(bounds((f64::NAN, 0.), &screens, 15.).is_none());
        assert!(bounds((1., 1.), &[], 15.).is_none());
        assert_eq!(
            bounds(
                (1., 1.),
                &[Rect {
                    x: 0.,
                    y: 0.,
                    width: 10.,
                    height: 6.
                }],
                128.
            ),
            Some(Rect {
                x: 1.,
                y: 0.,
                width: 6.,
                height: 6.
            })
        );
    }
}

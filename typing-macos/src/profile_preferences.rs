//! Small Mac-only UI preferences, separate from profile selection and mappings.
use std::path::Path;
use typing_core::Message;
#[derive(Clone, Copy, Debug)]
pub struct Preferences {
    pub width: f64,
    pub height: f64,
    pub font: f64,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            width: 640.,
            height: 440.,
            font: 13.,
        }
    }
}
impl Preferences {
    pub fn read(root: &Path) -> Self {
        let Ok(s) = std::fs::read_to_string(root.join("ui-preferences.txt")) else {
            return Self::default();
        };
        let v = s
            .split_whitespace()
            .filter_map(|s| s.parse::<f64>().ok())
            .collect::<Vec<_>>();
        if v.len() == 3
            && v.iter().all(|v| v.is_finite())
            && v[0] >= 240.
            && v[1] >= 160.
            && (10.0..=48.0).contains(&v[2])
        {
            Self {
                width: v[0].min(32768.),
                height: v[1].min(32768.),
                font: v[2],
            }
        } else {
            Self::default()
        }
    }
    pub fn save(self, root: &Path) -> Result<(), Message> {
        let path = root.join("ui-preferences.txt");
        let previous = match std::fs::read(&path) {
            Ok(b) => Some(b),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.to_string().into()),
        };
        typing_host::profiles::guarded_write(
            &path,
            format!("{} {} {}\n", self.width, self.height, self.font).as_bytes(),
            previous.as_deref(),
            false,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn valid_preferences_round_trip_and_invalid_values_use_defaults() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
            "../target/macos-m6/preferences-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&root).unwrap();
        Preferences {
            width: 800.,
            height: 600.,
            font: 28.,
        }
        .save(&root)
        .unwrap();
        let p = Preferences::read(&root);
        assert_eq!((p.width, p.height, p.font), (800., 600., 28.));
        std::fs::write(root.join("ui-preferences.txt"), "NaN 400 13").unwrap();
        assert_eq!(Preferences::read(&root).width, 640.);
    }
}

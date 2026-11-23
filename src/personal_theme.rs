//! Portable local appearance presets, including an optional background photo.

use std::{io::Read, path::{Path, PathBuf}};
use anyhow::{Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use crate::{background_photo, settings::Settings, theme::Palette};

const MAX_FILE: u64 = 16 * 1024 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Style {
    pub palette: Palette,
    pub photo_opacity: f32,
    pub blur: u8,
    pub panel_opacity: f32,
    pub library_opacity: f32,
    pub list_opacity: f32,
    pub player_opacity: f32,
}

impl Style {
    pub fn capture(settings: &Settings, palette: Palette) -> Self {
        Self {
            palette,
            photo_opacity: settings.background_opacity,
            blur: settings.background_blur,
            panel_opacity: settings.panel_opacity,
            library_opacity: settings.library_opacity,
            list_opacity: settings.list_opacity,
            player_opacity: settings.player_opacity,
        }
    }

    fn validate(&self) -> Result<()> {
        for value in [self.photo_opacity, self.panel_opacity, self.library_opacity,
            self.list_opacity, self.player_opacity] {
            ensure!(value.is_finite() && (0.0..=1.0).contains(&value), "Invalid theme opacity");
        }
        ensure!(self.blur <= 100, "Invalid photo blur");
        Ok(())
    }

    pub fn apply(&self, settings: &mut Settings) {
        settings.personal_palette = Some(self.palette);
        settings.use_personal_palette = true;
        settings.background_opacity = self.photo_opacity;
        settings.background_blur = self.blur;
        settings.panel_opacity = self.panel_opacity;
        settings.library_opacity = self.library_opacity;
        settings.list_opacity = self.list_opacity;
        settings.player_opacity = self.player_opacity;
    }
}

#[derive(Serialize, Deserialize)]
struct Document {
    version: u8,
    name: String,
    style: Style,
    photo: Option<String>,
}

pub struct Outcome {
    pub names: Vec<String>,
    pub applied: Option<(Style, background_photo::Change)>,
    pub message: Option<String>,
}

pub enum Operation {
    List,
    Save { name: String, style: Style },
    Apply(String),
    Import(PathBuf),
    Export { name: String, style: Style, path: PathBuf },
}

fn filename(root: &Path, name: &str) -> PathBuf {
    root.join("personal-themes").join(format!("{:x}.spoty-theme", Sha256::digest(name.as_bytes())))
}

fn check_name(name: &str) -> Result<()> {
    ensure!(!name.trim().is_empty() && name.chars().count() <= 64
        && !name.chars().any(char::is_control), "Theme name must contain 1–64 characters");
    Ok(())
}

fn read(path: &Path) -> Result<Document> {
    let file = std::fs::File::open(path)?;
    ensure!(file.metadata()?.len() <= MAX_FILE, "Theme file is too large");
    let mut bytes = Vec::new();
    file.take(MAX_FILE + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= MAX_FILE, "Theme file is too large");
    let theme: Document = serde_json::from_slice(&bytes)?;
    ensure!(theme.version == 1, "Unsupported theme version");
    check_name(&theme.name)?;
    theme.style.validate()?;
    Ok(theme)
}

fn write(path: &Path, theme: &Document) -> Result<()> {
    let bytes = serde_json::to_vec_pretty(theme)?;
    ensure!(bytes.len() as u64 <= MAX_FILE, "Theme file is too large");
    fastframe_file::write(path, bytes)?;
    Ok(())
}

fn capture(root: &Path, name: String, style: Style) -> Result<Document> {
    let name = name.trim().to_owned();
    check_name(&name)?;
    style.validate()?;
    let path = root.join("background.jpg");
    let photo = if path.try_exists()? {
        let bytes = std::fs::read(path)?;
        ensure!(bytes.len() <= 10 * 1024 * 1024, "Background photo is too large to share");
        Some(STANDARD.encode(bytes))
    } else { None };
    Ok(Document { version: 1, name, style, photo })
}

fn apply(root: &Path, theme: &Document) -> Result<background_photo::Change> {
    let path = root.join("background.jpg");
    match &theme.photo {
        Some(encoded) => {
            let bytes = STANDARD.decode(encoded)?;
            background_photo::import_bytes(&bytes, &path)
        }
        None => {
            background_photo::remove(&path)?;
            Ok(background_photo::Change::Replace(None))
        }
    }
}

pub fn execute(root: &Path, operation: Operation) -> Result<Outcome> {
    let mut outcome = Outcome { names: Vec::new(), applied: None, message: None };
    match operation {
        Operation::List => {}
        Operation::Save { name, style } => {
            let theme = capture(root, name, style)?;
            write(&filename(root, &theme.name), &theme)?;
            outcome.message = Some("Theme saved".into());
        }
        Operation::Apply(name) => {
            let theme = read(&filename(root, &name))?;
            let photo = apply(root, &theme)?;
            outcome.applied = Some((theme.style, photo));
        }
        Operation::Import(path) => {
            let theme = read(&path)?;
            let photo = apply(root, &theme)?;
            write(&filename(root, &theme.name), &theme)?;
            outcome.applied = Some((theme.style, photo));
            outcome.message = Some("Theme imported".into());
        }
        Operation::Export { name, style, path } => {
            let theme = capture(root, name, style)?;
            write(&path, &theme)?;
            outcome.message = Some("Theme exported".into());
        }
    }
    if let Ok(entries) = std::fs::read_dir(root.join("personal-themes")) {
        for entry in entries.flatten().take(200) {
            if entry.path().extension().is_some_and(|ext| ext == "spoty-theme")
                && let Ok(theme) = read(&entry.path()) {
                outcome.names.push(theme.name);
            }
        }
    }
    outcome.names.sort();
    outcome.names.dedup();
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_import_keeps_the_existing_background() {
        let root = std::env::temp_dir().join(format!("spoty-theme-{}", rand::random::<u64>()));
        std::fs::create_dir_all(&root).unwrap();
        let background = root.join("background.jpg");
        std::fs::write(&background, b"previous photo").unwrap();
        let document = Document {
            version: 1, name: "Test".into(),
            style: Style::capture(&Settings::default(), Palette::dark()),
            photo: Some(STANDARD.encode(b"invalid image")),
        };
        let path = root.join("bad.spoty-theme");
        write(&path, &document).unwrap();
        assert!(execute(&root, Operation::Import(path.clone())).is_err());
        assert_eq!(std::fs::read(&background).unwrap(), b"previous photo");
        std::fs::remove_file(background).unwrap();
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(root).unwrap();
    }

    #[test]
    fn appearance_settings_survive_export_and_reject_invalid_values() {
        let settings = Settings {
            library_opacity: 0.75, background_blur: 42,
            ..Settings::default()
        };
        let style = Style::capture(&settings, Palette::light());
        let decoded: Style = serde_json::from_str(&serde_json::to_string(&style).unwrap()).unwrap();
        decoded.validate().unwrap();
        let mut restored = Settings::default();
        decoded.apply(&mut restored);
        assert_eq!(restored.library_opacity, 0.75);
        assert_eq!(restored.background_blur, 42);
        assert_eq!(restored.personal_palette, Some(Palette::light()));
        assert!(restored.use_personal_palette);
        let mut invalid = decoded;
        invalid.photo_opacity = f32::NAN;
        assert!(invalid.validate().is_err());
    }
}

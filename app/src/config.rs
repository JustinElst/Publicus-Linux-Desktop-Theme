//! The settings in `publicus.toml`.
//!
//! The file shipped with the sources holds the defaults. Changes made on one
//! machine are saved to `~/.config/publicus/publicus.toml`, which wins.

use crate::ctx::Ctx;
use anyhow::{bail, Context, Result};
use serde::Deserialize;
use std::path::PathBuf;

pub const VARIANTS: [&str; 2] = ["dark", "light"];
pub const ICON_SETS: [&str; 2] = ["morewaita", "papirus"];
/// The icon theme the app puts together for the MoreWaita set. It is the
/// same by night and by day.
pub const ICON_THEME: &str = "Publicus";

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Config {
    pub theme: Theme,
    #[serde(default)]
    pub icons: Icons,
    #[serde(default)]
    pub wallpaper: Wallpaper,
    pub flatpak: Flatpak,
}

/// The look itself is fixed: the Publicus design system on the Catppuccin
/// GTK theme. What is left to choose is day or night.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Theme {
    pub name: String,
    pub variant: String,
    pub link_gtk3: bool,
}

/// Both sets come with every folder in Publicus green.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Icons {
    /// `morewaita` or `papirus`. Settings files of earlier versions do not
    /// have it.
    #[serde(default = "default_icon_set")]
    pub set: String,
}

fn default_icon_set() -> String {
    ICON_SETS[0].to_string()
}

impl Default for Icons {
    fn default() -> Self {
        Icons { set: default_icon_set() }
    }
}

/// The scenes there are wallpapers of, in the order they are listed.
pub const WALLPAPER_SCENES: [&str; 8] =
    ["canvas", "run", "builder", "timeline", "portal", "agent", "answer", "search"];

/// `auto` fits the pictures to the screen; the others are a size by name.
pub const WALLPAPER_SIZES: [&str; 6] = ["auto", "1080p", "1440p", "4k", "5k", "8k"];

/// Settings files of earlier versions do not have this.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default)]
pub struct Wallpaper {
    /// Which of the scenes the desktop shows.
    pub scene: String,
    /// `auto`, or the size of the pictures whatever the screen is.
    pub size: String,
}

impl Default for Wallpaper {
    fn default() -> Self {
        Wallpaper { scene: WALLPAPER_SCENES[0].to_string(), size: WALLPAPER_SIZES[0].to_string() }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Flatpak {
    pub filesystems: Vec<String>,
    pub set_gtk_theme_env: bool,
}

fn capitalised(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

impl Config {
    /// The settings in effect and the file they came from.
    pub fn load(ctx: &Ctx) -> Result<(Config, PathBuf)> {
        let user = ctx.user_config_file();
        let path = if user.is_file() { user } else { ctx.defaults_file() };
        Ok((Self::read(&path)?, path))
    }

    fn read(path: &std::path::Path) -> Result<Config> {
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("reading {}", path.display()))?;
        let config: Config =
            toml::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
        config.validate().with_context(|| format!("in {}", path.display()))?;
        Ok(config)
    }

    pub fn validate(&self) -> Result<()> {
        let t = &self.theme;
        let check = |what: &str, value: &str, allowed: &[&str]| -> Result<()> {
            if !allowed.contains(&value) {
                bail!("{what} = \"{value}\" is not one of: {}", allowed.join(", "));
            }
            Ok(())
        };
        if t.name.is_empty() || !t.name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            bail!("theme.name = \"{}\" may only contain letters, digits and _", t.name);
        }
        check("theme.variant", &t.variant, &VARIANTS)?;
        check("icons.set", &self.icons.set, &ICON_SETS)?;
        check("wallpaper.scene", &self.wallpaper.scene, &WALLPAPER_SCENES)?;
        check("wallpaper.size", &self.wallpaper.size, &WALLPAPER_SIZES)?;
        Ok(())
    }

    /// Save as this machine's settings, keeping the comments of the defaults file.
    pub fn save_user(&self, ctx: &Ctx) -> Result<PathBuf> {
        self.validate()?;
        let template = std::fs::read_to_string(ctx.defaults_file())?;
        let mut doc: toml_edit::DocumentMut = template.parse().context("parsing publicus.toml")?;
        let list = |items: &[String]| {
            toml_edit::value(items.iter().map(String::as_str).collect::<toml_edit::Array>())
        };
        let t = &self.theme;
        doc["theme"]["name"] = toml_edit::value(&t.name);
        doc["theme"]["variant"] = toml_edit::value(&t.variant);
        doc["theme"]["link_gtk3"] = toml_edit::value(t.link_gtk3);
        doc["icons"]["set"] = toml_edit::value(&self.icons.set);
        doc["wallpaper"]["scene"] = toml_edit::value(&self.wallpaper.scene);
        doc["wallpaper"]["size"] = toml_edit::value(&self.wallpaper.size);
        doc["flatpak"]["filesystems"] = list(&self.flatpak.filesystems);
        doc["flatpak"]["set_gtk_theme_env"] = toml_edit::value(self.flatpak.set_gtk_theme_env);
        let path = ctx.user_config_file();
        std::fs::create_dir_all(path.parent().unwrap())?;
        std::fs::write(&path, doc.to_string())
            .with_context(|| format!("writing {}", path.display()))?;
        Ok(path)
    }

    /// Folder name of the built theme: `Publicus-Dark` or `Publicus-Light`.
    /// This follows the naming of `themes/build.sh`.
    pub fn theme_name(&self, variant: &str) -> String {
        format!("{}-{}", self.theme.name, capitalised(variant))
    }

    pub fn active_theme(&self) -> String {
        self.theme_name(&self.theme.variant)
    }

    /// The icon theme the desktop is switched to. Papirus has one per mode.
    pub fn icon_theme(&self) -> String {
        match self.icons.set.as_str() {
            "papirus" => format!("Papirus-{}", capitalised(&self.theme.variant)),
            _ => ICON_THEME.to_string(),
        }
    }
}

//! Where things live: the bundled sources, the user's home, and how progress
//! is reported (to the terminal or to the window).

use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq)]
pub enum Level {
    Step,
    Info,
    Warn,
}

pub type Sink = Arc<dyn Fn(Level, &str) + Send + Sync>;

#[derive(Clone)]
pub struct Ctx {
    /// Folder holding `publicus.toml`, `themes/` and `sources/`: the git
    /// checkout, or `usr/share/publicus` inside the AppImage.
    pub data: PathBuf,
    pub home: PathBuf,
    pub dry_run: bool,
    sink: Sink,
}

impl Ctx {
    pub fn detect(dry_run: bool, sink: Sink) -> Result<Ctx> {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .context("HOME is not set")?;
        Ok(Ctx { data: find_data()?, home, dry_run, sink })
    }

    pub fn with_sink(&self, sink: Sink) -> Ctx {
        Ctx { sink, ..self.clone() }
    }

    pub fn step(&self, msg: &str) {
        (self.sink)(Level::Step, msg);
    }
    pub fn info(&self, msg: &str) {
        (self.sink)(Level::Info, msg);
    }
    pub fn warn(&self, msg: &str) {
        (self.sink)(Level::Warn, msg);
    }

    /// True when running from a git checkout, where sources can be updated.
    pub fn is_checkout(&self) -> bool {
        self.data.join(".git").exists()
    }

    pub fn defaults_file(&self) -> PathBuf {
        self.data.join("publicus.toml")
    }
    pub fn themes_src(&self) -> PathBuf {
        self.data.join("themes")
    }
    pub fn morewaita_src(&self) -> PathBuf {
        self.data.join("sources/morewaita")
    }

    pub fn config_dir(&self) -> PathBuf {
        xdg("XDG_CONFIG_HOME").unwrap_or_else(|| self.home.join(".config"))
    }
    pub fn user_config_file(&self) -> PathBuf {
        self.config_dir().join("publicus/publicus.toml")
    }
    pub fn cache_dir(&self) -> PathBuf {
        xdg("XDG_CACHE_HOME").unwrap_or_else(|| self.home.join(".cache")).join("publicus")
    }
    pub fn state_dir(&self) -> PathBuf {
        xdg("XDG_STATE_HOME").unwrap_or_else(|| self.home.join(".local/state")).join("publicus")
    }
    pub fn themes_dest(&self) -> PathBuf {
        self.home.join(".themes")
    }
    /// Where icon themes of one user go; Flatpak apps can read it too.
    pub fn icons_dest(&self) -> PathBuf {
        xdg("XDG_DATA_HOME").unwrap_or_else(|| self.home.join(".local/share")).join("icons")
    }

    /// `/home/me/.themes` -> `~/.themes`, for messages.
    pub fn short(&self, path: &Path) -> String {
        match path.strip_prefix(&self.home) {
            Ok(rest) => format!("~/{}", rest.display()),
            Err(_) => path.display().to_string(),
        }
    }
}

fn xdg(var: &str) -> Option<PathBuf> {
    std::env::var_os(var).map(PathBuf::from).filter(|p| p.is_absolute())
}

fn is_data_dir(dir: &Path) -> bool {
    dir.join("publicus.toml").is_file() && dir.join("themes/build.sh").is_file()
}

fn find_data() -> Result<PathBuf> {
    if let Some(dir) = std::env::var_os("PUBLICUS_DATA").map(PathBuf::from) {
        if is_data_dir(&dir) {
            return Ok(dir);
        }
        bail!("PUBLICUS_DATA={} holds no publicus.toml and themes/", dir.display());
    }
    let mut starts = Vec::new();
    if let Some(appdir) = std::env::var_os("APPDIR") {
        starts.push(PathBuf::from(appdir).join("usr/share/publicus"));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(bin) = exe.parent() {
            starts.push(bin.join("../share/publicus"));
            starts.extend(bin.ancestors().map(Path::to_path_buf));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        starts.extend(cwd.ancestors().map(Path::to_path_buf));
    }
    for dir in starts {
        if is_data_dir(&dir) {
            return Ok(dir.canonicalize().unwrap_or(dir));
        }
    }
    bail!(
        "cannot find the theme sources (publicus.toml and themes/). \
         Run the AppImage, or run from a checkout of the Publicus-Linux-Desktop-Theme repository."
    )
}

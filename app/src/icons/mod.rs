//! The icons. There are two sets to choose from, both with every folder in
//! Publicus green:
//!
//! - `morewaita`: GNOME's own Adwaita icons with MoreWaita's extra app icons,
//!   put together as one theme called Publicus.
//! - `papirus`: the Papirus icon theme, which redraws nearly every app icon
//!   in its own flat style.

mod morewaita;
mod papirus;

use crate::config::Config;
use crate::ctx::Ctx;
use crate::util;
use anyhow::{bail, Result};
use std::process::Command;

/// The stamp a set leaves in a theme folder it installed. It tells which
/// sources the icons were made from, and that the folder is ours to replace.
const STAMP: &str = ".publicus-icons";

/// The sources in `sources/`, in the order they are listed.
const SOURCES: [&str; 3] = ["morewaita", "papirus-icon-theme", "papirus-folders"];

/// Identifies the bundled icon sources, to skip copying when nothing
/// changed. The AppImage ships a VERSIONS file; a checkout asks git.
pub fn sources_version(ctx: &Ctx) -> Option<String> {
    if let Ok(text) = std::fs::read_to_string(ctx.data.join("sources/VERSIONS")) {
        return Some(text.trim().to_string());
    }
    let mut lines = Vec::new();
    for name in SOURCES {
        // The commit the checkout pins this source to.
        let pinned = format!("HEAD:sources/{name}");
        let rev = util::query("git", &["-C", &ctx.data.to_string_lossy(), "rev-parse", &pinned])?;
        lines.push(format!("{name} {rev}"));
    }
    Some(lines.join("\n"))
}

/// Make sure the sources a set needs are there; a checkout can fetch them.
fn ensure_sources(ctx: &Ctx, present: impl Fn() -> bool) -> Result<()> {
    if present() {
        return Ok(());
    }
    if ctx.is_checkout() {
        ctx.info("icon sources are missing, fetching the git submodules");
        util::run(
            Command::new("git")
                .args(["submodule", "update", "--init", "--depth", "1"])
                .current_dir(&ctx.data),
        )?;
    }
    if !present() {
        bail!("the icon sources under {} are missing", ctx.data.join("sources").display());
    }
    Ok(())
}

/// Whether the desktop is set to an icon theme whose name starts with this.
fn desktop_uses(prefix: &str) -> bool {
    crate::desktop::get("org.gnome.desktop.interface", "icon-theme")
        .is_some_and(|name| name.starts_with(prefix))
}

pub fn install(ctx: &Ctx, cfg: &Config, force: bool) -> Result<()> {
    match cfg.icons.set.as_str() {
        "papirus" => papirus::install(ctx, cfg, force),
        _ => morewaita::install(ctx, force),
    }
}

/// Remove icons this program installed and no longer uses: the set that is
/// not chosen, and the Papirus that earlier versions put in `~/.icons`.
/// What the desktop is still set to stays.
pub fn remove_superseded(ctx: &Ctx, cfg: &Config) -> Result<()> {
    papirus::remove_from_old_place(ctx)?;
    match cfg.icons.set.as_str() {
        "papirus" => morewaita::remove(ctx),
        _ => papirus::remove(ctx),
    }
}

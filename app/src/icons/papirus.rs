//! The Papirus set: the Papirus icon theme with its folders in Publicus green.

use super::{desktop_uses, ensure_sources, sources_version, STAMP};
use crate::config::Config;
use crate::ctx::Ctx;
use crate::util;
use anyhow::{bail, Result};
use std::path::Path;
use std::process::Command;

const THEMES: [&str; 3] = ["Papirus", "Papirus-Dark", "Papirus-Light"];
/// The folder colour this program draws into Papirus.
const COLOR: &str = "publicus";

/// Bump when the folder drawing changes, so installed icons are made again.
const RECIPE: &str = "publicus-folders 2";

/// Papirus's green folder, and what Publicus puts in its place: the two
/// greens of the mark, with the glyph in the darkest green of the ramp.
const FOLDER_PAINT: [(&str, &str); 3] = [
    ("#60924b", "#0e7a3e"), // the back of the folder: green 700
    ("#87b158", "#3dcb7a"), // the front: green 400
    ("#2f3e1f", "#064723"), // the glyph on it: green 900
];

/// Draws the `publicus` folder colour into a copy of Papirus: every green
/// folder icon again, in the Publicus greens. papirus-folders then offers it
/// like any colour that ships with Papirus.
fn draw_publicus_folders(papirus: &Path) -> Result<usize> {
    let mut drawn = 0;
    for size in std::fs::read_dir(papirus)?.flatten() {
        // The @2x folders are links to the plain ones.
        if size.path().is_symlink() {
            continue;
        }
        let places = size.path().join("places");
        let Ok(entries) = std::fs::read_dir(&places) else { continue };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !(name.starts_with("folder-green") || name.starts_with("user-green")) {
                continue;
            }
            let to = places.join(name.replacen("-green", "-publicus", 1));
            util::remove(&to)?;
            if let Ok(target) = std::fs::read_link(entry.path()) {
                let target = target.to_string_lossy().replacen("-green", "-publicus", 1);
                std::os::unix::fs::symlink(target, &to)?;
            } else {
                let mut svg = std::fs::read_to_string(entry.path())?;
                for (green, publicus) in FOLDER_PAINT {
                    svg = svg.replace(green, publicus);
                }
                std::fs::write(&to, svg)?;
            }
            drawn += 1;
        }
    }
    if drawn == 0 {
        bail!("Papirus has no green folders to draw the Publicus ones from");
    }
    Ok(drawn)
}

pub fn install(ctx: &Ctx, cfg: &Config, force: bool) -> Result<()> {
    let dest = ctx.icons_dest();
    ctx.step(&format!("Installing the Papirus icons into {}", ctx.short(&dest)));
    if ctx.dry_run {
        ctx.info(&format!("would copy {} and colour the folders green", THEMES.join(", ")));
        return Ok(());
    }
    let source = ctx.data.join("sources/papirus-icon-theme");
    let script = ctx.data.join("sources/papirus-folders/papirus-folders");
    ensure_sources(ctx, || source.join("Papirus/index.theme").is_file() && script.is_file())?;

    let version = sources_version(ctx).map(|sources| format!("{sources}\n{RECIPE}"));
    let stamp = dest.join("Papirus").join(STAMP);
    let current = !force
        && version.is_some()
        && std::fs::read_to_string(&stamp).ok().as_deref() == version.as_deref()
        && THEMES.iter().all(|name| dest.join(name).join("index.theme").is_file());
    if current {
        ctx.info("icons are already up to date");
    } else {
        std::fs::create_dir_all(&dest)?;
        let staging = dest.join(".publicus-staging");
        util::remove(&staging)?;
        let copied = (|| -> Result<()> {
            for name in THEMES {
                util::copy_tree(&source.join(name), &staging.join(name))?;
            }
            let drawn = draw_publicus_folders(&staging.join("Papirus"))?;
            ctx.info(&format!("{drawn} folder icons in Publicus green"));
            std::fs::write(staging.join("Papirus").join(STAMP), version.as_deref().unwrap_or("unversioned"))?;
            util::promote(&staging, &dest)?;
            Ok(())
        })();
        util::remove(&staging)?;
        copied?;
    }

    // Nothing to do when the folders already have the colour and
    // papirus-folders has the active theme on record.
    let places = dest.join("Papirus/48x48/places");
    let coloured = std::fs::read_link(places.join("folder.svg"))
        .is_ok_and(|target| target.as_os_str() == format!("folder-{COLOR}.svg").as_str());
    let keep = ctx.config_dir().join("papirus-folders/keep");
    let recorded = std::fs::read_to_string(keep)
        .is_ok_and(|text| text.lines().any(|line| line == format!("theme={}", cfg.icon_theme())));
    if current && coloured && recorded {
        return Ok(());
    }
    // One run is enough: Papirus-Dark and Papirus-Light take their folder
    // icons from Papirus through symlinks. Naming the active theme records it
    // in papirus-folders' own config.
    util::run(
        Command::new("bash")
            .arg(&script)
            .arg("-C")
            .arg(COLOR)
            .arg("-t")
            .arg(dest.join(cfg.icon_theme()))
            .env("USER_HOME", &ctx.home),
    )?;
    Ok(())
}

fn remove_themes(ctx: &Ctx, dir: &Path, why: &str) -> Result<()> {
    ctx.step(why);
    if desktop_uses("Papirus") {
        ctx.info("kept them: this desktop still uses Papirus. Install with the desktop settings to move on.");
        return Ok(());
    }
    for name in THEMES {
        util::remove(&dir.join(name))?;
    }
    ctx.info(&format!("removed {} from {}", THEMES.join(", "), ctx.short(dir)));
    Ok(())
}

/// Remove the Papirus this program installed, now that the other set is chosen.
pub fn remove(ctx: &Ctx) -> Result<()> {
    let dest = ctx.icons_dest();
    if !dest.join("Papirus").join(STAMP).is_file() {
        return Ok(());
    }
    remove_themes(ctx, &dest, "Removing the Papirus icons, which are no longer chosen")
}

/// Earlier versions installed Papirus into `~/.icons`, with their stamp
/// beside it. Icons now go where `icons_dest` says.
pub fn remove_from_old_place(ctx: &Ctx) -> Result<()> {
    let old = ctx.home.join(".icons");
    let stamp = old.join(STAMP);
    let ours = std::fs::read_to_string(&stamp).is_ok_and(|text| text.contains("papirus-icon-theme"));
    if !ours || old == ctx.icons_dest() {
        return Ok(());
    }
    // A Papirus in the new place answers to the same name, so the old one
    // can go even while the desktop uses Papirus.
    if ctx.icons_dest().join("Papirus").join(STAMP).is_file() {
        ctx.step("Removing the Papirus icons an earlier version put in ~/.icons");
        for name in THEMES {
            util::remove(&old.join(name))?;
        }
        ctx.info(&format!("removed {} from ~/.icons", THEMES.join(", ")));
    } else {
        remove_themes(ctx, &old, "Removing the Papirus icons an earlier version put in ~/.icons")?;
        if desktop_uses("Papirus") {
            return Ok(());
        }
    }
    util::remove(&old.join(".publicus-staging"))?;
    util::remove(&stamp)
}

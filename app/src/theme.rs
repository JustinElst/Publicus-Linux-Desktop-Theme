//! Builds the GTK theme with the theme's own install script and links it
//! into the GTK config folders.

use crate::config::Config;
use crate::ctx::Ctx;
use crate::{follow, util};
use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Removes the scratch folder when the build ends, however it ends.
struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Build the light and dark theme into `dest` and return the folder names.
///
/// The sources are copied to a scratch folder first: `themes/build.sh`
/// writes temporary files next to them, and inside an AppImage they are
/// read-only. The result is built in a staging folder and only moved into
/// `dest` once the whole build has succeeded.
pub fn build(ctx: &Ctx, cfg: &Config, dest: &Path) -> Result<Vec<String>> {
    if !util::has("bash") {
        bail!("bash is needed to run the theme's build script");
    }
    let scratch = Scratch(ctx.cache_dir().join(format!("build-{}", std::process::id())));
    util::remove(&scratch.0)?;
    let themes = scratch.0.join("themes");
    util::copy_tree(&ctx.themes_src(), &themes)?;

    // The script calls `sassc`; give it the compiler built into this program.
    let bin = scratch.0.join("bin");
    std::fs::create_dir_all(&bin)?;
    let exe = std::env::current_exe().context("locating this program")?;
    std::os::unix::fs::symlink(&exe, bin.join("sassc"))?;
    let mut path = vec![bin];
    path.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()));

    std::fs::create_dir_all(dest).with_context(|| format!("creating {}", dest.display()))?;
    let staging = dest.join(".publicus-staging");
    util::remove(&staging)?;
    std::fs::create_dir_all(&staging)?;
    let built = util::run(
        Command::new("bash")
            .arg("build.sh")
            .arg("--dest")
            .arg(&staging)
            .arg("--name")
            .arg(&cfg.theme.name)
            .current_dir(&themes)
            .env("PATH", std::env::join_paths(path)?),
    )
    .and_then(|_| util::promote(&staging, dest));
    util::remove(&staging)?;
    let names = built?;
    for wanted in [cfg.theme_name("dark"), cfg.theme_name("light")] {
        if !names.contains(&wanted) {
            bail!("the build script did not produce {wanted} (got: {})", names.join(", "));
        }
    }
    Ok(names)
}

/// Build into `~/.themes` and point the GTK config folders at the result.
pub fn install(ctx: &Ctx, cfg: &Config) -> Result<()> {
    let dest = ctx.themes_dest();
    ctx.step(&format!("Building the theme into {}", ctx.short(&dest)));
    if ctx.dry_run {
        ctx.info(&format!("would build {} and {}", cfg.theme_name("dark"), cfg.theme_name("light")));
    } else {
        let names = build(ctx, cfg, &dest)?;
        ctx.info(&format!("built {}", names.join(", ")));
    }
    link_config(ctx, cfg)
}

/// libadwaita apps ignore the theme setting and only read
/// `~/.config/gtk-4.0/gtk.css`, so that file is linked to the built theme.
/// The same is done for GTK 3 when `link_gtk3` is on.
fn link_config(ctx: &Ctx, cfg: &Config) -> Result<()> {
    let theme_dir = ctx.themes_dest().join(cfg.active_theme());
    let mut versions = vec!["gtk-4.0"];
    if cfg.theme.link_gtk3 {
        versions.push("gtk-3.0");
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    for version in versions {
        let config = ctx.config_dir().join(version);
        ctx.step(&format!("Linking {} to {}", ctx.short(&config), cfg.active_theme()));
        for item in ["assets", "gtk.css", "gtk-dark.css"] {
            let target = theme_dir.join(version).join(item);
            let link = config.join(item);
            if ctx.dry_run {
                ctx.info(&format!("would link {} -> {}", ctx.short(&link), ctx.short(&target)));
                continue;
            }
            if !target.exists() {
                ctx.warn(&format!("{} is missing, not linked", ctx.short(&target)));
                continue;
            }
            std::fs::create_dir_all(&config)?;
            if let Ok(meta) = link.symlink_metadata() {
                if meta.file_type().is_symlink() || (meta.is_file() && follow::is_ours(&link)) {
                    // A link, or the stylesheet with both modes from last time.
                    std::fs::remove_file(&link)?;
                } else {
                    // A real file or folder: someone's own CSS or an old copy. Keep it.
                    let backup = ctx.state_dir().join(format!("backup-{stamp}")).join(version);
                    std::fs::create_dir_all(&backup)?;
                    std::fs::rename(&link, backup.join(item))
                        .with_context(|| format!("moving {} aside", link.display()))?;
                    ctx.info(&format!(
                        "moved your existing {} to {}",
                        ctx.short(&link),
                        ctx.short(&backup)
                    ));
                }
            }
            std::os::unix::fs::symlink(&target, &link)
                .with_context(|| format!("linking {}", link.display()))?;
        }
    }
    // Where GTK can read it, one stylesheet with both modes takes the place
    // of the link, so open apps follow the light/dark switch.
    follow::both_modes(ctx, cfg)?;
    Ok(())
}

/// Accent names the theme could be built with before it had one look.
const OLD_ACCENTS: [&str; 14] = [
    "Blue", "Flamingo", "Green", "Lavender", "Maroon", "Mauve", "Peach", "Pink", "Red",
    "Rosewater", "Sapphire", "Sky", "Teal", "Yellow",
];

/// Whether `folder` is a build an earlier version of this program made:
/// the theme name, then an accent, size or flavour that no longer exists.
fn is_superseded(name: &str, folder: &str) -> bool {
    let Some(rest) = folder.strip_prefix(name).and_then(|rest| rest.strip_prefix('-')) else {
        return false;
    };
    let mut parts: Vec<&str> = rest.split('-').collect();
    let accent = OLD_ACCENTS.contains(&parts[0]);
    if accent {
        parts.remove(0);
    }
    let Some((mode, extras)) = parts.split_first() else { return false };
    let known = |part: &&str| ["Compact", "hdpi", "xhdpi", "Frappe", "Macchiato"].contains(part);
    let old_extra = extras.iter().any(|part| ["Compact", "Frappe", "Macchiato"].contains(part));
    ["Dark", "Light"].contains(mode) && extras.iter().all(known) && (accent || old_extra)
}

/// Remove the builds earlier versions left in `~/.themes`, such as
/// `Publicus-Green-Dark`. A build the desktop still uses stays.
pub fn remove_superseded(ctx: &Ctx, cfg: &Config) -> Result<()> {
    let dest = ctx.themes_dest();
    let Ok(entries) = std::fs::read_dir(&dest) else { return Ok(()) };
    let mut old: Vec<String> = entries
        .flatten()
        // A build has an index.theme; its -hdpi and -xhdpi twins hold only xfwm4.
        .filter(|entry| entry.path().join("index.theme").is_file() || entry.path().join("xfwm4").is_dir())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|folder| is_superseded(&cfg.theme.name, folder))
        .collect();
    if old.is_empty() {
        return Ok(());
    }
    old.sort();

    // What still points at an old build: the desktop setting and the links
    // in the GTK config folders.
    let mut used: Vec<String> = Vec::new();
    used.extend(crate::desktop::get("org.gnome.desktop.interface", "gtk-theme"));
    for version in ["gtk-4.0", "gtk-3.0"] {
        if let Ok(target) = std::fs::read_link(ctx.config_dir().join(version).join("gtk.css")) {
            let mut parts = target.components().rev().skip(2);
            used.extend(parts.next().map(|part| part.as_os_str().to_string_lossy().into_owned()));
        }
    }
    let in_use = |folder: &str| {
        used.iter().any(|name| folder == name || folder.strip_prefix(name.as_str()).is_some_and(|rest| rest == "-hdpi" || rest == "-xhdpi"))
    };

    ctx.step("Removing builds from earlier versions");
    let (kept, gone): (Vec<String>, Vec<String>) = old.into_iter().partition(|folder| in_use(folder));
    for folder in &gone {
        util::remove(&dest.join(folder))?;
    }
    if !gone.is_empty() {
        ctx.info(&format!("removed {}", gone.join(", ")));
        ctx.info("Apps opened before this still ask for the old name and look plain until they are restarted.");
    }
    if !kept.is_empty() {
        ctx.info(&format!(
            "kept {}: this desktop still uses it. Install with the desktop settings to move on.",
            kept.join(", ")
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::is_superseded;

    #[test]
    fn finds_only_builds_from_earlier_versions() {
        for old in [
            "Publicus-Green-Dark",
            "Publicus-Green-Light-xhdpi",
            "Publicus-Mauve-Dark-Compact-Frappe",
            "Publicus-Dark-Compact",
            "Publicus-Light-hdpi-Macchiato",
        ] {
            assert!(is_superseded("Publicus", old), "{old}");
        }
        for current in [
            "Publicus-Dark",
            "Publicus-Light",
            "Publicus-Dark-hdpi",
            "Publicus-Light-xhdpi",
            "Publicus",
            "Publicus-Green",
            "Publicus-Green-Dark-mine",
            "Publicusx-Green-Dark",
            "Catppuccin-Green-Dark",
        ] {
            assert!(!is_superseded("Publicus", current), "{current}");
        }
    }
}

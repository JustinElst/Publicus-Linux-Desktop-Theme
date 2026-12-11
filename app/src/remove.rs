//! Takes the look off again: every setting goes back to what it was before
//! the first install, and what was installed is deleted.
//!
//! A setting is only touched while it still holds what the app put there.
//! Whatever was changed by hand since is left as it is.

use crate::config::Config;
use crate::ctx::Ctx;
use crate::{desktop, firefox, follow, font, icons, state, terminal, util, wallpaper};
use anyhow::Result;
use std::collections::BTreeMap;
use std::process::Command;

const BACKGROUND: &str = "org.gnome.desktop.background";

/// Put one setting back when `ours` says it still holds the app's value:
/// to the recorded value when `usable` accepts it (it is not the app's
/// own, and what it names still exists), otherwise to the desktop's
/// default.
fn put_back(
    ctx: &Ctx,
    before: &BTreeMap<String, String>,
    schema: &str,
    key: &str,
    ours: impl Fn(&str) -> bool,
    usable: impl Fn(&str) -> bool,
) -> Result<()> {
    let Some(now) = desktop::get(schema, key) else { return Ok(()) };
    if !ours(&now) {
        return Ok(());
    }
    let was = before.get(&desktop::record_key(schema, key));
    let plain = |raw: &str| raw.trim_matches('\'').to_string();
    let would = if ctx.dry_run { "would put " } else { "" };
    match was.filter(|raw| usable(&plain(raw))) {
        Some(raw) => {
            if !ctx.dry_run {
                util::run(Command::new("gsettings").args(["set", schema, key, raw]))?;
            }
            ctx.info(&format!("{would}{key} back to {}", plain(raw)));
        }
        None => {
            if !ctx.dry_run {
                util::run(Command::new("gsettings").args(["reset", schema, key]))?;
            }
            ctx.info(&format!("{would}{key} back to the desktop's default"));
        }
    }
    Ok(())
}

fn icon_theme_exists(ctx: &Ctx, name: &str) -> bool {
    [ctx.icons_dest(), ctx.home.join(".icons"), "/usr/share/icons".into()]
        .iter()
        .any(|dir| dir.join(name).join("index.theme").is_file())
}

fn settings(ctx: &Ctx, cfg: &Config, before: &BTreeMap<String, String>) -> Result<()> {
    if !util::has("gsettings") {
        return Ok(());
    }
    ctx.step("Putting the desktop settings back");
    let iface = desktop::INTERFACE;
    let prefix = format!("{}-", cfg.theme.name);
    let our_icons = |name: &str| {
        name == crate::config::ICON_THEME
            || (name.starts_with("Papirus") && ctx.icons_dest().join("Papirus").join(icons::STAMP).is_file())
    };

    put_back(
        ctx,
        before,
        iface,
        "gtk-theme",
        |v| v.starts_with(&prefix),
        |v| !v.starts_with(&prefix) && desktop::theme_exists(ctx, v),
    )?;
    put_back(ctx, before, iface, "icon-theme", our_icons, |v| !our_icons(v) && icon_theme_exists(ctx, v))?;
    // Only with a record: green may have been the choice before, too.
    if before.contains_key(&desktop::record_key(iface, "accent-color")) && desktop::has_key(iface, "accent-color") {
        put_back(ctx, before, iface, "accent-color", |v| v == "green", |_| true)?;
    }
    let our_font = font::dir(ctx).is_dir();
    for key in ["font-name", "document-font-name"] {
        if desktop::has_key(iface, key) {
            put_back(ctx, before, iface, key, |v| our_font && v.starts_with("Inter "), |v| !v.starts_with("Inter "))?;
        }
    }

    if desktop::has_key(BACKGROUND, "picture-uri-dark") {
        let ours = |v: &str| v.contains("/backgrounds/publicus-");
        let exists =
            |v: &str| !ours(v) && v.strip_prefix("file://").is_none_or(|path| std::path::Path::new(path).is_file());
        let was_ours = desktop::get(BACKGROUND, "picture-uri").is_some_and(|v| ours(&v));
        put_back(ctx, before, BACKGROUND, "picture-uri", ours, exists)?;
        put_back(ctx, before, BACKGROUND, "picture-uri-dark", ours, exists)?;
        if was_ours && before.contains_key(&desktop::record_key(BACKGROUND, "picture-options")) {
            put_back(ctx, before, BACKGROUND, "picture-options", |_| true, |_| true)?;
        }
    }

    let ptyxis = "org.gnome.Ptyxis";
    if let Some(uuid) = desktop::has_key(ptyxis, "default-profile-uuid")
        .then(|| desktop::get(ptyxis, "default-profile-uuid"))
        .flatten()
        .filter(|uuid| !uuid.is_empty())
    {
        let profile = format!("{ptyxis}.Profile:/org/gnome/Ptyxis/Profiles/{uuid}/");
        put_back(ctx, before, &profile, "palette", |v| v == "publicus", |v| v != "publicus")?;
    }

    if let (Some(schemadir), Some(now)) = (desktop::user_theme_schema(ctx), desktop::shell_theme(ctx)) {
        if now.starts_with(&prefix) {
            let was = before
                .get(desktop::SHELL_RECORD)
                .filter(|was| !was.starts_with(&prefix) && desktop::theme_exists(ctx, was))
                .cloned()
                .unwrap_or_default();
            desktop::set_shell_theme(ctx, schemadir.as_deref(), &was)?;
        }
    }
    Ok(())
}

/// The links and the stylesheet in the GTK config folders, and the files
/// of the user's own that an install moved aside.
fn gtk_config(ctx: &Ctx, cfg: &Config) -> Result<()> {
    let themes = ctx.themes_dest();
    let prefix = format!("{}-", cfg.theme.name);
    let into_theme = |target: &std::path::Path| {
        target
            .strip_prefix(&themes)
            .ok()
            .and_then(|rest| rest.components().next())
            .is_some_and(|first| first.as_os_str().to_string_lossy().starts_with(&prefix))
    };
    let mut backups: Vec<std::path::PathBuf> = std::fs::read_dir(ctx.state_dir())
        .map(|entries| entries.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    backups.retain(|path| {
        path.file_name().is_some_and(|name| name.to_string_lossy().starts_with("backup-")) && path.is_dir()
    });
    // The oldest holds what was there before the first install.
    backups.sort();

    for version in ["gtk-4.0", "gtk-3.0"] {
        let config = ctx.config_dir().join(version);
        for item in ["assets", "gtk.css", "gtk-dark.css"] {
            let path = config.join(item);
            let link_of_ours = std::fs::read_link(&path).is_ok_and(|target| into_theme(&target));
            let both_modes = path.symlink_metadata().is_ok_and(|meta| meta.is_file()) && follow::is_ours(&path);
            if !(link_of_ours || both_modes) {
                continue;
            }
            if ctx.dry_run {
                ctx.info(&format!("would remove {}", ctx.short(&path)));
                continue;
            }
            util::remove(&path)?;
            if let Some(kept) = backups.iter().map(|b| b.join(version).join(item)).find(|kept| kept.exists()) {
                std::fs::rename(&kept, &path)?;
                ctx.info(&format!("put your own {} back", ctx.short(&path)));
            }
        }
    }
    if !ctx.dry_run {
        for backup in backups {
            // Whatever was not put back stays where it is.
            let _ = std::fs::remove_dir(backup.join("gtk-4.0"));
            let _ = std::fs::remove_dir(backup.join("gtk-3.0"));
            let _ = std::fs::remove_dir(&backup);
        }
    }
    Ok(())
}

fn theme_folders(ctx: &Ctx, cfg: &Config) -> Result<()> {
    let dest = ctx.themes_dest();
    let mut gone = Vec::new();
    for mode in ["dark", "light"] {
        for size in ["", "-hdpi", "-xhdpi"] {
            let name = format!("{}{size}", cfg.theme_name(mode));
            let folder = dest.join(&name);
            if folder.is_dir() {
                if !ctx.dry_run {
                    util::remove(&folder)?;
                }
                gone.push(name);
            }
        }
    }
    if !gone.is_empty() {
        let did = if ctx.dry_run { "would remove" } else { "removed" };
        ctx.info(&format!("{did} {} from {}", gone.join(", "), ctx.short(&dest)));
    }
    Ok(())
}

pub fn run(ctx: &Ctx, cfg: &Config) -> Result<()> {
    let before = state::load(ctx);
    if ctx.dry_run {
        ctx.step("Removing the Publicus look (dry run: the settings and files are only named)");
    }
    if !ctx.dry_run {
        follow::remove(ctx)?;
    }
    settings(ctx, cfg, &before)?;

    ctx.step("Removing what was installed");
    if util::has("flatpak") && !ctx.dry_run {
        desktop::remove_flatpak(ctx, cfg, &before)?;
    }
    gtk_config(ctx, cfg)?;
    theme_folders(ctx, cfg)?;
    if !ctx.dry_run {
        icons::remove_all(ctx)?;
        font::remove(ctx)?;
        terminal::remove(ctx)?;
        firefox::remove(ctx)?;
        wallpaper::remove(ctx)?;
        state::forget(ctx)?;
        util::remove(&ctx.cache_dir())?;
        let _ = std::fs::remove_dir(ctx.state_dir());
    }
    ctx.step(if ctx.dry_run { "Dry run finished, nothing was changed" } else { "Removed" });
    if !ctx.dry_run {
        ctx.info("Apps that are open keep the look until they are restarted.");
        ctx.info(&format!("Your settings for this app stay in {}.", ctx.short(&ctx.user_config_file())));
    }
    Ok(())
}

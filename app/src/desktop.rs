//! Switches the desktop to the theme: GNOME settings and Flatpak overrides.

use crate::config::Config;
use crate::ctx::Ctx;
use crate::util;
use anyhow::Result;
use std::path::PathBuf;
use std::process::Command;

const INTERFACE: &str = "org.gnome.desktop.interface";
const USER_THEME: &str = "org.gnome.shell.extensions.user-theme";

pub fn get(schema: &str, key: &str) -> Option<String> {
    util::query("gsettings", &["get", schema, key]).map(|v| v.trim_matches('\'').to_string())
}

fn has_key(schema: &str, key: &str) -> bool {
    util::query("gsettings", &["list-keys", schema])
        .map(|keys| keys.lines().any(|k| k == key))
        .unwrap_or(false)
}

fn set(ctx: &Ctx, schema: &str, key: &str, value: &str) -> Result<()> {
    if ctx.dry_run {
        ctx.info(&format!("would set {key} to {value}"));
        return Ok(());
    }
    util::run(Command::new("gsettings").args(["set", schema, key, value]))?;
    ctx.info(&format!("{key} = {value}"));
    Ok(())
}

/// `rebuilt` says the theme files were just replaced, so running apps need a
/// nudge to load them again.
pub fn apply_settings(ctx: &Ctx, cfg: &Config, rebuilt: bool) -> Result<()> {
    ctx.step("Applying desktop settings");
    if !util::has("gsettings") || !has_key(INTERFACE, "gtk-theme") {
        ctx.warn("gsettings is not available here; select the theme in your desktop's settings");
        return Ok(());
    }
    let theme = cfg.active_theme();
    if rebuilt && !ctx.dry_run && get(INTERFACE, "gtk-theme").as_deref() == Some(theme.as_str()) {
        // GTK only reloads a theme when its name changes.
        util::run(Command::new("gsettings").args(["set", INTERFACE, "gtk-theme", "Adwaita"]))?;
    }
    set(ctx, INTERFACE, "gtk-theme", &theme)?;
    set(ctx, INTERFACE, "icon-theme", &cfg.icon_theme())?;
    if has_key(INTERFACE, "color-scheme") {
        let scheme = if cfg.theme.variant == "dark" { "prefer-dark" } else { "default" };
        set(ctx, INTERFACE, "color-scheme", scheme)?;
    }
    if has_key(INTERFACE, "accent-color") {
        // What the desktop uses where the theme does not reach.
        set(ctx, INTERFACE, "accent-color", "green")?;
    }
    match user_theme_schema(ctx) {
        Some(schemadir) => set_shell_theme(ctx, schemadir.as_deref(), &theme)?,
        None if util::has("gnome-shell") => {
            ctx.warn("GNOME Shell keeps its own style: install and switch on the User Themes extension, then install again")
        }
        None => {}
    }
    Ok(())
}

const USER_THEME_EXTENSION: &str = "user-theme@gnome-shell-extensions.gcampax.github.com";

/// Where the settings of the User Themes extension are described. The
/// outer `None`: the extension is not installed. The inner `None`: among
/// the system's schemas. Installed for one user (from
/// extensions.gnome.org), the extension brings its own schema folder,
/// which plain `gsettings` does not look in.
fn user_theme_schema(ctx: &Ctx) -> Option<Option<PathBuf>> {
    if has_key(USER_THEME, "name") {
        return Some(None);
    }
    let data = ctx.icons_dest();
    let user = data.parent().unwrap_or(&data).join("gnome-shell/extensions");
    [user, PathBuf::from("/usr/share/gnome-shell/extensions")]
        .into_iter()
        .map(|dir| dir.join(USER_THEME_EXTENSION).join("schemas"))
        .find(|dir| dir.join("gschemas.compiled").is_file())
        .map(Some)
}

/// The theme GNOME Shell is set to, when the User Themes extension is
/// installed.
pub fn shell_theme(ctx: &Ctx) -> Option<String> {
    let value = match user_theme_schema(ctx)? {
        None => util::query("gsettings", &["get", USER_THEME, "name"]),
        Some(dir) => util::query("gsettings", &["--schemadir", &dir.to_string_lossy(), "get", USER_THEME, "name"]),
    }?;
    Some(value.trim_matches('\'').to_string())
}

fn set_shell_theme(ctx: &Ctx, schemadir: Option<&std::path::Path>, theme: &str) -> Result<()> {
    if ctx.dry_run {
        ctx.info(&format!("would set the GNOME Shell theme to {theme}"));
        return Ok(());
    }
    let mut cmd = Command::new("gsettings");
    if let Some(dir) = schemadir {
        cmd.arg("--schemadir").arg(dir);
    }
    util::run(cmd.args(["set", USER_THEME, "name", theme]))?;
    ctx.info(&format!("GNOME Shell theme = {theme}"));
    Ok(())
}

/// Flatpak apps are sandboxed: they need to be allowed to read the theme
/// folder, and most only pick the theme up from the GTK_THEME variable.
pub fn apply_flatpak(ctx: &Ctx, cfg: &Config) -> Result<()> {
    ctx.step("Letting Flatpak apps use the theme");
    if !util::has("flatpak") {
        ctx.info("Flatpak is not installed, nothing to do");
        return Ok(());
    }
    let mut cmd = Command::new("flatpak");
    cmd.args(["override", "--user"]);
    for dir in &cfg.flatpak.filesystems {
        cmd.arg(format!("--filesystem={dir}"));
    }
    if cfg.flatpak.set_gtk_theme_env {
        cmd.arg(format!("--env=GTK_THEME={}", cfg.active_theme()));
    }
    if ctx.dry_run {
        ctx.info(&format!("would run {}", util::show(&cmd)));
    } else {
        util::run(&mut cmd)?;
        ctx.info(&format!("applied: {}", util::show(&cmd)));
    }
    if cfg.flatpak.set_gtk_theme_env {
        drop_stray_themes(ctx)?;
    }
    Ok(())
}

/// Where Flatpak keeps this user's overrides: `global` for every app and
/// one file per app, named by its id.
pub fn flatpak_overrides(ctx: &Ctx) -> PathBuf {
    let data = ctx.icons_dest();
    data.parent().unwrap_or(&data).join("flatpak/overrides")
}

/// The theme a Flatpak override file sets with GTK_THEME, without a
/// `:dark` or `:light` ending.
fn override_theme(text: &str) -> Option<&str> {
    let value = text.lines().find_map(|l| l.strip_prefix("GTK_THEME="))?;
    Some(value.split(':').next().unwrap_or(value).trim())
}

fn theme_exists(ctx: &Ctx, name: &str) -> bool {
    // Built into GTK, so there is no folder to find.
    if matches!(name, "Adwaita" | "Adwaita-dark" | "HighContrast" | "HighContrastInverse" | "Default") {
        return true;
    }
    let data = ctx.icons_dest();
    let user_data = data.parent().unwrap_or(&data).join("themes");
    [ctx.themes_dest(), user_data, PathBuf::from("/usr/share/themes")]
        .iter()
        .any(|dir| dir.join(name).is_dir())
}

/// Apps whose own override names a theme that is not on this computer.
/// An app's override wins over the one for all apps, so such an app
/// starts without any theme and looks plain. Returns (app id, theme).
pub fn stray_flatpak_themes(ctx: &Ctx) -> Vec<(String, String)> {
    let mut stray = Vec::new();
    let Ok(entries) = std::fs::read_dir(flatpak_overrides(ctx)) else {
        return stray;
    };
    for entry in entries.flatten() {
        let app = entry.file_name().to_string_lossy().to_string();
        if app == "global" {
            continue;
        }
        let text = std::fs::read_to_string(entry.path()).unwrap_or_default();
        if let Some(theme) = override_theme(&text) {
            if !theme_exists(ctx, theme) {
                stray.push((app, theme.to_string()));
            }
        }
    }
    stray.sort();
    stray
}

/// `text` without its GTK_THEME line, and without the [Environment]
/// heading when that line was all it held.
fn without_theme(text: &str) -> String {
    let lines: Vec<&str> = text.lines().filter(|l| !l.starts_with("GTK_THEME=")).collect();
    let mut kept: Vec<&str> = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let empty_group = line.trim() == "[Environment]"
            && lines[i + 1..]
                .iter()
                .find(|l| !l.trim().is_empty())
                .map_or(true, |l| l.starts_with('['));
        if !empty_group {
            kept.push(line);
        }
    }
    let mut out = kept.join("\n").trim().to_string();
    if !out.is_empty() {
        out.push('\n');
    }
    out
}

/// Take the GTK_THEME of a theme that no longer exists out of the apps'
/// own overrides, so those apps follow the theme set for all apps.
fn drop_stray_themes(ctx: &Ctx) -> Result<()> {
    for (app, theme) in stray_flatpak_themes(ctx) {
        let file = flatpak_overrides(ctx).join(&app);
        if ctx.dry_run {
            ctx.info(&format!("would remove GTK_THEME={theme} from the override of {app} (that theme is not installed)"));
            continue;
        }
        let text = std::fs::read_to_string(&file)?;
        let rest = without_theme(&text);
        if rest.is_empty() {
            std::fs::remove_file(&file)?;
        } else {
            std::fs::write(&file, rest)?;
        }
        ctx.info(&format!("{app} asked for {theme}, which is not installed: it now follows the theme too"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_theme_of_an_override() {
        assert_eq!(override_theme("[Environment]\nGTK_THEME=Mocha-Flamingo-Dark\n"), Some("Mocha-Flamingo-Dark"));
        assert_eq!(override_theme("[Environment]\nGTK_THEME=Adwaita:dark\n"), Some("Adwaita"));
        assert_eq!(override_theme("[Context]\nfilesystems=~/.themes;\n"), None);
    }

    #[test]
    fn removes_only_the_theme_from_an_override() {
        let both = "[Context]\nfilesystems=~/.themes;\n\n[Environment]\nGTK_THEME=Old\n";
        assert_eq!(without_theme(both), "[Context]\nfilesystems=~/.themes;\n");
        let more = "[Environment]\nGTK_THEME=Old\nFOO=bar\n";
        assert_eq!(without_theme(more), "[Environment]\nFOO=bar\n");
        assert_eq!(without_theme("[Environment]\nGTK_THEME=Old\n"), "");
    }
}

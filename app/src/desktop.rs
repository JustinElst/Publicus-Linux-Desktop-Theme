//! Switches the desktop to the theme: GNOME settings and Flatpak overrides.

use crate::config::Config;
use crate::ctx::Ctx;
use crate::{firefox, follow, font, state, terminal, util};
use anyhow::{Context, Result};
use std::path::PathBuf;
use std::process::Command;

pub const INTERFACE: &str = "org.gnome.desktop.interface";
const USER_THEME: &str = "org.gnome.shell.extensions.user-theme";

pub fn get(schema: &str, key: &str) -> Option<String> {
    util::query("gsettings", &["get", schema, key]).map(|v| v.trim_matches('\'').to_string())
}

pub fn has_key(schema: &str, key: &str) -> bool {
    util::query("gsettings", &["list-keys", schema])
        .map(|keys| keys.lines().any(|k| k == key))
        .unwrap_or(false)
}

/// The name a setting goes by in the record of what was set before.
pub fn record_key(schema: &str, key: &str) -> String {
    format!("gsettings {schema} {key}")
}

/// Change a setting, after noting what it was so `remove` can put it back.
/// `schema` may carry a path (`schema:/path/`).
pub fn set(ctx: &Ctx, schema: &str, key: &str, value: &str) -> Result<()> {
    if ctx.dry_run {
        ctx.info(&format!("would set {key} to {value}"));
        return Ok(());
    }
    if let Some(was) = util::query("gsettings", &["get", schema, key]) {
        state::remember(ctx, &record_key(schema, key), &was)?;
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
    font::install(ctx)?;
    terminal::install(ctx)?;
    firefox::install(ctx)?;
    follow::install(ctx, cfg)?;
    Ok(())
}

/// The mode the desktop is in right now: `dark` or `light`.
pub fn current_variant() -> Option<&'static str> {
    let scheme = get(INTERFACE, "color-scheme")?;
    Some(if scheme == "prefer-dark" { "dark" } else { "light" })
}

/// Once the theme follows the desktop's switch, the desktop says which
/// mode it is, not the settings file.
pub fn adopt_mode(ctx: &Ctx, cfg: &mut Config) {
    if follow::installed(ctx) {
        if let Some(variant) = current_variant() {
            cfg.theme.variant = variant.to_string();
        }
    }
}

const USER_THEME_EXTENSION: &str = "user-theme@gnome-shell-extensions.gcampax.github.com";

/// Where the settings of the User Themes extension are described. The
/// outer `None`: the extension is not installed. The inner `None`: among
/// the system's schemas. Installed for one user (from
/// extensions.gnome.org), the extension brings its own schema folder,
/// which plain `gsettings` does not look in.
pub fn user_theme_schema(ctx: &Ctx) -> Option<Option<PathBuf>> {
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

pub const SHELL_RECORD: &str = "shell-theme";

pub fn set_shell_theme(ctx: &Ctx, schemadir: Option<&std::path::Path>, theme: &str) -> Result<()> {
    // No name is the Shell's own style.
    let named = if theme.is_empty() { "its own style" } else { theme };
    if ctx.dry_run {
        ctx.info(&format!("would set the GNOME Shell theme to {named}"));
        return Ok(());
    }
    if let Some(was) = shell_theme(ctx) {
        state::remember(ctx, SHELL_RECORD, &was)?;
    }
    let mut cmd = Command::new("gsettings");
    if let Some(dir) = schemadir {
        cmd.arg("--schemadir").arg(dir);
    }
    util::run(cmd.args(["set", USER_THEME, "name", theme]))?;
    ctx.info(&format!("GNOME Shell theme = {named}"));
    Ok(())
}

/// The GTK settings folders in ~/.config, as a Flatpak override names
/// them. The stylesheet libadwaita apps read is in the first.
const FLATPAK_CONFIG: [&str; 2] = ["xdg-config/gtk-4.0:ro", "xdg-config/gtk-3.0:ro"];

fn listed(global: &str, dirs: &[impl AsRef<str>]) -> bool {
    let list = global.lines().find_map(|line| line.strip_prefix("filesystems=")).unwrap_or("");
    dirs.iter().all(|dir| list.split(';').any(|entry| entry == dir.as_ref()))
}

/// Flatpak apps are sandboxed. To look like the rest of the desktop they
/// have to be allowed to read the theme folder, where GTK 3 apps load the
/// theme from by its name, and the GTK settings folders in ~/.config, where
/// the stylesheet for libadwaita apps is.
///
/// They are not given GTK_THEME. With that variable libadwaita leaves its
/// own stylesheet out, so everything the theme has no rule for comes out
/// bare (dialogs have no surface), and the app is held to one mode. A
/// GTK_THEME for all apps is taken out, whoever set it; Remove puts back
/// one that was not this app's.
pub fn apply_flatpak(ctx: &Ctx, cfg: &Config) -> Result<()> {
    ctx.step("Letting Flatpak apps use the theme");
    if !util::has("flatpak") {
        ctx.info("Flatpak is not installed, nothing to do");
        return Ok(());
    }
    let mut cmd = Command::new("flatpak");
    cmd.args(["override", "--user"]);
    for dir in cfg.flatpak.filesystems.iter().map(String::as_str).chain(FLATPAK_CONFIG) {
        cmd.arg(format!("--filesystem={dir}"));
    }
    if ctx.dry_run {
        ctx.info(&format!("would run {}", util::show(&cmd)));
    } else {
        let file = flatpak_overrides(ctx).join("global");
        let global = std::fs::read_to_string(&file).unwrap_or_default();
        state::remember(ctx, FLATPAK_THEME_RECORD, override_theme(&global).unwrap_or(""))?;
        let yes_no = |reads: bool| if reads { "yes" } else { "no" };
        state::remember(ctx, FLATPAK_ACCESS_RECORD, yes_no(listed(&global, &cfg.flatpak.filesystems)))?;
        state::remember(ctx, FLATPAK_CONFIG_RECORD, yes_no(listed(&global, &FLATPAK_CONFIG)))?;
        util::run(&mut cmd)?;
        ctx.info(&format!("applied: {}", util::show(&cmd)));
        let global = std::fs::read_to_string(&file).unwrap_or_default();
        if let Some(theme) = override_theme(&global) {
            let theme = theme.to_string();
            std::fs::write(&file, without_theme(&global)).with_context(|| format!("writing {}", file.display()))?;
            ctx.info(&format!("took GTK_THEME={theme} out of the override: apps get the theme without it"));
        }
    }
    drop_stray_themes(ctx)?;
    Ok(())
}

/// Whether every Flatpak app may read what it needs, and the theme a
/// GTK_THEME for all apps holds them to, if there is one.
pub fn flatpak_state(ctx: &Ctx, cfg: &Config) -> (bool, Option<String>) {
    let global = std::fs::read_to_string(flatpak_overrides(ctx).join("global")).unwrap_or_default();
    let reads = listed(&global, &cfg.flatpak.filesystems) && listed(&global, &FLATPAK_CONFIG);
    (reads, override_theme(&global).map(str::to_string))
}

pub const FLATPAK_THEME_RECORD: &str = "flatpak GTK_THEME";
pub const FLATPAK_ACCESS_RECORD: &str = "flatpak reads the themes";
pub const FLATPAK_CONFIG_RECORD: &str = "flatpak reads the GTK settings";

/// `text` with GTK_THEME set to `theme` under [Environment].
fn with_theme(text: &str, theme: &str) -> String {
    let rest = without_theme(text);
    let line = format!("GTK_THEME={theme}");
    let mut lines: Vec<&str> = rest.lines().collect();
    match lines.iter().position(|l| l.trim() == "[Environment]") {
        Some(heading) => lines.insert(heading + 1, &line),
        None => {
            if !lines.is_empty() {
                lines.push("");
            }
            lines.extend(["[Environment]", &line]);
        }
    }
    lines.join("\n") + "\n"
}

/// Take the app's part out of the override for all Flatpak apps: the
/// access to the theme folder and to the GTK settings folders goes when the
/// app was the one to give it, and a GTK_THEME that was there before the
/// app (and is not its own, from an earlier version) comes back.
pub fn remove_flatpak(ctx: &Ctx, cfg: &Config, before: &std::collections::BTreeMap<String, String>) -> Result<()> {
    let file = flatpak_overrides(ctx).join("global");
    let Ok(text) = std::fs::read_to_string(&file) else { return Ok(()) };
    let ours = |theme: &str| theme.starts_with(&format!("{}-", cfg.theme.name));
    let mut rest = text.clone();
    if override_theme(&text).is_none_or(ours) {
        rest = match before.get(FLATPAK_THEME_RECORD).filter(|was| !was.is_empty() && !ours(was) && theme_exists(ctx, was)) {
            Some(was) => with_theme(&text, was),
            None => without_theme(&text),
        };
    }
    if before.get(FLATPAK_ACCESS_RECORD).map(String::as_str) == Some("no") {
        rest = without_access(&rest, &cfg.flatpak.filesystems);
    }
    if before.get(FLATPAK_CONFIG_RECORD).map(String::as_str) == Some("no") {
        rest = without_access(&rest, &FLATPAK_CONFIG.map(String::from));
    }
    if rest == text {
        return Ok(());
    }
    if rest.trim().is_empty() {
        std::fs::remove_file(&file)?;
    } else {
        std::fs::write(&file, rest)?;
    }
    ctx.info("Flatpak apps no longer get the theme");
    Ok(())
}

/// `text` without the folders in `dirs` on its `filesystems=` line, and
/// without that line (and an emptied [Context]) when nothing is left.
fn without_access(text: &str, dirs: &[String]) -> String {
    let mut lines: Vec<String> = Vec::new();
    for line in text.lines() {
        match line.strip_prefix("filesystems=") {
            Some(list) => {
                let kept: Vec<&str> =
                    list.split(';').filter(|dir| !dir.is_empty() && !dirs.iter().any(|d| d == dir)).collect();
                if !kept.is_empty() {
                    lines.push(format!("filesystems={};", kept.join(";")));
                }
            }
            None => lines.push(line.to_string()),
        }
    }
    let mut kept: Vec<&str> = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let empty_group = line.trim() == "[Context]"
            && lines[i + 1..].iter().find(|l| !l.trim().is_empty()).map_or(true, |l| l.starts_with('['));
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

pub fn theme_exists(ctx: &Ctx, name: &str) -> bool {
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
        let access = "[Context]\nfilesystems=~/.themes;/tmp;\n\n[Environment]\nFOO=bar\n";
        assert_eq!(
            without_access(access, &["~/.themes".to_string()]),
            "[Context]\nfilesystems=/tmp;\n\n[Environment]\nFOO=bar\n"
        );
        let only = "[Context]\nfilesystems=~/.themes;\n\n[Environment]\nFOO=bar\n";
        assert_eq!(without_access(only, &["~/.themes".to_string()]), "[Environment]\nFOO=bar\n");
        let config = "[Context]\nfilesystems=~/.themes;xdg-config/gtk-4.0:ro;xdg-config/gtk-3.0:ro;/tmp;\n";
        assert!(listed(config, &FLATPAK_CONFIG) && listed(config, &["~/.themes"]) && !listed(config, &["~/.icons"]));
        assert_eq!(without_access(config, &FLATPAK_CONFIG.map(String::from)), "[Context]\nfilesystems=~/.themes;/tmp;\n");
        assert_eq!(with_theme("[Context]\nfilesystems=/tmp;\n", "Mine"), "[Context]\nfilesystems=/tmp;\n\n[Environment]\nGTK_THEME=Mine\n");
        assert_eq!(with_theme("[Environment]\nGTK_THEME=Old\nFOO=bar\n", "Mine"), "[Environment]\nGTK_THEME=Mine\nFOO=bar\n");
        assert_eq!(with_theme("", "Mine"), "[Environment]\nGTK_THEME=Mine\n");
        let more = "[Environment]\nGTK_THEME=Old\nFOO=bar\n";
        assert_eq!(without_theme(more), "[Environment]\nFOO=bar\n");
        assert_eq!(without_theme("[Environment]\nGTK_THEME=Old\n"), "");
    }
}

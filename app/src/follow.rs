//! Keeps the theme in step with the desktop's light/dark switch.
//!
//! Two things do that:
//!
//! - For libadwaita and GTK 4 apps, `~/.config/gtk-4.0/gtk.css` holds both
//!   modes, each under `@media (prefers-color-scheme: ...)`. An open app
//!   changes with the switch, without a restart. GTK reads media queries
//!   from 4.20; on an older GTK the file stays a link to one mode.
//! - Everything named by a theme name (GTK 3 apps, GNOME Shell, the
//!   Papirus icons, the GTK_THEME of Flatpak apps) is moved by a small
//!   script that a user service keeps running. It waits for the switch and
//!   selects the other build. It is plain `sh`, so it keeps working when
//!   this program is gone from where it was started.

use crate::config::Config;
use crate::ctx::Ctx;
use crate::{desktop, util};
use anyhow::{Context, Result};
use std::path::PathBuf;
use std::process::Command;

/// First line of the stylesheet with both modes; how it is told from a
/// stylesheet of the user's own.
pub const MARK: &str = "/* Publicus: both modes of the theme. Written by the Publicus Theme app; */";
const UNIT: &str = "publicus-follow-mode.service";

/// GTK 4's minor version here, read from the name of its library
/// (`libgtk-4.so.1.2400.2` is 4.24). PUBLICUS_GTK4_MINOR overrides it.
pub fn gtk4_minor() -> Option<u32> {
    if let Ok(forced) = std::env::var("PUBLICUS_GTK4_MINOR") {
        return forced.parse().ok();
    }
    let dirs = [
        "/usr/lib64",
        "/usr/lib",
        "/usr/lib/x86_64-linux-gnu",
        "/usr/lib/aarch64-linux-gnu",
        "/usr/local/lib64",
        "/usr/local/lib",
    ];
    dirs.iter()
        .filter_map(|dir| std::fs::read_dir(dir).ok())
        .flat_map(|entries| entries.flatten())
        .filter_map(|entry| minor_from(&entry.file_name().to_string_lossy()))
        .max()
}

fn minor_from(file_name: &str) -> Option<u32> {
    let version = file_name.strip_prefix("libgtk-4.so.1.")?;
    let number: u32 = version.split('.').next()?.parse().ok()?;
    Some(number / 100)
}

/// One mode's stylesheet, ready to sit inside a media query in another
/// folder: its pictures are addressed in full.
fn block(theme_dir: &std::path::Path, mode: &str) -> Result<String> {
    let gtk = theme_dir.join("gtk-4.0");
    let file = gtk.join("gtk.css");
    let css = std::fs::read_to_string(&file).with_context(|| format!("reading {}", file.display()))?;
    let assets = gtk.join("assets").display().to_string().replace('\\', "\\\\").replace('"', "\\\"");
    let css: String = css
        .lines()
        .filter(|line| !line.starts_with("@charset"))
        .map(|line| line.replace("url(\"assets/", &format!("url(\"{assets}/")))
        .collect::<Vec<_>>()
        .join("\n");
    Ok(format!("@media (prefers-color-scheme: {mode}) {{\n{css}\n}}\n"))
}

/// Write the stylesheet with both modes into `~/.config/gtk-4.0`, in place
/// of the link to one mode. Returns false, and changes nothing, where GTK
/// is too old to read it.
pub fn both_modes(ctx: &Ctx, cfg: &Config) -> Result<bool> {
    if gtk4_minor().is_none_or(|minor| minor < 20) {
        return Ok(false);
    }
    let file = ctx.config_dir().join("gtk-4.0/gtk.css");
    if ctx.dry_run {
        ctx.info(&format!("would write both modes into {}", ctx.short(&file)));
        return Ok(true);
    }
    let themes = ctx.themes_dest();
    let text = format!(
        "{MARK}\n/* it is made again at every install, so changes here are lost. */\n\n{}\n{}",
        block(&themes.join(cfg.theme_name("dark")), "dark")?,
        block(&themes.join(cfg.theme_name("light")), "light")?,
    );
    util::remove(&file)?;
    std::fs::write(&file, text).with_context(|| format!("writing {}", file.display()))?;
    ctx.info("open libadwaita apps now change with the desktop's light/dark switch");
    Ok(true)
}

/// Whether `~/.config/gtk-4.0/gtk.css` is the stylesheet with both modes.
pub fn has_both_modes(ctx: &Ctx) -> bool {
    let file = ctx.config_dir().join("gtk-4.0/gtk.css");
    let is_file = file.symlink_metadata().map(|meta| meta.is_file()).unwrap_or(false);
    is_file && is_ours(&file)
}

pub fn is_ours(file: &std::path::Path) -> bool {
    use std::io::Read;
    let mut start = vec![0u8; MARK.len()];
    std::fs::File::open(file)
        .and_then(|mut f| f.read_exact(&mut start))
        .map(|_| start == MARK.as_bytes())
        .unwrap_or(false)
}

fn data(ctx: &Ctx) -> PathBuf {
    let icons = ctx.icons_dest();
    icons.parent().unwrap_or(&icons).join("publicus")
}

pub fn script_path(ctx: &Ctx) -> PathBuf {
    data(ctx).join("follow-mode")
}

fn unit_path(ctx: &Ctx) -> PathBuf {
    ctx.config_dir().join("systemd/user").join(UNIT)
}

pub fn installed(ctx: &Ctx) -> bool {
    unit_path(ctx).is_file()
}

/// A value inside single quotes for `sh`.
fn quoted(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

/// The script. Everything it needs to know is written into it.
pub fn script(ctx: &Ctx, cfg: &Config) -> String {
    let schemadir = desktop::user_theme_schema(ctx);
    let shell = match &schemadir {
        None => "none".to_string(),
        Some(None) => "system".to_string(),
        Some(Some(dir)) => dir.display().to_string(),
    };
    format!(
        r#"#!/bin/sh
# Publicus: keeps the theme in step with the desktop's light/dark switch.
# Written by the Publicus Theme app at every install; "Remove" in the app
# (or `publicus remove`) takes it away again.

name={name}
themes={themes}
config={config}
icons={icons}
# Where the User Themes extension describes its settings: "system", a
# folder, or "none" when the extension is not installed.
shell={shell}
flatpak={flatpak}
iface=org.gnome.desktop.interface
last=

apply() {{
	case "$(gsettings get "$iface" color-scheme)" in
	*prefer-dark*) mode=Dark ;;
	*) mode=Light ;;
	esac
	theme="$name-$mode"
	[ "$theme" = "$last" ] && return 0
	[ -d "$themes/$theme" ] || return 0
	last="$theme"

	# Links into the theme are moved to the other build. A real file is
	# left alone: the stylesheet with both modes, or one of your own.
	for gtk in gtk-3.0 gtk-4.0; do
		for item in assets gtk.css gtk-dark.css; do
			link="$config/$gtk/$item"
			case "$(readlink "$link" 2>/dev/null)" in
			"$themes/$name-"*) ln -sfn "$themes/$theme/$gtk/$item" "$link" ;;
			esac
		done
	done

	gsettings set "$iface" gtk-theme "$theme"
	if [ "$icons" = papirus ]; then
		gsettings set "$iface" icon-theme "Papirus-$mode"
	fi
	case "$shell" in
	none) ;;
	system) gsettings set org.gnome.shell.extensions.user-theme name "$theme" ;;
	*) gsettings --schemadir "$shell" set org.gnome.shell.extensions.user-theme name "$theme" ;;
	esac
	if [ "$flatpak" = yes ] && command -v flatpak >/dev/null 2>&1; then
		flatpak override --user --env=GTK_THEME="$theme"
	fi
}}

apply
gsettings monitor "$iface" color-scheme | while read -r _; do
	apply
done
# Only reached when the watch ended; the service starts it again.
exit 1
"#,
        name = quoted(&cfg.theme.name),
        themes = quoted(&ctx.themes_dest().display().to_string()),
        config = quoted(&ctx.config_dir().display().to_string()),
        icons = quoted(&cfg.icons.set),
        shell = quoted(&shell),
        flatpak = if cfg.flatpak.set_gtk_theme_env { "yes" } else { "no" },
    )
}

fn unit(ctx: &Ctx) -> String {
    format!(
        "[Unit]\n\
         Description=Publicus theme follows the light/dark switch\n\
         PartOf=graphical-session.target\n\
         After=graphical-session.target\n\
         \n\
         [Service]\n\
         ExecStart=/bin/sh \"{}\"\n\
         Restart=on-failure\n\
         RestartSec=5\n\
         \n\
         [Install]\n\
         WantedBy=graphical-session.target\n",
        script_path(ctx).display()
    )
}

/// The developer hook PUBLICUS_NO_SYSTEMD leaves the user's service
/// manager alone, for trying the app in a throwaway home.
fn systemctl(args: &[&str]) -> Result<()> {
    if std::env::var_os("PUBLICUS_NO_SYSTEMD").is_some() {
        return Ok(());
    }
    util::run(Command::new("systemctl").arg("--user").args(args)).map(|_| ())
}

pub fn install(ctx: &Ctx, cfg: &Config) -> Result<()> {
    if !util::has("systemctl") {
        ctx.info("no systemd here: after the light/dark switch, install again to follow it");
        return Ok(());
    }
    let (script_file, unit_file) = (script_path(ctx), unit_path(ctx));
    if ctx.dry_run {
        ctx.info(&format!("would start a service that follows the light/dark switch ({})", ctx.short(&unit_file)));
        return Ok(());
    }
    for (path, text) in [(&script_file, script(ctx, cfg)), (&unit_file, unit(ctx))] {
        let dir = path.parent().unwrap();
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        std::fs::write(path, text).with_context(|| format!("writing {}", path.display()))?;
    }
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&script_file, std::fs::Permissions::from_mode(0o755))?;
    let started = systemctl(&["daemon-reload"])
        .and_then(|_| systemctl(&["enable", UNIT]))
        .and_then(|_| systemctl(&["restart", UNIT]));
    match started {
        Ok(()) => ctx.info("the theme now follows the desktop's light/dark switch"),
        Err(err) => ctx.warn(&format!("could not start the service that follows the light/dark switch: {err:#}")),
    }
    Ok(())
}

pub fn remove(ctx: &Ctx) -> Result<()> {
    let (script_file, unit_file) = (script_path(ctx), unit_path(ctx));
    if unit_file.is_file() {
        if util::has("systemctl") {
            let _ = systemctl(&["disable", "--now", UNIT]);
        }
        util::remove(&unit_file)?;
        if util::has("systemctl") {
            let _ = systemctl(&["daemon-reload"]);
        }
        ctx.info("stopped following the light/dark switch");
    }
    util::remove(&script_file)?;
    if let Some(dir) = script_file.parent() {
        // Only goes when it is empty.
        let _ = std::fs::remove_dir(dir);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_gtk_version_from_the_library_name() {
        assert_eq!(minor_from("libgtk-4.so.1.2400.2"), Some(24));
        assert_eq!(minor_from("libgtk-4.so.1.1800.6"), Some(18));
        assert_eq!(minor_from("libgtk-4.so.1"), None);
        assert_eq!(minor_from("libgtk-3.so.0.2418.32"), None);
    }

    #[test]
    fn quotes_for_the_shell() {
        assert_eq!(quoted("Publicus"), "'Publicus'");
        assert_eq!(quoted("it's"), "'it'\\''s'");
    }
}

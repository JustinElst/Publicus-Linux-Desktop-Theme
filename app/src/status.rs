//! A summary of what is configured and what is actually in place.

use crate::config::Config;
use crate::ctx::Ctx;
use crate::{desktop, firefox, follow, icons, util, wallpaper};

pub struct Line {
    pub label: &'static str,
    pub value: String,
    /// Some(false) marks something that does not match the settings.
    pub ok: Option<bool>,
    /// The value is a name or a path as the machine has it, not a sentence.
    pub machine: bool,
}

pub fn collect(ctx: &Ctx, cfg: &Config, config_path: &std::path::Path) -> Vec<Line> {
    let mut lines = Vec::new();
    let mut add = |label, value: String, ok| {
        // Sentences have spaces; names and paths do not.
        let machine = !value.contains(' ');
        lines.push(Line { label, value, ok, machine })
    };

    let theme = cfg.active_theme();
    let theme_dir = ctx.themes_dest().join(&theme);
    let settings = if config_path == ctx.defaults_file() && !ctx.is_checkout() {
        "the app's defaults".to_string()
    } else {
        ctx.short(config_path)
    };
    add("Settings file", settings, None);
    add("Theme", theme.clone(), None);
    let built = theme_dir.join("gtk-4.0/gtk.css").is_file();
    add(
        "Installed",
        if built { ctx.short(&theme_dir) } else { "not installed yet".into() },
        Some(built),
    );

    let css = ctx.config_dir().join("gtk-4.0/gtk.css");
    let linked = std::fs::read_link(&css).map(|t| t.starts_with(&theme_dir)).unwrap_or(false);
    let both = follow::has_both_modes(ctx);
    add(
        "libadwaita apps",
        if both {
            "~/.config/gtk-4.0 holds both modes of the theme"
        } else if linked {
            "~/.config/gtk-4.0 links to the theme"
        } else {
            "~/.config/gtk-4.0 is not linked to the theme"
        }
        .into(),
        Some(linked || both),
    );
    if built {
        let follows = follow::installed(ctx);
        add(
            "Mode switch",
            if follows { "the theme follows light and dark" } else { "not followed yet" }.into(),
            Some(follows),
        );
    }
    if let Some((scene, height)) = wallpaper::showing(ctx) {
        let chosen = scene.key == cfg.wallpaper.scene;
        add("Wallpaper", format!("{}, {}", scene.caption(), wallpaper::size_label(height)), Some(chosen));
    }
    let (profiles, themed) = firefox::state(ctx);
    if profiles > 0 {
        add(
            "Firefox",
            if themed == profiles { "has the Publicus colours" } else { "keeps its own colours" }.into(),
            Some(themed == profiles),
        );
    }

    if util::has("gsettings") {
        let iface = "org.gnome.desktop.interface";
        for (label, key, want) in [
            ("Desktop theme", "gtk-theme", theme.clone()),
            ("Desktop icons", "icon-theme", cfg.icon_theme()),
        ] {
            let value = desktop::get(iface, key).unwrap_or_else(|| "unknown".into());
            let ok = value == want;
            add(label, value, Some(ok));
        }
        if let Some(value) = desktop::shell_theme(ctx) {
            let ok = value == theme;
            add("GNOME Shell", if value.is_empty() { "its own style".into() } else { value }, Some(ok));
        } else if util::has("gnome-shell") {
            add("GNOME Shell", "its own style: the User Themes extension is missing".into(), Some(false));
        }
    }

    let icons_dir = ctx.icons_dest().join(cfg.icon_theme());
    let have_icons = icons_dir.join("index.theme").is_file();
    add(
        "Icons installed",
        if have_icons { ctx.short(&icons_dir) } else { "not installed yet".into() },
        Some(have_icons),
    );

    if util::has("flatpak") {
        let global = desktop::flatpak_overrides(ctx).join("global");
        let text = std::fs::read_to_string(global).unwrap_or_default();
        let value = text
            .lines()
            .find_map(|l| l.strip_prefix("GTK_THEME="))
            .unwrap_or("no GTK_THEME override")
            .to_string();
        let ok = !cfg.flatpak.set_gtk_theme_env || value == theme;
        add("Flatpak apps", value, Some(ok));
        // An app with its own override for a theme that is gone starts
        // without any theme.
        for (app, stray) in desktop::stray_flatpak_themes(ctx) {
            let name = app.rsplit('.').next().unwrap_or(&app).to_string();
            add("", format!("{name} asks for {stray}, which is not installed"), Some(false));
        }
    }

    add(
        "Sources",
        if ctx.is_checkout() {
            format!("git checkout at {}", ctx.short(&ctx.data))
        } else {
            "bundled with the app".to_string()
        },
        None,
    );
    if let Some(version) = icons::sources_version(ctx) {
        for line in version.lines() {
            let mut parts = line.split_whitespace();
            if let (Some(name), Some(rev)) = (parts.next(), parts.next()) {
                lines.push(Line {
                    label: "",
                    value: format!("{name} @ {}", &rev[..rev.len().min(8)]),
                    ok: None,
                    machine: true,
                });
            }
        }
    }
    lines
}

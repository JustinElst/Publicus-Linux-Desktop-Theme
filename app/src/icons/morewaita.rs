//! The MoreWaita set: GNOME's own Adwaita icons, MoreWaita's extra app icons
//! in the same style, and every folder in Publicus green.
//!
//! The theme is one folder, `Publicus`: a copy of MoreWaita with its folder
//! icons repainted, plus repainted copies of the folder icons of the Adwaita
//! theme on this computer, plus the Publicus symbolic icons: the small
//! one-colour icons in buttons, menus and sidebars, drawn from Publicus icon
//! set P (`icons/` in the repository). Everything else comes from Adwaita by
//! inheritance.

use super::{desktop_uses, ensure_sources, sources_version, STAMP};
use crate::config::ICON_THEME;
use crate::ctx::Ctx;
use crate::util;
use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Bump when the way the theme is put together changes, so installed icons
/// are made again.
const RECIPE: &str = "publicus-icons 2";

/// Adwaita's six folder blues, and the Publicus greens that replace them:
/// the two greens of the mark, with a step between for the shaded parts.
/// (Adwaita Colors recolours the same six for GNOME's accent colours.)
const FOLDER_PAINT: [(&str, &str); 6] = [
    ("#3f8ae5", "#0e7a3e"), // tab and back: green 700
    ("#438de6", "#0e7a3e"),
    ("#62a0ea", "#1f9451"), // green 600
    ("#a4caee", "#3dcb7a"), // front: green 400
    ("#afd4ff", "#74d697"), // its top edge: green 300
    ("#c0d5ea", "#3dcb7a"),
];

/// Adwaita places that are blue for another reason than being a folder.
const NOT_FOLDERS: [&str; 3] = ["network-workgroup.svg", "network-server.svg", "user-trash.svg"];

/// Folder icons Adwaita keeps outside `places`.
const ADWAITA_EXTRA: [(&str, &str); 3] = [
    ("status", "folder-open.svg"),
    ("status", "folder-drag-accept.svg"),
    ("mimetypes", "inode-directory.svg"),
];

/// The folders of the Publicus symbolic icons that MoreWaita's index does
/// not have yet, with the context each is for.
const SYMBOLIC_DIRS: [(&str, &str); 5] = [
    ("symbolic/actions", "Actions"),
    ("symbolic/categories", "Categories"),
    ("symbolic/devices", "Devices"),
    ("symbolic/mimetypes", "MimeTypes"),
    ("symbolic/ui", "UI"),
];

/// Icons of Adwaita that have to come along (`icons/from-adwaita.toml`
/// says why): a theme is searched for every name of a request before the
/// next theme is, so ours would otherwise stand in for Adwaita icons they
/// were not drawn for.
#[derive(serde::Deserialize)]
struct FromAdwaita {
    symbolic: Vec<String>,
    colour: Vec<String>,
}

/// The Adwaita icon theme of this computer.
fn adwaita() -> Option<PathBuf> {
    let data_dirs = std::env::var("XDG_DATA_DIRS").unwrap_or_default();
    std::env::split_paths(&data_dirs)
        .chain(["/usr/share", "/usr/local/share"].map(PathBuf::from))
        .map(|dir| dir.join("icons/Adwaita"))
        .find(|dir| dir.join("scalable/places/folder.svg").is_file())
}

fn is_blue(svg: &str) -> bool {
    let lower = svg.to_ascii_lowercase();
    FOLDER_PAINT.iter().any(|(blue, _)| lower.contains(blue))
}

fn repaint(svg: &str) -> String {
    let mut svg = svg.to_string();
    for (blue, green) in FOLDER_PAINT {
        svg = svg.replace(blue, green).replace(&blue.to_ascii_uppercase(), green);
    }
    svg
}

/// Repaint the drawings in a folder of the copy. Links stay links.
fn repaint_dir(dir: &Path) -> Result<usize> {
    let mut painted = 0;
    for entry in std::fs::read_dir(dir).with_context(|| format!("reading {}", dir.display()))? {
        let path = entry?.path();
        if path.is_symlink() || path.extension().is_none_or(|ext| ext != "svg") {
            continue;
        }
        let svg = std::fs::read_to_string(&path)?;
        if is_blue(&svg) {
            std::fs::write(&path, repaint(&svg))?;
            painted += 1;
        }
    }
    Ok(painted)
}

/// Copy one Adwaita drawing into the theme, repainted. MoreWaita's own
/// drawing of the same name wins.
fn take_from_adwaita(from: &Path, to: &Path) -> Result<bool> {
    if to.symlink_metadata().is_ok() {
        return Ok(false);
    }
    let Ok(svg) = std::fs::read_to_string(from) else { return Ok(false) };
    if !is_blue(&svg) {
        return Ok(false);
    }
    std::fs::create_dir_all(to.parent().unwrap())?;
    std::fs::write(to, repaint(&svg))?;
    Ok(true)
}

/// MoreWaita's index, under our name and with a place for Adwaita's
/// `folder-open`, which lives in a folder MoreWaita does not have.
fn index_theme(morewaita: &str) -> Result<String> {
    let mut found = (false, false);
    let mut lines: Vec<String> = Vec::new();
    for line in morewaita.lines() {
        if line.starts_with("Name=") {
            lines.push(format!("Name={ICON_THEME}"));
            found.0 = true;
        } else if line.starts_with("Comment=") {
            lines.push(
                "Comment=Adwaita and MoreWaita icons with folders in Publicus green".to_string(),
            );
        } else if let Some(dirs) = line.strip_prefix("Directories=") {
            let ours: Vec<&str> = SYMBOLIC_DIRS.iter().map(|(dir, _)| *dir).collect();
            lines.push(format!("Directories={},scalable/status,{}", dirs.trim_end_matches(','), ours.join(",")));
            found.1 = true;
        } else {
            lines.push(line.to_string());
        }
    }
    if found != (true, true) {
        bail!("MoreWaita's index.theme is not laid out as expected");
    }
    lines.push(String::new());
    lines.extend(
        ["[scalable/status]", "Size=96", "Context=Status", "MinSize=16", "MaxSize=512", "Type=Scalable"]
            .map(String::from),
    );
    for (dir, context) in SYMBOLIC_DIRS {
        lines.push(String::new());
        lines.push(format!("[{dir}]"));
        lines.push(format!("Context={context}"));
        lines.extend(["Size=16", "MinSize=8", "MaxSize=512", "Type=Scalable"].map(String::from));
    }
    Ok(lines.join("\n") + "\n")
}

/// Put the theme together in `theme`, a folder that does not exist yet.
fn assemble(ctx: &Ctx, theme: &Path) -> Result<()> {
    let source = ctx.morewaita_src();
    for part in ["16x16", "scalable", "symbolic"] {
        util::copy_tree(&source.join(part), &theme.join(part))?;
    }
    // Files of MoreWaita's own build, not icons.
    util::run(Command::new("find").arg(theme).args(["-name", "meson.build", "-delete"]))?;
    let index = std::fs::read_to_string(source.join("index.theme"))?;
    std::fs::write(theme.join("index.theme"), index_theme(&index)?)?;

    let mut painted = repaint_dir(&theme.join("scalable/places"))?;
    painted += repaint_dir(&theme.join("16x16/places"))?;

    // The plain folder and the ones for Documents, Music and so on are
    // Adwaita's; MoreWaita only adds to them.
    match adwaita() {
        Some(adwaita) => {
            let places = adwaita.join("scalable/places");
            for entry in std::fs::read_dir(&places)?.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.ends_with(".svg") && !NOT_FOLDERS.contains(&name.as_str()) {
                    let to = theme.join("scalable/places").join(&name);
                    painted += usize::from(take_from_adwaita(&entry.path(), &to)?);
                }
            }
            for (dir, name) in ADWAITA_EXTRA {
                let from = adwaita.join("scalable").join(dir).join(name);
                let to = theme.join("scalable").join(dir).join(name);
                painted += usize::from(take_from_adwaita(&from, &to)?);
            }
        }
        None => ctx.warn(
            "GNOME's Adwaita icons were not found on this computer: \
             the plain folder keeps the colour of the icon theme it comes from",
        ),
    }
    // Adwaita's folder-open is the only thing in scalable/status.
    std::fs::create_dir_all(theme.join("scalable/status"))?;
    ctx.info(&format!("{painted} folder icons in Publicus green"));
    add_symbolic(ctx, theme)
}

/// The Publicus symbolic icons, and the Adwaita icons that go with them.
fn add_symbolic(ctx: &Ctx, theme: &Path) -> Result<()> {
    for (dir, _) in SYMBOLIC_DIRS {
        std::fs::create_dir_all(theme.join(dir))?;
    }
    let ours = ctx.data.join("icons/symbolic");
    if !ours.is_dir() {
        ctx.warn("the Publicus symbolic icons are not with the app: the small icons stay Adwaita's");
        return Ok(());
    }
    let mut count = 0;
    for context in std::fs::read_dir(&ours)?.flatten().filter(|e| e.path().is_dir()) {
        let to = theme.join("symbolic").join(context.file_name());
        std::fs::create_dir_all(&to)?;
        for icon in std::fs::read_dir(context.path())?.flatten() {
            if icon.path().extension().is_some_and(|ext| ext == "svg") {
                std::fs::copy(icon.path(), to.join(icon.file_name()))?;
                count += 1;
            }
        }
    }
    ctx.info(&format!("{count} symbolic icons from Publicus icon set P"));

    let list = ctx.data.join("icons/from-adwaita.toml");
    let (Some(adwaita), Ok(list)) = (adwaita(), std::fs::read_to_string(&list)) else { return Ok(()) };
    let list: FromAdwaita = toml::from_str(&list).context("reading icons/from-adwaita.toml")?;
    for file in list.symbolic.iter().chain(&list.colour) {
        let (from, to) = (adwaita.join(file), theme.join(file));
        // Kept when the theme has it already: the folders, painted green.
        if from.is_file() && to.symlink_metadata().is_err() && !file.contains("..") {
            std::fs::create_dir_all(to.parent().unwrap())?;
            std::fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

pub fn install(ctx: &Ctx, force: bool) -> Result<()> {
    let dest = ctx.icons_dest();
    ctx.step(&format!("Installing the {ICON_THEME} icons into {}", ctx.short(&dest)));
    if ctx.dry_run {
        ctx.info("would copy MoreWaita and colour the folders green");
        return Ok(());
    }
    ensure_sources(ctx, || ctx.morewaita_src().join("index.theme").is_file())?;

    // The app's version is part of it: the symbolic icons come with the app.
    let version = sources_version(ctx).map(|sources| format!("{sources}\n{RECIPE}\n{}", crate::version()));
    let theme = dest.join(ICON_THEME);
    let stamp = theme.join(STAMP);
    let current = !force
        && version.is_some()
        && std::fs::read_to_string(&stamp).ok().as_deref() == version.as_deref()
        && theme.join("index.theme").is_file();
    if current {
        ctx.info("icons are already up to date");
        return Ok(());
    }

    std::fs::create_dir_all(&dest)?;
    let staging = dest.join(".publicus-staging");
    util::remove(&staging)?;
    let made = (|| -> Result<()> {
        let staged = staging.join(ICON_THEME);
        assemble(ctx, &staged)?;
        std::fs::write(staged.join(STAMP), version.as_deref().unwrap_or("unversioned"))?;
        util::promote(&staging, &dest)?;
        Ok(())
    })();
    util::remove(&staging)?;
    made?;
    // Not every desktop reads a theme without its cache; GTK does.
    if util::has("gtk-update-icon-cache") {
        let _ = Command::new("gtk-update-icon-cache").args(["-q", "-f", "-t"]).arg(&theme).status();
    }
    Ok(())
}

/// Remove the Publicus icon theme this program installed, now that the
/// other set is chosen.
pub fn remove(ctx: &Ctx) -> Result<()> {
    let theme = ctx.icons_dest().join(ICON_THEME);
    if !theme.join(STAMP).is_file() {
        return Ok(());
    }
    ctx.step("Removing the MoreWaita icons, which are no longer chosen");
    if desktop_uses(ICON_THEME) {
        ctx.info("kept them: this desktop still uses them. Install with the desktop settings to move on.");
        return Ok(());
    }
    util::remove(&theme)?;
    ctx.info(&format!("removed {}", ctx.short(&theme)));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repaints_both_spellings_of_a_blue() {
        let svg = r##"<path fill="#438DE6"/><path style="fill:#a4caee"/><path fill="#77767b"/>"##;
        assert!(is_blue(svg));
        assert_eq!(
            repaint(svg),
            r##"<path fill="#0e7a3e"/><path style="fill:#3dcb7a"/><path fill="#77767b"/>"##
        );
        assert!(!is_blue(r##"<path fill="#77767b"/>"##));
    }

    #[test]
    fn index_gets_our_name_and_the_status_folder() {
        let index = index_theme("[Icon Theme]\nName=MoreWaita\nComment=x\nInherits=Adwaita\nDirectories=scalable/apps,scalable/places\n\n[scalable/apps]\nSize=96\n").unwrap();
        assert!(index.contains("Name=Publicus\n"));
        assert!(index.contains("Inherits=Adwaita\n"));
        assert!(index.contains("Directories=scalable/apps,scalable/places,scalable/status,symbolic/actions,symbolic/categories,symbolic/devices,symbolic/mimetypes,symbolic/ui\n"));
        assert!(index.contains("\n[scalable/status]\nSize=96\nContext=Status\nMinSize=16\nMaxSize=512\nType=Scalable\n"));
        assert!(index.ends_with("[symbolic/ui]\nContext=UI\nSize=16\nMinSize=8\nMaxSize=512\nType=Scalable\n"));
        assert!(index_theme("[Icon Theme]\nName=MoreWaita\n").is_err());
    }
}

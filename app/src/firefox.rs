//! Firefox draws its own window, so the GTK theme stops at its edge. It
//! does read two stylesheets from a profile's `chrome` folder; this adds
//! the Publicus colours there, for night and day. Firefox follows the
//! desktop's light/dark switch by itself.
//!
//! Stylesheets the user wrote stay as they are: ours go into files of
//! their own, and Firefox's two get one line that pulls them in.

use crate::ctx::Ctx;
use crate::util;
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

/// The file Firefox reads, the file of ours it pulls in, and what is in it.
const SHEETS: [(&str, &str, &str); 2] = [
    ("userChrome.css", "publicus-chrome.css", include_str!("../assets/firefox/userChrome.css")),
    ("userContent.css", "publicus-content.css", include_str!("../assets/firefox/userContent.css")),
];
/// Firefox only reads the `chrome` folder when this is on.
const PREF_NAME: &str = "toolkit.legacyUserProfileCustomizations.stylesheets";
const MARK: &str = "Publicus Theme";

fn import(ours: &str) -> String {
    format!("@import \"{ours}\"; /* {MARK} */")
}

fn pref() -> String {
    format!("user_pref(\"{PREF_NAME}\", true); // {MARK}")
}

/// Where Firefox keeps profiles: its own folder, the newer one under
/// `~/.config`, and the same two inside the Flatpak and the snap.
fn roots(ctx: &Ctx) -> Vec<PathBuf> {
    let config = ctx.config_dir().parent().map(Path::to_path_buf).unwrap_or_else(|| ctx.home.join(".config"));
    let flatpak = ctx.home.join(".var/app/org.mozilla.firefox");
    vec![
        ctx.home.join(".mozilla/firefox"),
        config.join("mozilla/firefox"),
        flatpak.join(".mozilla/firefox"),
        flatpak.join("config/mozilla/firefox"),
        ctx.home.join("snap/firefox/common/.mozilla/firefox"),
    ]
}

/// The profile folders that `profiles.ini` in `root` names.
fn listed(root: &Path, ini: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for section in ini.split("\n[").filter(|s| s.trim_start_matches('[').starts_with("Profile")) {
        let value = |key: &str| section.lines().find_map(|l| l.trim().strip_prefix(key)).map(str::trim);
        let Some(path) = value("Path=").filter(|p| !p.is_empty()) else { continue };
        found.push(if value("IsRelative=") == Some("0") { PathBuf::from(path) } else { root.join(path) });
    }
    found
}

/// Every Firefox profile of this user.
pub fn profiles(ctx: &Ctx) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = Vec::new();
    for root in roots(ctx) {
        let Ok(ini) = std::fs::read_to_string(root.join("profiles.ini")) else { continue };
        for profile in listed(&root, &ini) {
            if profile.is_dir() && !found.contains(&profile) {
                found.push(profile);
            }
        }
    }
    found
}

/// `text` with `line` in it. An `@import` only counts before every other
/// rule, so it goes first; a line for `user.js` goes last.
fn with_line(text: &str, line: &str, first: bool) -> String {
    if text.lines().any(|l| l.trim() == line) {
        return text.to_string();
    }
    if first {
        // Only `@charset` may stand before an `@import`.
        match text.split_once('\n') {
            Some((head, rest)) if head.trim_start().starts_with("@charset") => format!("{head}\n{line}\n{rest}"),
            _ => format!("{line}\n{text}"),
        }
    } else if text.is_empty() || text.ends_with('\n') {
        format!("{text}{line}\n")
    } else {
        format!("{text}\n{line}\n")
    }
}

fn without_line(text: &str, line: &str) -> String {
    let kept: Vec<&str> = text.lines().filter(|l| l.trim() != line).collect();
    if kept.iter().all(|l| l.trim().is_empty()) {
        return String::new();
    }
    let mut out = kept.join("\n");
    if text.ends_with('\n') {
        out.push('\n');
    }
    out
}

fn read(file: &Path) -> String {
    std::fs::read_to_string(file).unwrap_or_default()
}

/// Writes `text`, or takes the file away when nothing is left in it.
fn put(file: &Path, text: &str) -> Result<()> {
    if text.is_empty() {
        return util::remove(file);
    }
    std::fs::write(file, text).with_context(|| format!("writing {}", file.display()))
}

/// Whether `profile` has the Publicus colours.
fn has(profile: &Path) -> bool {
    SHEETS.iter().all(|(theirs, ours, _)| {
        profile.join("chrome").join(ours).is_file()
            && read(&profile.join("chrome").join(theirs)).lines().any(|l| l.trim() == import(ours))
    })
}

/// How many profiles there are, and how many have the Publicus colours.
pub fn state(ctx: &Ctx) -> (usize, usize) {
    let profiles = profiles(ctx);
    (profiles.len(), profiles.iter().filter(|p| has(p)).count())
}

pub fn install(ctx: &Ctx) -> Result<()> {
    let profiles = profiles(ctx);
    if profiles.is_empty() {
        // No Firefox here, or one that has never been opened.
        return Ok(());
    }
    if ctx.dry_run {
        for profile in &profiles {
            ctx.info(&format!("would add the Publicus colours to Firefox in {}", ctx.short(&profile.join("chrome"))));
        }
        return Ok(());
    }
    let fresh = profiles.iter().filter(|p| !has(p)).count();
    for profile in &profiles {
        let chrome = profile.join("chrome");
        std::fs::create_dir_all(&chrome).with_context(|| format!("creating {}", chrome.display()))?;
        for (theirs, ours, sheet) in SHEETS {
            std::fs::write(chrome.join(ours), sheet).with_context(|| format!("writing {ours}"))?;
            let file = chrome.join(theirs);
            put(&file, &with_line(&read(&file), &import(ours), true))?;
        }
        let user_js = profile.join("user.js");
        let text = read(&user_js);
        // Someone who switched it on themself keeps their own line.
        let on = text.lines().any(|l| l.contains(PREF_NAME) && l.contains("true") && !l.trim_start().starts_with("//"));
        if !on {
            put(&user_js, &with_line(&text, &pref(), false))?;
        }
    }
    let which = if profiles.len() == 1 { "its profile".to_string() } else { format!("{} profiles", profiles.len()) };
    ctx.info(&format!("Firefox: Publicus colours in {which}"));
    if fresh > 0 {
        ctx.info("Firefox shows them after it is closed and opened again.");
    }
    Ok(())
}

pub fn remove(ctx: &Ctx) -> Result<()> {
    let mut removed = 0;
    for profile in profiles(ctx) {
        let chrome = profile.join("chrome");
        let mut ours_here = false;
        for (theirs, ours, _) in SHEETS {
            let sheet = chrome.join(ours);
            if sheet.is_file() {
                ours_here = true;
                util::remove(&sheet)?;
            }
            let file = chrome.join(theirs);
            let text = read(&file);
            let left = without_line(&text, &import(ours));
            if left != text {
                ours_here = true;
                put(&file, &left)?;
            }
        }
        // Goes only when nothing of the user's is in it.
        let _ = std::fs::remove_dir(&chrome);
        let user_js = profile.join("user.js");
        let text = read(&user_js);
        let left = without_line(&text, &pref());
        if left != text {
            put(&user_js, &left)?;
        }
        removed += ours_here as usize;
    }
    if removed > 0 {
        ctx.info("removed the Publicus colours from Firefox");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_profiles_firefox_lists() {
        let ini = "[Install4F96D1932A9F858E]\nDefault=abc.default-release\n\n[Profile1]\nName=default\nIsRelative=1\nPath=abc.default\n\n[Profile0]\nName=work\nIsRelative=0\nPath=/data/work\n\n[General]\nStartWithLastProfile=1\n";
        assert_eq!(
            listed(Path::new("/home/u/.mozilla/firefox"), ini),
            [PathBuf::from("/home/u/.mozilla/firefox/abc.default"), PathBuf::from("/data/work")]
        );
    }

    #[test]
    fn a_stylesheet_of_the_users_own_comes_back_as_it_was() {
        let line = import("publicus-chrome.css");
        for own in ["", "#nav-bar { color: red; }\n", "@charset \"utf-8\";\n#nav-bar { color: red; }", "\n\n.a {}\n"] {
            let with = with_line(own, &line, true);
            assert_eq!(with.matches(&line).count(), 1);
            // The import stands before every rule.
            assert!(with.find(&line).unwrap() <= with.find('{').unwrap_or(usize::MAX));
            // Adding it twice changes nothing.
            assert_eq!(with_line(&with, &line, true), with);
            let back = without_line(&with, &line);
            assert_eq!(back, if own.trim().is_empty() { "" } else { own });
        }
        let js = "user_pref(\"a.b\", 1);";
        let with = with_line(js, &pref(), false);
        assert!(with.ends_with(&format!("{}\n", pref())));
        assert_eq!(without_line(&with, &pref()).trim_end(), js);
    }
}

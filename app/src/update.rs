//! Updating the icon sources. This needs the git checkout: it moves the
//! icon submodules to their newest commits. The theme has no upstream any
//! more: Catppuccin GTK Theme was archived in October 2026 and the theme in
//! `themes/` is developed here.

use crate::ctx::Ctx;
use crate::util;
use anyhow::{bail, Result};
use std::process::Command;

/// Where the app and the theme are developed: the source and the issues.
pub const REPO_URL: &str = "https://github.com/JustinElst/Publicus-Linux-Desktop-Theme";
pub const RELEASES_URL: &str = "https://github.com/JustinElst/Publicus-Linux-Desktop-Theme/releases";

fn git(ctx: &Ctx, args: &[&str]) -> Result<String> {
    util::run(Command::new("git").args(args).current_dir(&ctx.data)).map(|s| s.trim().to_string())
}

/// What an update run found or did.
#[derive(Default)]
pub struct Outcome {
    pub changed: bool,
}

pub fn run(ctx: &Ctx, check_only: bool) -> Result<Outcome> {
    if !ctx.is_checkout() {
        bail!(
            "updating from the sources needs a git checkout of the repository.\n\
             This is the packaged app: download the newest AppImage from {RELEASES_URL}"
        );
    }
    if !check_only && !git(ctx, &["status", "--porcelain", "--untracked-files=no"])?.is_empty() {
        bail!("the repository has uncommitted changes; commit or stash them first");
    }
    let mut outcome = Outcome::default();
    update_sources(ctx, check_only, &mut outcome)?;
    Ok(outcome)
}

fn update_sources(ctx: &Ctx, check_only: bool, outcome: &mut Outcome) -> Result<()> {
    let listing = git(ctx, &["config", "-f", ".gitmodules", "--get-regexp", r"^submodule\..*\.path$"])?;
    let mut bumped = Vec::new();
    for path in listing.lines().filter_map(|l| l.split_whitespace().nth(1)) {
        let name = path.rsplit('/').next().unwrap_or(path);
        ctx.step(&format!("Source: {name}"));
        // The commit this repository pins the source to.
        let before = git(ctx, &["rev-parse", &format!("HEAD:{path}")]).unwrap_or_default();
        if check_only {
            let url = git(ctx, &["config", "-f", ".gitmodules", &format!("submodule.{path}.url")])?;
            let remote = util::query("git", &["ls-remote", &url, "HEAD"]).unwrap_or_default();
            let newest = remote.split_whitespace().next().unwrap_or("");
            if newest.is_empty() {
                ctx.warn("could not reach the remote");
            } else if newest == before {
                ctx.info("up to date");
            } else {
                ctx.info(&format!("update available: {} -> {}", short(&before), short(newest)));
                outcome.changed = true;
            }
            continue;
        }
        git(ctx, &["submodule", "update", "--init", "--remote", "--depth", "1", "--", path])?;
        let after = git(ctx, &["-C", path, "rev-parse", "HEAD"])?;
        if after == before {
            ctx.info("up to date");
        } else {
            ctx.info(&format!("updated {} -> {}", short(&before), short(&after)));
            bumped.push((path.to_string(), name.to_string()));
        }
    }
    if !bumped.is_empty() {
        let names: Vec<&str> = bumped.iter().map(|(_, name)| name.as_str()).collect();
        // A Conventional Commit, so the next release picks the new icons up.
        let message = format!("fix(sources): update {}", names.join(", "));
        let mut args = vec!["commit", "--quiet", "-m", &message, "--"];
        args.extend(bumped.iter().map(|(path, _)| path.as_str()));
        git(ctx, &args)?;
        ctx.info(&format!("committed: {message}"));
        outcome.changed = true;
    }
    Ok(())
}

fn short(rev: &str) -> &str {
    &rev[..rev.len().min(8)]
}

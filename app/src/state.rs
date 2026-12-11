//! What this computer was set to before the app changed it, so that
//! `remove` can put it back.
//!
//! One file, `before.toml` in the app's state folder: a setting's name and
//! the value it had the first time the app was about to change it. A later
//! install does not overwrite an entry, or the record would end up saying
//! "it was Publicus before".

use crate::ctx::Ctx;
use anyhow::{Context, Result};
use std::collections::BTreeMap;
use std::path::PathBuf;

pub fn file(ctx: &Ctx) -> PathBuf {
    ctx.state_dir().join("before.toml")
}

pub fn load(ctx: &Ctx) -> BTreeMap<String, String> {
    std::fs::read_to_string(file(ctx))
        .ok()
        .and_then(|text| toml::from_str(&text).ok())
        .unwrap_or_default()
}

/// Note what `key` was, unless that is already on record. Nothing is
/// written in a dry run.
pub fn remember(ctx: &Ctx, key: &str, value: &str) -> Result<()> {
    if ctx.dry_run {
        return Ok(());
    }
    let mut before = load(ctx);
    if before.contains_key(key) {
        return Ok(());
    }
    before.insert(key.to_string(), value.to_string());
    let path = file(ctx);
    std::fs::create_dir_all(ctx.state_dir())?;
    let text = toml::to_string(&before).context("writing down what was set before")?;
    std::fs::write(&path, text).with_context(|| format!("writing {}", path.display()))
}

pub fn forget(ctx: &Ctx) -> Result<()> {
    let path = file(ctx);
    if path.exists() {
        std::fs::remove_file(&path).with_context(|| format!("removing {}", path.display()))?;
    }
    Ok(())
}

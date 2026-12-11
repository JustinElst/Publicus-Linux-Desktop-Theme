//! The interface font. The design system is set in Inter; this installs it
//! for the user and makes it the desktop's font, at the size the desktop
//! already had.

use crate::ctx::Ctx;
use crate::{desktop, util};
use anyhow::{Context, Result};
use std::path::PathBuf;
use std::process::Command;

pub const INTER: &[u8] = include_bytes!("../assets/fonts/Inter-Variable.ttf");
const LICENCE: &str = include_str!("../assets/fonts/OFL-Inter.txt");
/// The family name inside the font file, which is what the desktop asks for.
const FAMILY: &str = "Inter";
const KEYS: [&str; 2] = ["font-name", "document-font-name"];

/// A folder of our own inside the user's fonts, so removing is one delete.
pub fn dir(ctx: &Ctx) -> PathBuf {
    let data = ctx.icons_dest();
    data.parent().unwrap_or(&data).join("fonts/publicus")
}

/// `'Adwaita Sans 12'` -> `Inter 12`. A value without a size gets 11, the
/// desktop's own default.
fn with_family(current: &str) -> String {
    let size = current
        .trim_matches('\'')
        .rsplit(' ')
        .next()
        .filter(|last| last.parse::<f32>().is_ok())
        .unwrap_or("11");
    format!("{FAMILY} {size}")
}

pub fn install(ctx: &Ctx) -> Result<()> {
    let dir = dir(ctx);
    let file = dir.join("Inter-Variable.ttf");
    if ctx.dry_run {
        ctx.info(&format!("would install Inter into {}", ctx.short(&dir)));
    } else if std::fs::read(&file).map(|have| have != INTER).unwrap_or(true) {
        std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
        std::fs::write(&file, INTER).with_context(|| format!("writing {}", file.display()))?;
        std::fs::write(dir.join("OFL-Inter.txt"), LICENCE)?;
        if util::has("fc-cache") {
            let _ = Command::new("fc-cache").arg(&dir).status();
        }
        ctx.info(&format!("installed Inter into {}", ctx.short(&dir)));
    }
    for key in KEYS {
        if !desktop::has_key(desktop::INTERFACE, key) {
            continue;
        }
        let current = desktop::get(desktop::INTERFACE, key).unwrap_or_default();
        desktop::set(ctx, desktop::INTERFACE, key, &with_family(&current))?;
    }
    Ok(())
}

pub fn remove(ctx: &Ctx) -> Result<()> {
    let dir = dir(ctx);
    if dir.is_dir() {
        util::remove(&dir)?;
        if util::has("fc-cache") {
            let _ = Command::new("fc-cache").status();
        }
        ctx.info(&format!("removed {}", ctx.short(&dir)));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_size_the_desktop_had() {
        assert_eq!(with_family("'Adwaita Sans 12'"), "Inter 12");
        assert_eq!(with_family("Cantarell 10.5"), "Inter 10.5");
        assert_eq!(with_family("'Inter'"), "Inter 11");
        assert_eq!(with_family(""), "Inter 11");
    }
}

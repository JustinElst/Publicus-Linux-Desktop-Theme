//! The wallpaper: one drawing for the night and one for the day. GNOME
//! shows the one that goes with the mode by itself.

use crate::ctx::Ctx;
use crate::{desktop, util};
use anyhow::{Context, Result};
use std::path::PathBuf;

const SCHEMA: &str = "org.gnome.desktop.background";
const NIGHT: (&str, &str) =
    ("publicus-noordzee.svg", include_str!("../assets/wallpaper/publicus-noordzee.svg"));
const DAY: (&str, &str) =
    ("publicus-polderlicht.svg", include_str!("../assets/wallpaper/publicus-polderlicht.svg"));

fn data(ctx: &Ctx) -> PathBuf {
    let icons = ctx.icons_dest();
    icons.parent().unwrap_or(&icons).to_path_buf()
}

fn dir(ctx: &Ctx) -> PathBuf {
    data(ctx).join("backgrounds")
}

/// Lists the pair in Settings > Appearance, as one wallpaper with a day
/// and a night side.
fn listing(ctx: &Ctx) -> PathBuf {
    data(ctx).join("gnome-background-properties/publicus.xml")
}

fn listing_text(ctx: &Ctx) -> String {
    let dir = dir(ctx);
    format!(
        "<?xml version=\"1.0\"?>\n\
         <!DOCTYPE wallpapers SYSTEM \"gnome-wp-list.dtd\">\n\
         <wallpapers>\n\
         \x20 <wallpaper deleted=\"false\">\n\
         \x20   <name>Publicus</name>\n\
         \x20   <filename>{}</filename>\n\
         \x20   <filename-dark>{}</filename-dark>\n\
         \x20   <options>zoom</options>\n\
         \x20   <shade_type>solid</shade_type>\n\
         \x20   <pcolor>#F3F4EF</pcolor>\n\
         \x20   <scolor>#0A0F13</scolor>\n\
         \x20 </wallpaper>\n\
         </wallpapers>\n",
        dir.join(DAY.0).display(),
        dir.join(NIGHT.0).display()
    )
}

pub fn install(ctx: &Ctx) -> Result<()> {
    ctx.step("Setting the wallpaper");
    if !util::has("gsettings") || !desktop::has_key(SCHEMA, "picture-uri-dark") {
        ctx.info("this desktop has no day and night wallpaper setting, left alone");
        return Ok(());
    }
    let dir = dir(ctx);
    if ctx.dry_run {
        ctx.info(&format!("would put the two wallpapers in {}", ctx.short(&dir)));
    } else {
        std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
        for (name, drawing) in [NIGHT, DAY] {
            std::fs::write(dir.join(name), drawing)
                .with_context(|| format!("writing {}", dir.join(name).display()))?;
        }
        let listing = listing(ctx);
        std::fs::create_dir_all(listing.parent().unwrap())?;
        std::fs::write(&listing, listing_text(ctx))?;
    }
    desktop::set(ctx, SCHEMA, "picture-uri", &format!("file://{}", dir.join(DAY.0).display()))?;
    desktop::set(ctx, SCHEMA, "picture-uri-dark", &format!("file://{}", dir.join(NIGHT.0).display()))?;
    desktop::set(ctx, SCHEMA, "picture-options", "zoom")?;
    Ok(())
}

pub fn remove(ctx: &Ctx) -> Result<()> {
    let dir = dir(ctx);
    let mut gone = false;
    for path in [dir.join(NIGHT.0), dir.join(DAY.0), listing(ctx)] {
        if path.is_file() {
            util::remove(&path)?;
            gone = true;
        }
    }
    if gone {
        ctx.info(&format!("removed the wallpapers from {}", ctx.short(&dir)));
    }
    Ok(())
}

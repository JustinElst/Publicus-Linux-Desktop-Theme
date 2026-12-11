//! The whole installation, as a list of parts that can be run separately.

use crate::config::Config;
use crate::ctx::Ctx;
use crate::{desktop, icons, theme, wallpaper};
use anyhow::Result;

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum Part {
    /// Build the GTK theme and link the GTK config folders to it
    Theme,
    /// The chosen icon set, with its folders in Publicus green
    Icons,
    /// Select the theme, icons, font and terminal colours on this desktop
    Settings,
    /// Let Flatpak apps read and use the theme
    Flatpak,
    /// The Publicus wallpapers: eight scenes, each for the night and the day,
    /// at the size of the screen
    Wallpaper,
}

pub const ALL: [Part; 5] = [Part::Theme, Part::Icons, Part::Settings, Part::Flatpak, Part::Wallpaper];

pub fn run(ctx: &Ctx, cfg: &Config, parts: &[Part], force_icons: bool) -> Result<()> {
    cfg.validate()?;
    if parts.contains(&Part::Theme) {
        theme::install(ctx, cfg)?;
    }
    if parts.contains(&Part::Icons) {
        icons::install(ctx, cfg, force_icons)?;
    }
    if parts.contains(&Part::Settings) {
        desktop::apply_settings(ctx, cfg, parts.contains(&Part::Theme))?;
    }
    if parts.contains(&Part::Flatpak) {
        desktop::apply_flatpak(ctx, cfg)?;
    }
    if parts.contains(&Part::Wallpaper) {
        wallpaper::install(ctx, cfg)?;
    }
    if parts.contains(&Part::Theme) && !ctx.dry_run {
        theme::remove_superseded(ctx, cfg)?;
    }
    if parts.contains(&Part::Icons) && !ctx.dry_run {
        icons::remove_superseded(ctx, cfg)?;
    }
    ctx.step(if ctx.dry_run { "Dry run finished, nothing was changed" } else { "Done" });
    if !ctx.dry_run && parts.contains(&Part::Theme) {
        ctx.info("Apps that are already open pick the theme up after a restart.");
    }
    Ok(())
}

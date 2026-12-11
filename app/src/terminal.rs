//! Terminal colours. Ptyxis, GNOME's terminal, reads palettes from the
//! user's data folder; this adds one in Publicus colours, for night and
//! day, and selects it for the default profile.

use crate::ctx::Ctx;
use crate::{desktop, util};
use anyhow::{Context, Result};
use std::path::PathBuf;

const SCHEMA: &str = "org.gnome.Ptyxis";
/// Ptyxis names a palette by its file name.
const ID: &str = "publicus";

/// Night is Noordzee, day is Polderlicht. Text and page are the design
/// system's; red, yellow and green are its signs. The blue is its indigo
/// and the cyan its cyan, which keeps the two apart; it has no magenta, so
/// that one is drawn at the same lightness and strength as the others.
/// Every colour reads on its page at 4.5:1 or better.
const PALETTE: &str = "\
[Palette]
Name=Publicus

[Dark]
Foreground=#E7ECF0
Background=#0A0F13
Cursor=#E7ECF0
CursorForeground=#0A0F13
TitlebarForeground=#E7ECF0
TitlebarBackground=#0A0F13
Color0=#222D37
Color1=#FF8A7A
Color2=#3DCB7A
Color3=#FFC51A
Color4=#8AA8FF
Color5=#DB97DF
Color6=#71CDFC
Color7=#D4DBE1
Color8=#8A96A3
Color9=#FFADA0
Color10=#74D697
Color11=#FFD45C
Color12=#A9C0FF
Color13=#E5B3E8
Color14=#9CDCFF
Color15=#F6F7F8

[Light]
Foreground=#14202B
Background=#F3F4EF
Cursor=#14202B
CursorForeground=#F3F4EF
TitlebarForeground=#14202B
TitlebarBackground=#F3F4EF
Color0=#14202B
Color1=#B4271B
Color2=#0E7A3E
Color3=#7A5000
Color4=#1D4ED8
Color5=#8B3891
Color6=#006BA2
Color7=#C9CDC3
Color8=#5B6672
Color9=#962015
Color10=#0A6634
Color11=#553600
Color12=#143CAC
Color13=#712A76
Color14=#00527F
Color15=#FFFFFF
";

fn file(ctx: &Ctx) -> PathBuf {
    let data = ctx.icons_dest();
    data.parent()
        .unwrap_or(&data)
        .join("org.gnome.Ptyxis/palettes")
        .join(format!("{ID}.palette"))
}

/// The settings of the profile new terminals open with.
fn profile() -> Option<String> {
    let uuid = desktop::get(SCHEMA, "default-profile-uuid").filter(|uuid| !uuid.is_empty())?;
    Some(format!("{SCHEMA}.Profile:/org/gnome/Ptyxis/Profiles/{uuid}/"))
}

pub fn install(ctx: &Ctx) -> Result<()> {
    if !desktop::has_key(SCHEMA, "default-profile-uuid") {
        // No Ptyxis here; other terminals keep their own colours.
        return Ok(());
    }
    let file = file(ctx);
    if ctx.dry_run {
        ctx.info(&format!("would write the terminal colours to {}", ctx.short(&file)));
    } else {
        let dir = file.parent().unwrap();
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        std::fs::write(&file, PALETTE).with_context(|| format!("writing {}", file.display()))?;
    }
    match profile() {
        Some(profile) => desktop::set(ctx, &profile, "palette", ID)?,
        None => ctx.info("Ptyxis has no profile yet: pick the Publicus colours in its preferences"),
    }
    Ok(())
}

pub fn remove(ctx: &Ctx) -> Result<()> {
    let file = file(ctx);
    if file.is_file() {
        util::remove(&file)?;
        ctx.info(&format!("removed {}", ctx.short(&file)));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(hex: &str) -> f64 {
        let channel = |i: usize| {
            let c = u8::from_str_radix(&hex[i..i + 2], 16).unwrap() as f64 / 255.0;
            if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * channel(1) + 0.7152 * channel(3) + 0.0722 * channel(5)
    }

    /// Every text colour of a mode against that mode's page. Colour 0 by
    /// night and 7 and 15 by day are the page-like ones programs draw
    /// backgrounds with, so they are left out.
    #[test]
    fn colours_read_on_their_page() {
        for (mode, skip) in [("[Dark]", vec!["Color0"]), ("[Light]", vec!["Color7", "Color15"])] {
            let section = PALETTE.split(mode).nth(1).unwrap().split("\n[").next().unwrap();
            let value = |key: &str| {
                section.lines().find_map(|l| l.strip_prefix(&format!("{key}="))).unwrap().to_string()
            };
            let page = luminance(&value("Background"));
            for line in section.lines().filter(|l| l.starts_with("Color") || l.starts_with("Foreground")) {
                let (key, colour) = line.split_once('=').unwrap();
                if skip.contains(&key) {
                    continue;
                }
                let (a, b) = (luminance(colour).max(page), luminance(colour).min(page));
                let contrast = (a + 0.05) / (b + 0.05);
                assert!(contrast >= 4.5, "{mode} {key} {colour}: {contrast:.2}");
            }
        }
    }
}

//! The wallpapers: eight scenes from the app, each a picture for the night and
//! one for the day. All eight are listed in Settings > Appearance, and the
//! one chosen in the settings file is selected; GNOME shows the side that
//! goes with the mode by itself.
//!
//! The app carries the pictures at 1920 x 1080. For a larger screen it gets
//! the pack that fits from the project's releases on GitHub: one tar of the
//! sixteen pictures per size. Only the packs listed in
//! assets/wallpaper/packs.toml are taken, each by its checksum.

use crate::config::{self, Config};
use crate::ctx::Ctx;
use crate::{desktop, selfupdate, util};
use anyhow::{bail, Context, Result};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

const SCHEMA: &str = "org.gnome.desktop.background";

/// The height of the pictures the app carries.
const BUILT_IN: u32 = 1080;

/// The pictures for a computer whose screens cannot be found.
const UNKNOWN_SCREEN: u32 = 2160;

/// What the settings file calls each size, and how high its pictures are.
const SIZES: [(&str, u32); 5] = [("1080p", BUILT_IN), ("1440p", 1440), ("4k", 2160), ("5k", 2880), ("8k", 4320)];

pub struct Scene {
    /// What the settings file calls it.
    pub key: &'static str,
    /// What it shows, to follow "Publicus: ".
    pub shows: &'static str,
    day: (&'static str, &'static [u8]),
    night: (&'static str, &'static [u8]),
    thumb_day: &'static [u8],
    thumb_night: &'static [u8],
}

impl Scene {
    /// The small picture for the app's window.
    pub fn thumb(&self, dark: bool) -> &'static [u8] {
        if dark { self.thumb_night } else { self.thumb_day }
    }

    /// As a caption: "The canvas".
    pub fn caption(&self) -> String {
        let mut chars = self.shows.chars();
        match chars.next() {
            Some(first) => first.to_uppercase().chain(chars).collect(),
            None => String::new(),
        }
    }
}

macro_rules! scene {
    ($key:literal, $shows:literal) => {
        Scene {
            key: $key,
            shows: $shows,
            day: (
                concat!("publicus-", $key, "-polderlicht.jpg"),
                include_bytes!(concat!("../assets/wallpaper/builtin/publicus-", $key, "-polderlicht.jpg")),
            ),
            night: (
                concat!("publicus-", $key, "-noordzee.jpg"),
                include_bytes!(concat!("../assets/wallpaper/builtin/publicus-", $key, "-noordzee.jpg")),
            ),
            thumb_day: include_bytes!(concat!("../assets/wallpaper/thumbs/publicus-", $key, "-polderlicht.jpg")),
            thumb_night: include_bytes!(concat!("../assets/wallpaper/thumbs/publicus-", $key, "-noordzee.jpg")),
        }
    };
}

/// In the order Settings and the app's window list them.
pub static SCENES: [Scene; 8] = [
    scene!("canvas", "the canvas"),
    scene!("run", "a run"),
    scene!("builder", "the builder"),
    scene!("timeline", "a run's timeline"),
    scene!("portal", "a portal"),
    scene!("agent", "an agent"),
    scene!("answer", "an answer"),
    scene!("search", "a search by meaning"),
];

/// What earlier versions put in the folder, taken away on install and remove.
const EARLIER: [&str; 4] = [
    "publicus-noordzee.svg",
    "publicus-polderlicht.svg",
    // From builds made while the scenes were being drawn.
    "publicus-noordzee.jpg",
    "publicus-polderlicht.jpg",
];

/// How long a pack may take to come down before the install goes on without it.
const PATIENCE: std::time::Duration = std::time::Duration::from_secs(600);

/// Says which pictures are in the folder: "<height> <pack's checksum>".
const MARK: &str = ".publicus-wallpapers";

/// The packs on GitHub, as packaging/wallpaper-packs.sh wrote them down.
#[derive(Deserialize)]
struct Packs {
    /// The release that holds them.
    release: String,
    #[serde(default)]
    pack: Vec<Pack>,
}

#[derive(Deserialize)]
struct Pack {
    height: u32,
    file: String,
    bytes: u64,
    sha256: String,
}

fn packs() -> &'static Packs {
    static PACKS: OnceLock<Packs> = OnceLock::new();
    PACKS.get_or_init(|| {
        let mut packs: Packs =
            toml::from_str(include_str!("../assets/wallpaper/packs.toml")).expect("assets/wallpaper/packs.toml");
        packs.pack.sort_by_key(|pack| pack.height);
        packs
    })
}

/// "3840 × 2160" for 2160: every picture is 16:9.
pub fn size_label(height: u32) -> String {
    format!("{} × {}", height * 16 / 9, height)
}

pub fn scene(key: &str) -> &'static Scene {
    let named = |key: &str| SCENES.iter().find(|scene| scene.key == key);
    named(key).or_else(|| named(config::WALLPAPER_SCENE)).unwrap_or(&SCENES[0])
}

/// The pixel sizes of the screens that are plugged in, as the kernel has
/// them. PUBLICUS_SCREENS=2560x1600,1920x1080 stands in for them in a test.
pub fn screens() -> Vec<(u32, u32)> {
    let size = |text: &str| -> Option<(u32, u32)> {
        let (w, h) = text.trim().split_once('x')?;
        let digits = |part: &str| part.chars().take_while(char::is_ascii_digit).collect::<String>().parse().ok();
        Some((digits(w)?, digits(h)?))
    };
    if let Ok(given) = std::env::var("PUBLICUS_SCREENS") {
        return given.split(',').filter_map(size).collect();
    }
    let Ok(outputs) = std::fs::read_dir("/sys/class/drm") else { return Vec::new() };
    let mut found = Vec::new();
    for output in outputs.flatten() {
        let path = output.path();
        let plugged_in = std::fs::read_to_string(path.join("status")).is_ok_and(|status| status.trim() == "connected");
        if !plugged_in {
            continue;
        }
        // The first mode listed is the one the screen prefers.
        let modes = std::fs::read_to_string(path.join("modes")).unwrap_or_default();
        if let Some(screen) = modes.lines().next().and_then(size) {
            found.push(screen);
        }
    }
    found.sort();
    found
}

/// How high a 16:9 picture has to be to fill a screen without being
/// enlarged: GNOME zooms it until it covers the screen.
fn fills(&(w, h): &(u32, u32)) -> u32 {
    h.max((w * 9).div_ceil(16))
}

/// The screen that needs the largest pictures.
pub fn largest(screens: &[(u32, u32)]) -> Option<(u32, u32)> {
    screens.iter().copied().max_by_key(|screen| (fills(screen), screen.0))
}

/// The heights there are pictures for, smallest first.
fn heights() -> Vec<u32> {
    let mut heights = vec![BUILT_IN];
    heights.extend(packs().pack.iter().map(|pack| pack.height));
    heights
}

/// The smallest size that fills the screens, or the largest there is.
fn height_for(needed: u32, heights: &[u32]) -> u32 {
    heights.iter().copied().find(|&height| height >= needed).or(heights.last().copied()).unwrap_or(BUILT_IN)
}

/// The height of the pictures this computer gets: what the settings file
/// says, or what fits its screens.
pub fn wanted_height(cfg: &Config) -> u32 {
    if let Some(&(_, asked)) = SIZES.iter().find(|(name, _)| *name == cfg.wallpaper.size) {
        // A size there is no pack for gets the nearest there is.
        return height_for(asked, &heights());
    }
    height_for(largest(&screens()).map_or(UNKNOWN_SCREEN, |screen| fills(&screen)), &heights())
}

fn files() -> impl Iterator<Item = (&'static str, &'static [u8])> {
    SCENES.iter().flat_map(|scene| [scene.day, scene.night])
}

fn data(ctx: &Ctx) -> PathBuf {
    let icons = ctx.icons_dest();
    icons.parent().unwrap_or(&icons).to_path_buf()
}

fn dir(ctx: &Ctx) -> PathBuf {
    data(ctx).join("backgrounds")
}

/// Lists the scenes in Settings > Appearance, each as one wallpaper with a
/// day and a night side.
fn listing(ctx: &Ctx) -> PathBuf {
    data(ctx).join("gnome-background-properties/publicus.xml")
}

fn listing_text(ctx: &Ctx) -> String {
    let dir = dir(ctx);
    let mut text = String::from(
        "<?xml version=\"1.0\"?>\n<!DOCTYPE wallpapers SYSTEM \"gnome-wp-list.dtd\">\n<wallpapers>\n",
    );
    for scene in &SCENES {
        text.push_str(&format!(
            "  <wallpaper deleted=\"false\">\n\
             \x20   <name>Publicus: {}</name>\n\
             \x20   <filename>{}</filename>\n\
             \x20   <filename-dark>{}</filename-dark>\n\
             \x20   <options>zoom</options>\n\
             \x20   <shade_type>solid</shade_type>\n\
             \x20   <pcolor>#F3F4EF</pcolor>\n\
             \x20   <scolor>#0A0F13</scolor>\n\
             \x20 </wallpaper>\n",
            scene.shows,
            dir.join(scene.day.0).display(),
            dir.join(scene.night.0).display()
        ));
    }
    text.push_str("</wallpapers>\n");
    text
}

/// Which pictures the folder holds, if they are all there: their height and
/// the checksum of the pack they came from (`built-in` for the app's own).
fn in_place(dir: &Path) -> Option<(u32, String)> {
    if !files().all(|(name, _)| dir.join(name).is_file()) {
        return None;
    }
    let mark = std::fs::read_to_string(dir.join(MARK)).ok()?;
    let (height, from) = mark.trim().split_once(' ')?;
    Some((height.parse().ok()?, from.to_string()))
}

fn mark(dir: &Path, height: u32, from: &str) -> Result<()> {
    std::fs::write(dir.join(MARK), format!("{height} {from}\n")).context("noting which wallpapers are in place")
}

fn write_built_in(dir: &Path) -> Result<()> {
    for (name, picture) in files() {
        std::fs::write(dir.join(name), picture).with_context(|| format!("writing {}", dir.join(name).display()))?;
    }
    mark(dir, BUILT_IN, "built-in")
}

/// Writes what comes in to `part`, and keeps it only when its size and its
/// checksum are the ones the app was built with.
fn receive(source: &mut dyn Read, pack: &Pack, part: &Path) -> Result<()> {
    let _ = std::fs::remove_file(part);
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(part)
        .with_context(|| format!("writing {}", part.display()))?;
    let mut sha = Sha256::new();
    let mut done = 0u64;
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = source.read(&mut buf).context("the download broke off")?;
        if n == 0 {
            break;
        }
        done += n as u64;
        // No more is written than the pack is long.
        if done > pack.bytes {
            bail!("what came down is larger than the pack");
        }
        sha.update(&buf[..n]);
        file.write_all(&buf[..n])?;
    }
    file.sync_all()?;
    let got: String = sha.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if done != pack.bytes || pack.sha256.len() != 64 || got != pack.sha256 {
        bail!("what came down is not the pack this version of the app knows");
    }
    Ok(())
}

/// Brings a pack down from the project's releases, or reads it from the
/// folder PUBLICUS_WALLPAPER_PACKS names, for a computer that is not online.
fn fetch(pack: &Pack, part: &Path) -> Result<()> {
    if let Some(folder) = std::env::var_os("PUBLICUS_WALLPAPER_PACKS") {
        let file = Path::new(&folder).join(&pack.file);
        let mut source = std::fs::File::open(&file).with_context(|| format!("opening {}", file.display()))?;
        return receive(&mut source, pack, part);
    }
    let url = format!("{}{}/{}", selfupdate::DOWNLOADS, packs().release, pack.file);
    let mut answer =
        selfupdate::agent(Some(PATIENCE)).get(&url).call().with_context(|| format!("downloading {}", pack.file))?;
    let mut body = answer.body_mut().with_config().limit(pack.bytes + 1).reader();
    receive(&mut body, pack, part)
}

/// Takes the sixteen pictures out of a pack: a plain tar that holds them and
/// nothing else. Each is written under another name first, so a picture the
/// desktop is showing is replaced in one step.
fn unpack(tar: &mut dyn Read, dir: &Path) -> Result<()> {
    let mut seen = Vec::new();
    let mut header = [0u8; 512];
    loop {
        tar.read_exact(&mut header).context("the pack ends too early")?;
        if header.iter().all(|&byte| byte == 0) {
            break;
        }
        let text = |field: &[u8]| -> String {
            let end = field.iter().position(|&byte| byte == 0).unwrap_or(field.len());
            String::from_utf8_lossy(&field[..end]).trim().to_string()
        };
        let name = text(&header[..100]);
        let kind = header[156];
        let known = files().any(|(file, _)| file == name);
        if !known || !(kind == b'0' || kind == 0) || seen.contains(&name) {
            bail!("the pack holds something that is not one of the wallpapers: {name:?}");
        }
        let size = u64::from_str_radix(&text(&header[124..136]), 8).context("the pack is not a tar")?;
        let part = dir.join(format!(".{name}.part"));
        let mut file = std::fs::File::create(&part).with_context(|| format!("writing {}", part.display()))?;
        seen.push(name.clone());
        let mut picture = (&mut *tar).take(size);
        let mut start = [0u8; 3];
        picture.read_exact(&mut start).context("the pack ends too early")?;
        if start != [0xFF, 0xD8, 0xFF] {
            bail!("{name} in the pack is not a JPEG picture");
        }
        file.write_all(&start)?;
        if std::io::copy(&mut picture, &mut file)? + 3 != size {
            bail!("the pack ends too early");
        }
        let padding = (512 - size % 512) % 512;
        std::io::copy(&mut (&mut *tar).take(padding), &mut std::io::sink())?;
    }
    if seen.len() != SCENES.len() * 2 {
        bail!("the pack holds {} of the {} wallpapers", seen.len(), SCENES.len() * 2);
    }
    for name in seen {
        std::fs::rename(dir.join(format!(".{name}.part")), dir.join(&name))?;
    }
    Ok(())
}

fn clear_parts(dir: &Path) {
    for (name, _) in files() {
        let _ = std::fs::remove_file(dir.join(format!(".{name}.part")));
    }
}

fn get_pack(ctx: &Ctx, pack: &Pack, dir: &Path) -> Result<()> {
    let cache = ctx.cache_dir();
    std::fs::create_dir_all(&cache).with_context(|| format!("creating {}", cache.display()))?;
    let part = cache.join(format!("{}.part", pack.file));
    let done = fetch(pack, &part)
        .and_then(|()| {
            let mut tar = std::io::BufReader::new(std::fs::File::open(&part)?);
            unpack(&mut tar, dir)
        })
        .and_then(|()| mark(dir, pack.height, &pack.sha256));
    let _ = std::fs::remove_file(&part);
    clear_parts(dir);
    done
}

/// Puts the pictures of the wanted height in the folder.
fn place(ctx: &Ctx, height: u32, dir: &Path) -> Result<()> {
    let label = size_label(height);
    let Some(pack) = packs().pack.iter().find(|pack| pack.height == height) else {
        write_built_in(dir)?;
        ctx.info(&format!("the {} wallpapers at {label} in {}", SCENES.len(), ctx.short(dir)));
        return Ok(());
    };
    if in_place(dir).is_some_and(|(_, from)| from == pack.sha256) {
        ctx.info(&format!("the wallpapers at {label} are already in {}", ctx.short(dir)));
        return Ok(());
    }
    ctx.info(&format!("getting the wallpapers at {label}, {} MB", pack.bytes.div_ceil(1_000_000)));
    match get_pack(ctx, pack, dir) {
        Ok(()) => ctx.info(&format!("the {} wallpapers at {label} in {}", SCENES.len(), ctx.short(dir))),
        Err(err) => {
            ctx.warn(&format!("could not get the wallpapers at {label}: {err:#}"));
            match in_place(dir) {
                Some((height, _)) => ctx.info(&format!("kept the ones at {} that were here", size_label(height))),
                None => {
                    write_built_in(dir)?;
                    ctx.info(&format!(
                        "put the app's own at {} in place; Install gets the larger ones another time",
                        size_label(BUILT_IN)
                    ));
                }
            }
        }
    }
    Ok(())
}

pub fn install(ctx: &Ctx, cfg: &Config) -> Result<()> {
    ctx.step("Setting the wallpaper");
    if !util::has("gsettings") || !desktop::has_key(SCHEMA, "picture-uri-dark") {
        ctx.info("this desktop has no day and night wallpaper setting, left alone");
        return Ok(());
    }
    let dir = dir(ctx);
    let height = wanted_height(cfg);
    if cfg.wallpaper.size == "auto" {
        match largest(&screens()) {
            Some((w, h)) => ctx.info(&format!("the largest screen is {w} × {h}")),
            None => ctx.info("could not find out how large the screen is"),
        }
    }
    if ctx.dry_run {
        ctx.info(&format!(
            "would put the {} wallpapers at {} in {}",
            SCENES.len(),
            size_label(height),
            ctx.short(&dir)
        ));
    } else {
        std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
        place(ctx, height, &dir)?;
        for name in EARLIER {
            if dir.join(name).is_file() {
                util::remove(&dir.join(name))?;
            }
        }
        let listing = listing(ctx);
        std::fs::create_dir_all(listing.parent().unwrap())?;
        std::fs::write(&listing, listing_text(ctx))?;
    }
    let chosen = scene(&cfg.wallpaper.scene);
    desktop::set(ctx, SCHEMA, "picture-uri", &format!("file://{}", dir.join(chosen.day.0).display()))?;
    desktop::set(ctx, SCHEMA, "picture-uri-dark", &format!("file://{}", dir.join(chosen.night.0).display()))?;
    desktop::set(ctx, SCHEMA, "picture-options", "zoom")?;
    Ok(())
}

/// What the desktop shows now, for the status: the scene and the height of
/// the pictures, when it is one of these.
pub fn showing(ctx: &Ctx) -> Option<(&'static Scene, u32)> {
    let dir = dir(ctx);
    let (height, _) = in_place(&dir)?;
    let set = desktop::get(SCHEMA, "picture-uri-dark")?;
    let scene = SCENES.iter().find(|scene| set == format!("file://{}", dir.join(scene.night.0).display()))?;
    Some((scene, height))
}

pub fn remove(ctx: &Ctx) -> Result<()> {
    let dir = dir(ctx);
    let mut gone = false;
    clear_parts(&dir);
    let paths = files()
        .map(|(name, _)| dir.join(name))
        .chain(EARLIER.map(|name| dir.join(name)))
        .chain([dir.join(MARK), listing(ctx)]);
    for path in paths {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_screen_gets_the_smallest_pictures_that_fill_it() {
        let heights = [1080, 1440, 2160, 2880, 4320];
        let pick = |screens: &[(u32, u32)]| height_for(fills(&largest(screens).unwrap()), &heights);
        assert_eq!(pick(&[(1920, 1080)]), 1080);
        assert_eq!(pick(&[(1366, 768)]), 1080);
        // 16:10 is as high as it is; an ultrawide screen is filled by its width.
        assert_eq!(pick(&[(2560, 1600)]), 2160);
        assert_eq!(pick(&[(3440, 1440)]), 2160);
        assert_eq!(pick(&[(2560, 1440)]), 1440);
        // The largest of the screens counts.
        assert_eq!(pick(&[(1920, 1200), (5120, 2880), (2560, 1080)]), 2880);
        assert_eq!(pick(&[(15360, 8640)]), 4320);
        assert_eq!(largest(&[]), None);
    }

    #[test]
    fn the_packs_are_written_down_whole() {
        let packs = packs();
        assert!(!packs.release.is_empty());
        let mut heights = Vec::new();
        for pack in &packs.pack {
            assert!(pack.height > BUILT_IN, "{} is not larger than the app's own", pack.file);
            assert!(SIZES.iter().any(|&(_, height)| height == pack.height), "{} has no name", pack.height);
            assert_eq!(pack.sha256.len(), 64);
            assert!(pack.bytes > 0 && pack.file.ends_with(".tar") && !pack.file.contains('/'));
            assert!(!heights.contains(&pack.height));
            heights.push(pack.height);
        }
        // The settings file knows the same sizes, and `auto`.
        let names: Vec<&str> = ["auto"].into_iter().chain(SIZES.map(|(name, _)| name)).collect();
        assert_eq!(names, crate::config::WALLPAPER_SIZES);
        let keys: Vec<&str> = SCENES.iter().map(|scene| scene.key).collect();
        assert_eq!(keys, crate::config::WALLPAPER_SCENES);
        // The scene a new install shows is one of them, and the file of
        // defaults that ships with the app names the same one.
        assert_eq!(scene("no such scene").key, crate::config::WALLPAPER_SCENE);
        let shipped = include_str!("../../publicus.toml");
        assert!(shipped.contains(&format!("scene = \"{}\"", crate::config::WALLPAPER_SCENE)));
    }

    /// One file as a tar holds it.
    fn entry(name: &str, kind: u8, content: &[u8]) -> Vec<u8> {
        let mut header = [0u8; 512];
        header[..name.len()].copy_from_slice(name.as_bytes());
        header[124..135].copy_from_slice(format!("{:011o}", content.len()).as_bytes());
        header[156] = kind;
        let mut out = header.to_vec();
        out.extend_from_slice(content);
        out.resize(out.len().div_ceil(512) * 512, 0);
        out
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("publicus-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_pack_is_unpacked_only_when_it_holds_the_wallpapers_and_nothing_else() {
        let picture = [0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3];
        let whole: Vec<u8> = files().flat_map(|(name, _)| entry(name, b'0', &picture)).chain([0u8; 1024]).collect();
        let dir = scratch("whole");
        unpack(&mut whole.as_slice(), &dir).unwrap();
        for (name, _) in files() {
            assert_eq!(std::fs::read(dir.join(name)).unwrap(), picture);
        }
        std::fs::remove_dir_all(&dir).unwrap();

        let refused = |tar: Vec<u8>, name: &str| {
            let dir = scratch(name);
            assert!(unpack(&mut tar.as_slice(), &dir).is_err(), "{name} was taken");
            // Nothing is put in place under a wallpaper's name.
            assert!(files().all(|(file, _)| !dir.join(file).exists()));
            std::fs::remove_dir_all(&dir).unwrap();
        };
        let first = files().next().unwrap().0;
        refused([entry(first, b'0', &picture), vec![0u8; 1024]].concat(), "one-of-sixteen");
        refused([entry("../../.bashrc", b'0', b"echo"), vec![0u8; 1024]].concat(), "path");
        refused([entry(first, b'2', b""), vec![0u8; 1024]].concat(), "link");
        refused([entry(first, b'0', b"not a picture"), vec![0u8; 1024]].concat(), "no-jpeg");
        refused(entry(first, b'0', &picture)[..600].to_vec(), "cut-off");
    }

    #[test]
    fn a_pack_is_taken_only_by_its_size_and_checksum() {
        let dir = scratch("receive");
        let part = dir.join("pack.part");
        let sum = |bytes: &[u8]| -> String { Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect() };
        let pack = |bytes: u64, sha256: String| Pack { height: 2160, file: "pack.tar".into(), bytes, sha256 };
        let content = b"twelve bytes";
        assert!(receive(&mut content.as_slice(), &pack(12, sum(content)), &part).is_ok());
        assert_eq!(std::fs::read(&part).unwrap(), content);
        assert!(receive(&mut content.as_slice(), &pack(12, sum(b"other bytes!")), &part).is_err());
        assert!(receive(&mut content.as_slice(), &pack(11, sum(content)), &part).is_err());
        assert!(receive(&mut content.as_slice(), &pack(13, sum(content)), &part).is_err());
        // What is longer than the pack is not written out.
        assert!(receive(&mut [7u8; 4096].as_slice(), &pack(12, sum(content)), &part).is_err());
        assert!(std::fs::metadata(&part).unwrap().len() <= 12);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

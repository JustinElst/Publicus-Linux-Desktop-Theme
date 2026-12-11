//! Updating the app itself. A release is an AppImage on the project's
//! GitHub releases page; this asks GitHub for the newest one, and when it is
//! newer than this build it downloads that AppImage, checks it, and puts it
//! in the place of the one that is running.
//!
//! Gear Lever and AppImageUpdate can do the same from outside: the AppImage
//! tells them where its releases are. Both ways leave the same file behind.
//!
//! What keeps it safe:
//! - Everything goes over HTTPS, with certificates checked against the
//!   roots built into the app; a redirect to plain HTTP is refused.
//! - Only an AppImage from this project's own release downloads is taken,
//!   under exactly the name a release gives it.
//! - GitHub states the SHA-256 of every release file. The download has to
//!   match it and the stated size; a release without a checksum is refused.
//! - Before it replaces anything, the new AppImage is started once to say
//!   its version. One that does not start here, or is another version than
//!   the release says, is thrown away and the running app stays.
//! - The swap is one rename: there is never half a file in the app's place.
//! - Nothing is downloaded until the user asks, and only a newer release
//!   is ever offered.
//!
//! - When the app is built with a signing key (`packaging/release-signing.pub`),
//!   it only takes a release whose checksum file is signed with that key:
//!   the file names the AppImage, version and all, and its SHA-256. A
//!   release that is not signed, or signed by another key, is refused.
//!
//! Without a signing key it rests on GitHub and the account that publishes
//! the releases. With one, a release also has to come from the release
//! workflow, which alone holds the secret half of the key.

use anyhow::{bail, Context, Result};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::Duration;

const LATEST: &str = "https://api.github.com/repos/JustinElst/Publicus-Linux-Desktop-Theme/releases/latest";
/// Where a release's files are downloaded from, and nowhere else.
pub const DOWNLOADS: &str = "https://github.com/JustinElst/Publicus-Linux-Desktop-Theme/releases/download/";
/// The public keys releases are signed with: none, or PEM blocks.
const SIGNING_KEYS: &str = include_str!("../../packaging/release-signing.pub");
/// A release's AppImage is named `Publicus_Theme-<version>-<arch>.AppImage`.
const PREFIX: &str = "Publicus_Theme-";

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    name: String,
    url: String,
    size: u64,
    sha256: String,
    /// The signed checksum file and its signature, when the release has them.
    signed: Option<(String, String)>,
}

impl Release {
    /// A made-up release, for looking at the window's offer of one.
    pub fn pretend(version: &str) -> Release {
        Release { version: version.into(), name: String::new(), url: String::new(), size: 0, sha256: String::new(), signed: None }
    }
}

/// The AppImage this app was started from, if it was started from one.
pub fn appimage() -> Option<PathBuf> {
    std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|file| file.is_file())
}

/// The version to compare with. PUBLICUS_PRETEND_VERSION is a developer
/// hook for trying an update without waiting for a release.
fn current() -> String {
    std::env::var("PUBLICUS_PRETEND_VERSION").unwrap_or_else(|_| crate::version().to_string())
}

/// `1.2.3` out of `v1.2.3` or `1.2.3+4.gabc1234`.
fn numbers(version: &str) -> Option<[u64; 3]> {
    let core = version.trim().trim_start_matches('v');
    let core = core.split(['+', '-']).next()?;
    let mut parts = core.split('.').map(|n| n.parse::<u64>().ok());
    let found = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(found)
}

/// A build made after a release counts as that release: it is offered the
/// next one, not the one it already has and more.
fn is_newer(candidate: &str, than: &str) -> bool {
    match (numbers(candidate), numbers(than)) {
        (Some(candidate), Some(than)) => candidate > than,
        _ => false,
    }
}

pub fn agent(whole_call: Option<Duration>) -> ureq::Agent {
    ureq::Agent::config_builder()
        .user_agent(format!("publicus-theme/{}", crate::version()))
        .https_only(true)
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_response(Some(Duration::from_secs(20)))
        .timeout_global(whole_call)
        .build()
        .into()
}

/// What GitHub's answer about the latest release says, for this kind of
/// computer.
fn parse(answer: &serde_json::Value, arch: &str) -> Result<Release> {
    let version = answer["tag_name"].as_str().context("the answer names no release")?.trim_start_matches('v');
    if numbers(version).is_none() {
        bail!("release {version} is not numbered like a version");
    }
    let wanted = format!("{PREFIX}{version}-{arch}.AppImage");
    let asset = answer["assets"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|asset| asset["name"].as_str() == Some(&wanted))
        .with_context(|| format!("release {version} has no AppImage for {arch}"))?;
    let url = asset["browser_download_url"].as_str().unwrap_or_default();
    if !url.starts_with(DOWNLOADS) {
        bail!("release {version} points somewhere else for its AppImage, so it is left alone");
    }
    let sha256 = asset["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).unwrap_or_default().to_lowercase();
    if sha256.len() != 64 || !sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
        bail!("release {version} states no checksum for its AppImage, so it is left alone");
    }
    let size = asset["size"].as_u64().filter(|n| *n > 0).context("the release states no size for its AppImage")?;
    let address = |name: String| {
        answer["assets"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|asset| asset["name"].as_str() == Some(&name))
            .and_then(|asset| asset["browser_download_url"].as_str())
            .filter(|url| url.starts_with(DOWNLOADS))
            .map(str::to_string)
    };
    let signed = address(format!("{wanted}.sha256")).zip(address(format!("{wanted}.sha256.sig")));
    Ok(Release { version: version.to_string(), name: wanted, url: url.to_string(), size, sha256, signed })
}

/// The Ed25519 public keys in `pem`: zero or more PEM blocks.
fn signing_keys(pem: &str) -> Vec<Vec<u8>> {
    // What stands before the 32 bytes of an Ed25519 key in a public key file.
    const HEAD: [u8; 12] = [0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00];
    let mut keys = Vec::new();
    for block in pem.split("-----BEGIN PUBLIC KEY-----").skip(1) {
        let body = block.split("-----END PUBLIC KEY-----").next().unwrap_or_default();
        if let Some(der) = base64(body) {
            if der.len() == 44 && der[..12] == HEAD {
                keys.push(der[12..].to_vec());
            }
        }
    }
    keys
}

/// Plain base64, as in a PEM file. White space is passed over.
fn base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let (mut bits, mut count) = (0u32, 0u32);
    for c in text.bytes().filter(|c| !c.is_ascii_whitespace() && *c != b'=') {
        let value = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        bits = (bits << 6) | value as u32;
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
        }
    }
    Some(out)
}

/// Whether `checksums`, a release's checksum file, is signed by one of
/// `keys` and is about this very AppImage: its name, which carries the
/// version, and its SHA-256.
fn signature_holds(keys: &[Vec<u8>], release: &Release, checksums: &[u8], signature: &[u8]) -> Result<()> {
    let signed = keys.iter().any(|key| {
        ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, key).verify(checksums, signature).is_ok()
    });
    if !signed {
        bail!("release {} is not signed with this app's key, so it is left alone", release.version);
    }
    if checksums != format!("{}  {}\n", release.sha256, release.name).as_bytes() {
        bail!("the signature of release {} is for another file, so it is left alone", release.version);
    }
    Ok(())
}

/// Checks the release's signature, when this app was built with a key.
fn check_signature(release: &Release) -> Result<()> {
    let keys = signing_keys(SIGNING_KEYS);
    if keys.is_empty() {
        return Ok(());
    }
    let Some((checksums, signature)) = &release.signed else {
        bail!("release {} is not signed, so it is left alone", release.version);
    };
    let small = |url: &str| -> Result<Vec<u8>> {
        let mut answer = agent(Some(Duration::from_secs(30))).get(url).call().context("fetching the release's signature")?;
        Ok(answer.body_mut().with_config().limit(4096).read_to_vec()?)
    };
    signature_holds(&keys, release, &small(checksums)?, &small(signature)?)
}

/// The newest release.
pub fn latest() -> Result<Release> {
    let mut answer = agent(Some(Duration::from_secs(15)))
        .get(LATEST)
        .header("Accept", "application/vnd.github+json")
        .call()
        .context("asking GitHub for the latest release")?;
    let answer: serde_json::Value = answer.body_mut().read_json().context("reading GitHub's answer")?;
    parse(&answer, std::env::consts::ARCH)
}

/// The newest release, when it is newer than this build.
pub fn newer() -> Result<Option<Release>> {
    let latest = latest()?;
    Ok(is_newer(&latest.version, &current()).then_some(latest))
}

/// Where the new AppImage goes. One that still has its download name takes
/// the new version's name; one that was given a name (by Gear Lever, or by
/// hand) keeps it, so that what starts it still finds it.
fn destination(running: &Path, release: &Release) -> PathBuf {
    let named_by_release = running
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.starts_with(PREFIX) && n.ends_with(".AppImage"));
    if named_by_release {
        running.with_file_name(&release.name)
    } else {
        running.to_path_buf()
    }
}

/// Whether `head`, the first bytes of a file, is how an AppImage starts.
fn looks_like_appimage(head: &[u8]) -> bool {
    head.len() >= 11 && &head[..4] == b"\x7fELF" && &head[8..11] == b"AI\x02"
}

/// Downloads `release` and puts it in the place of `running`. Returns the
/// file that is the app now. `progress` hears how far the download is,
/// from 0 to 1.
pub fn install(release: &Release, running: &Path, progress: &dyn Fn(f32)) -> Result<PathBuf> {
    let target = destination(running, release);
    let dir = target.parent().context("the AppImage is in no folder")?;
    let part = dir.join(format!(".{}.part", release.name));
    check_signature(release)?;
    let result = fetch(release, &part, progress).and_then(|()| {
        std::fs::set_permissions(&part, std::fs::Permissions::from_mode(0o700))?;
        try_out(&part, &release.version)?;
        let mode = std::fs::metadata(running).map(|m| m.permissions().mode()).unwrap_or(0o755);
        std::fs::set_permissions(&part, std::fs::Permissions::from_mode(mode | 0o111))?;
        // A file that is open cannot be written over, but it can be replaced.
        std::fs::rename(&part, &target).with_context(|| format!("replacing {}", target.display()))?;
        if target != running {
            let _ = std::fs::remove_file(running);
        }
        Ok(())
    });
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result.map(|()| target)
}

/// Starts the downloaded AppImage once to say its version: proof that it
/// runs on this computer and is the release it was offered as.
fn try_out(file: &Path, version: &str) -> Result<()> {
    let mut child = std::process::Command::new(file)
        .arg("--version")
        .env_remove("APPIMAGE")
        .env_remove("APPDIR")
        .env_remove("ARGV0")
        .env_remove("OWD")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .context("the new version does not start on this computer")?;
    let started = std::time::Instant::now();
    while child.try_wait()?.is_none() {
        if started.elapsed() > Duration::from_secs(30) {
            let _ = child.kill();
            let _ = child.wait();
            bail!("the new version did not answer when it was started");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let out = child.wait_with_output()?;
    let said = String::from_utf8_lossy(&out.stdout);
    if !out.status.success() || said.trim() != format!("publicus {version}") {
        bail!("the new version does not start as version {version} on this computer");
    }
    Ok(())
}

fn fetch(release: &Release, part: &Path, progress: &dyn Fn(f32)) -> Result<()> {
    if !release.url.starts_with(DOWNLOADS) || release.sha256.is_empty() {
        bail!("this is not a release that can be installed");
    }
    let mut answer = agent(None).get(&release.url).call().with_context(|| format!("downloading {}", release.name))?;
    let total = release.size;
    // No more is read than the release says there is.
    let mut body = answer.body_mut().with_config().limit(release.size + 1).reader();
    let _ = std::fs::remove_file(part);
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(part)
        .with_context(|| format!("writing next to the app, in {}", part.parent().unwrap_or(part).display()))?;
    let mut sha = Sha256::new();
    let mut head = Vec::new();
    let mut done = 0u64;
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = body.read(&mut buf).context("the download broke off")?;
        if n == 0 {
            break;
        }
        if head.len() < 11 {
            head.extend_from_slice(&buf[..n.min(11 - head.len())]);
        }
        sha.update(&buf[..n]);
        file.write_all(&buf[..n])?;
        done += n as u64;
        if total > 0 {
            progress((done as f32 / total as f32).min(1.0));
        }
    }
    file.sync_all()?;
    let got: String = sha.finalize().iter().map(|b| format!("{b:02x}")).collect();
    verify(release, done, &head, &got)
}

/// Whether what came down is the release's AppImage: its size, its start
/// and its checksum.
fn verify(release: &Release, bytes: u64, head: &[u8], sha256: &str) -> Result<()> {
    if bytes != release.size {
        bail!("the download is {bytes} bytes, the release says {}", release.size);
    }
    if !looks_like_appimage(head) {
        bail!("what came down is not an AppImage");
    }
    if release.sha256.len() != 64 || sha256 != release.sha256 {
        bail!("the download does not match the release's checksum");
    }
    Ok(())
}

/// Starts the app again from `file`, for the window to close after.
pub fn restart(file: &Path) -> Result<()> {
    std::process::Command::new(file)
        .spawn()
        .map(drop)
        .with_context(|| format!("starting {}", file.display()))
}

/// `publicus update` in the packaged app.
pub fn run_cli(check_only: bool) -> Result<()> {
    let Some(running) = appimage() else {
        bail!("this app does not run from an AppImage, so there is no file to update");
    };
    println!("==> Looking for a newer version (this is {})", current());
    let Some(release) = newer()? else {
        println!("    This is the newest version.");
        return Ok(());
    };
    if check_only {
        println!("    Version {} is out. Run `publicus update` to get it.", release.version);
        return Ok(());
    }
    println!("==> Downloading version {}", release.version);
    let file = install(&release, &running, &|_| {})?;
    println!("==> Updated to {}", release.version);
    println!("    {} is the new version. Run `install` with it to renew the theme.", file.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_build_after_a_release_is_offered_only_the_next_one() {
        assert!(is_newer("1.1.0", "1.0.0"));
        assert!(is_newer("v1.0.1", "1.0.0+6.g7568b7b.dirty"));
        assert!(is_newer("1.10.0", "1.9.3"));
        assert!(!is_newer("1.0.0", "1.0.0+6.g7568b7b"));
        assert!(!is_newer("1.0.0", "1.0.1"));
        assert!(!is_newer("nonsense", "1.0.0"));
    }

    fn answer(url: &str, digest: &str) -> serde_json::Value {
        serde_json::json!({"tag_name": "v1.1.0", "assets": [
            {"name": "Publicus_Theme-1.1.0-x86_64.AppImage.zsync", "browser_download_url": format!("{DOWNLOADS}v1.1.0/z"), "size": 9},
            {"name": "Publicus_Theme-1.1.0-aarch64.AppImage", "browser_download_url": format!("{DOWNLOADS}v1.1.0/arm"), "size": 8, "digest": digest},
            {"name": "Publicus_Theme-1.1.0-x86_64.AppImage", "browser_download_url": url, "size": 7, "digest": digest},
        ]})
    }

    #[test]
    fn picks_this_computers_appimage_out_of_a_release() {
        let sum = "AB".repeat(32);
        let url = format!("{DOWNLOADS}v1.1.0/Publicus_Theme-1.1.0-x86_64.AppImage");
        let release = parse(&answer(&url, &format!("sha256:{sum}")), "x86_64").unwrap();
        assert_eq!((release.version.as_str(), release.url.as_str(), release.size), ("1.1.0", url.as_str(), 7));
        assert_eq!(release.sha256, sum.to_lowercase());
        assert!(parse(&answer(&url, &format!("sha256:{sum}")), "riscv64").is_err());
    }

    #[test]
    fn refuses_a_release_it_cannot_check() {
        let sum = format!("sha256:{}", "ab".repeat(32));
        let url = format!("{DOWNLOADS}v1.1.0/Publicus_Theme-1.1.0-x86_64.AppImage");
        // No checksum, or one that is not a SHA-256.
        assert!(parse(&answer(&url, ""), "x86_64").is_err());
        assert!(parse(&answer(&url, "sha256:abcd"), "x86_64").is_err());
        assert!(parse(&answer(&url, "md5:d41d8cd98f00b204e9800998ecf8427e"), "x86_64").is_err());
        // A download from anywhere but this project's releases.
        assert!(parse(&answer("https://example.org/Publicus_Theme-1.1.0-x86_64.AppImage", &sum), "x86_64").is_err());
        assert!(parse(&answer("http://github.com/JustinElst/Publicus-Linux-Desktop-Theme/releases/download/v1.1.0/x", &sum), "x86_64").is_err());
        assert!(parse(&answer("https://github.com/someone-else/Publicus-Linux-Desktop-Theme/releases/download/v1.1.0/x", &sum), "x86_64").is_err());
        // A tag that is no version.
        let mut odd = answer(&url, &sum);
        odd["tag_name"] = "nightly".into();
        assert!(parse(&odd, "x86_64").is_err());
    }

    /// A key made for this test alone; its secret half was thrown away.
    const TEST_KEY: &str = "# a comment\n-----BEGIN PUBLIC KEY-----\nMCowBQYDK2VwAyEAq2/WOsLrVqSQ8qArmn/TyLKynHYhtTbKzbSQLQAPmY4=\n-----END PUBLIC KEY-----\n";
    const TEST_SIGNATURE: &str = "4699022ee8300394d89d20cb0556934f1c48e9542c2e51ee017b7c6a683b10e82975cd81a5946a6b3f535faeae22b31191d0d0b73dccd9ebc72d3745ce9f3f01";

    #[test]
    fn only_a_release_signed_with_the_apps_key_is_taken() {
        let keys = signing_keys(TEST_KEY);
        assert_eq!(keys.len(), 1);
        assert!(signing_keys("# no key yet\n").is_empty());
        assert!(signing_keys(SIGNING_KEYS).len() == SIGNING_KEYS.matches("BEGIN PUBLIC KEY").count());
        let signature: Vec<u8> =
            (0..64).map(|i| u8::from_str_radix(&TEST_SIGNATURE[i * 2..i * 2 + 2], 16).unwrap()).collect();
        let name = "Publicus_Theme-1.1.0-x86_64.AppImage";
        let release = Release { version: "1.1.0".into(), name: name.into(), url: String::new(), size: 7, sha256: "ab".repeat(32), signed: None };
        let checksums = format!("{}  {name}\n", "ab".repeat(32));
        assert!(signature_holds(&keys, &release, checksums.as_bytes(), &signature).is_ok());
        // Another file's checksum, though signed: an older release passed off as this one.
        let other = Release { sha256: "cd".repeat(32), ..release.clone() };
        assert!(signature_holds(&keys, &other, checksums.as_bytes(), &signature).is_err());
        let renamed = Release { name: "Publicus_Theme-1.2.0-x86_64.AppImage".into(), ..release.clone() };
        assert!(signature_holds(&keys, &renamed, checksums.as_bytes(), &signature).is_err());
        // A changed checksum file, a changed signature, another key, no key.
        let forged = format!("{}  {name}\n", "cd".repeat(32));
        assert!(signature_holds(&keys, &other, forged.as_bytes(), &signature).is_err());
        let mut bent = signature.clone();
        bent[0] ^= 1;
        assert!(signature_holds(&keys, &release, checksums.as_bytes(), &bent).is_err());
        assert!(signature_holds(&[vec![7u8; 32]], &release, checksums.as_bytes(), &signature).is_err());
        assert!(signature_holds(&[], &release, checksums.as_bytes(), &signature).is_err());
    }

    #[test]
    fn a_renamed_appimage_keeps_its_name() {
        let release = Release { version: "1.1.0".into(), name: "Publicus_Theme-1.1.0-x86_64.AppImage".into(), url: String::new(), size: 0, sha256: String::new(), signed: None };
        assert_eq!(
            destination(Path::new("/d/Publicus_Theme-1.0.0-x86_64.AppImage"), &release),
            Path::new("/d/Publicus_Theme-1.1.0-x86_64.AppImage")
        );
        assert_eq!(destination(Path::new("/a/publicus_theme.appimage"), &release), Path::new("/a/publicus_theme.appimage"));
    }

    #[test]
    fn only_the_releases_own_file_passes() {
        let sum = "ab".repeat(32);
        let release = Release { version: "1.1.0".into(), name: String::new(), url: String::new(), size: 7, sha256: sum.clone(), signed: None };
        let head = b"\x7fELF\x02\x01\x01\x00AI\x02\x00";
        assert!(verify(&release, 7, head, &sum).is_ok());
        assert!(verify(&release, 8, head, &sum).is_err());
        assert!(verify(&release, 7, b"<!DOCTYPE html>", &sum).is_err());
        assert!(verify(&release, 7, head, &"cd".repeat(32)).is_err());
        // A release without a checksum never passes, whatever came down.
        let unchecked = Release { sha256: String::new(), ..release };
        assert!(verify(&unchecked, 7, head, "").is_err());
    }
}

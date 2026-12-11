//! Works out the app's version from git, so that a build says exactly what
//! it was built from: `1.2.0` on a release, `1.2.0+3.gabc1234` three commits
//! after it, with `.dirty` when files were changed but not committed.
//! Without git (a source archive, a shallow clone in CI) it is the number in
//! `version.txt`, which release-please keeps.

use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf();
    let released = std::fs::read_to_string(root.join("version.txt")).unwrap_or_default().trim().to_string();
    let described = Command::new("git")
        .args(["describe", "--tags", "--match", "v[0-9]*", "--long", "--dirty", "--abbrev=7"])
        .current_dir(&root)
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string());
    let version = described.and_then(|d| from_git(&d, &released)).unwrap_or(released);
    println!("cargo:rustc-env=PUBLICUS_VERSION={version}");

    println!("cargo:rerun-if-changed={}", root.join("version.txt").display());
    // Build again when a commit, a tag or the staged files change. In a
    // git worktree HEAD and the index are not where the tags are.
    let git_path = |name: &str| {
        Command::new("git")
            .args(["rev-parse", "--path-format=absolute", "--git-path", name])
            .current_dir(&root)
            .output()
            .ok()
            .filter(|out| out.status.success())
            .map(|out| PathBuf::from(String::from_utf8_lossy(&out.stdout).trim()))
    };
    for name in ["HEAD", "index", "packed-refs", "refs/tags", "refs/heads"] {
        if let Some(path) = git_path(name).filter(|path| path.exists()) {
            println!("cargo:rerun-if-changed={}", path.display());
        }
    }
}

/// `v1.2.0-3-gabc1234-dirty` as a version. `released` is `version.txt`: on
/// the commit that prepares a release it is already ahead of the last tag,
/// and then it is the number to show.
fn from_git(described: &str, released: &str) -> Option<String> {
    let (rest, dirty) = match described.strip_suffix("-dirty") {
        Some(rest) => (rest, true),
        None => (described, false),
    };
    let (rest, hash) = rest.rsplit_once("-g")?;
    let (tag, commits) = rest.rsplit_once('-')?;
    let tag = tag.strip_prefix('v')?;
    let commits: u32 = commits.parse().ok()?;
    if !released.is_empty() && released != tag {
        // The commit of a release whose tag is not here (yet).
        return Some(released.to_string());
    }
    let base = tag;
    let mut extra = Vec::new();
    if commits > 0 {
        extra.push(format!("{commits}.g{hash}"));
    }
    if dirty {
        extra.push("dirty".to_string());
    }
    Some(if extra.is_empty() { base.to_string() } else { format!("{base}+{}", extra.join(".")) })
}

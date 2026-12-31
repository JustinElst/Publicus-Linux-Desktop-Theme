//! Small helpers for running commands and moving folders around.

use anyhow::{bail, Context, Result};
use std::path::Path;
use std::process::{Command, Stdio};

pub fn show(cmd: &Command) -> String {
    let mut s = cmd.get_program().to_string_lossy().into_owned();
    for a in cmd.get_args() {
        s.push(' ');
        s.push_str(&a.to_string_lossy());
    }
    s
}

/// Run a command to completion and return what it printed. On failure the
/// error carries the last lines of its output.
pub fn run(cmd: &mut Command) -> Result<String> {
    let out = cmd
        .stdin(Stdio::null())
        .output()
        .with_context(|| format!("could not start `{}`", show(cmd)))?;
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    if !out.status.success() {
        let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
        let tail = lines[lines.len().saturating_sub(20)..].join("\n");
        bail!("`{}` failed ({}):\n{}", show(cmd), out.status, tail);
    }
    Ok(text)
}

/// Output of a read-only command, or None when it is missing or fails.
pub fn query(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program).args(args).stdin(Stdio::null()).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

pub fn has(program: &str) -> bool {
    std::env::var_os("PATH")
        .map(|paths| std::env::split_paths(&paths).any(|dir| dir.join(program).is_file()))
        .unwrap_or(false)
}

/// Asks the desktop to open a web page in the person's browser. The helper
/// is left running: it ends by itself once the browser has the address.
pub fn open_in_browser(url: &str) -> Result<()> {
    open_with(&[("xdg-open", &[]), ("gio", &["open"])], url)
}

/// Starts the first of `openers` that this computer has, with `url` after
/// its own arguments.
fn open_with(openers: &[(&str, &[&str])], url: &str) -> Result<()> {
    // Only pages on the web: an opener would start a program for any other address.
    if !url.starts_with("https://") {
        bail!("not a web address: {url}");
    }
    for (program, args) in openers {
        let started = Command::new(program)
            .args(*args)
            .arg(url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        if let Ok(mut child) = started {
            // Wait for it out of the way, so it does not stay behind as a zombie.
            std::thread::spawn(move || {
                let _ = child.wait();
            });
            return Ok(());
        }
    }
    bail!("found no way to open a web page: neither xdg-open nor gio is installed")
}

/// Copy the contents of `from` into `to`, keeping symlinks as symlinks.
pub fn copy_tree(from: &Path, to: &Path) -> Result<()> {
    std::fs::create_dir_all(to).with_context(|| format!("creating {}", to.display()))?;
    let mut src = from.as_os_str().to_owned();
    src.push("/.");
    run(Command::new("cp").arg("-a").arg("--no-preserve=ownership").arg(src).arg(to))?;
    // The sources may be read-only (inside an AppImage they are); the copy is ours to change.
    run(Command::new("chmod").arg("-R").arg("u+w").arg(to))?;
    Ok(())
}

/// Delete a file, symlink or folder; fine if it is already gone.
pub fn remove(path: &Path) -> Result<()> {
    let Ok(meta) = path.symlink_metadata() else {
        return Ok(());
    };
    if meta.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    }
    .with_context(|| format!("removing {}", path.display()))
}

/// Move every folder inside `staging` into `dest`, replacing same-named ones.
/// Both must be on the same file system. Returns the folder names, sorted.
pub fn promote(staging: &Path, dest: &Path) -> Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in std::fs::read_dir(staging)? {
        let entry = entry?;
        let name = entry.file_name();
        let target = dest.join(&name);
        remove(&target)?;
        std::fs::rename(entry.path(), &target)
            .with_context(|| format!("moving {} into place", target.display()))?;
        names.push(name.to_string_lossy().into_owned());
    }
    names.sort();
    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_web_page_goes_to_the_first_opener_there_is() {
        let dir = std::env::temp_dir().join(format!("publicus-open-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (opener, said) = (dir.join("opener"), dir.join("said"));
        std::fs::write(&opener, format!("#!/bin/sh\necho \"$@\" > '{}'\n", said.display())).unwrap();
        run(Command::new("chmod").arg("+x").arg(&opener)).unwrap();

        let url = "https://example.org/page";
        let opener = opener.to_string_lossy().into_owned();
        open_with(&[("publicus-no-such-opener", &[]), (&opener, &["open"])], url).unwrap();
        // The opener runs on its own; give it a moment to write.
        let mut got = String::new();
        for _ in 0..100 {
            got = std::fs::read_to_string(&said).unwrap_or_default();
            if !got.is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(got.trim(), format!("open {url}"));
    }

    #[test]
    fn only_web_pages_are_opened() {
        assert!(open_with(&[("true", &[])], "file:///etc/passwd").is_err());
        assert!(open_with(&[("true", &[])], "http://example.org").is_err());
        assert!(open_with(&[("publicus-no-such-opener", &[])], "https://example.org").is_err());
    }
}

//! Clipboard copy through whichever tool is installed.

use std::io::Write;
use std::process::{Command, Stdio};

use anyhow::{Result, bail};

/// Copies `text` and returns the name of the tool that did it.
pub fn copy(text: &str) -> Result<&'static str> {
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
    let mut candidates: Vec<(&'static str, &[&str])> = Vec::new();
    if wayland {
        candidates.push(("wl-copy", &[]));
    }
    candidates.push(("xclip", &["-selection", "clipboard"]));
    candidates.push(("xsel", &["-b", "-i"]));

    for (tool, args) in candidates {
        let Ok(mut child) = Command::new(tool)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        else {
            continue;
        };
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(text.as_bytes());
        }
        if child.wait().is_ok_and(|s| s.success()) {
            return Ok(tool);
        }
    }
    bail!("no clipboard tool found (install xclip)")
}

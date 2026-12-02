//! API key and settings loading: `LINEAR_API_KEY` first, else `~/.config/lin/config.toml`.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use serde::Deserialize;

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub api_key: String,
    pub default_team: Option<String>,
}

#[derive(Deserialize, Default)]
struct FileConfig {
    api_key: Option<String>,
    default_team: Option<String>,
}

pub fn default_path() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config")
        });
    base.join("lin").join("config.toml")
}

/// Reads the config file if it exists. Refuses a file others can read, since it holds the key.
fn read_file(path: &Path) -> Result<FileConfig> {
    let meta = match fs::metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(FileConfig::default()),
        Err(e) => return Err(e).with_context(|| format!("cannot read {}", path.display())),
    };
    if meta.permissions().mode() & 0o077 != 0 {
        bail!(
            "{} is readable by other users; run: chmod 600 {}",
            path.display(),
            path.display()
        );
    }
    let text =
        fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
    // Never include the parser's message: it can quote the file's content, key included.
    toml::from_str(&text).map_err(|_| anyhow!("{} is not valid TOML", path.display()))
}

pub fn load(env_key: Option<String>, config_path: &Path) -> Result<Config> {
    let file = read_file(config_path)?;
    let api_key = env_key
        .filter(|k| !k.trim().is_empty())
        .or(file.api_key.filter(|k| !k.trim().is_empty()))
        .ok_or_else(|| {
            anyhow!(
                "no Linear API key: set LINEAR_API_KEY or api_key in {}",
                config_path.display()
            )
        })?;
    Ok(Config {
        api_key: api_key.trim().to_string(),
        default_team: file.default_team,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file_with(content: &str, mode: u32) -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        fs::write(&path, content).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
        (dir, path)
    }

    #[test]
    fn env_key_wins() {
        let (_d, p) = file_with("api_key = \"k2\"", 0o600);
        assert_eq!(load(Some("k1".into()), &p).unwrap().api_key, "k1");
    }

    #[test]
    fn file_key_used() {
        let (_d, p) = file_with("api_key = \"k2\"\ndefault_team = \"ENG\"\n", 0o600);
        let c = load(None, &p).unwrap();
        assert_eq!(c.api_key, "k2");
        assert_eq!(c.default_team.as_deref(), Some("ENG"));
    }

    #[test]
    fn world_readable_file_refused() {
        let (_d, p) = file_with("api_key = \"k2\"", 0o644);
        let msg = format!("{:#}", load(None, &p).unwrap_err());
        assert!(msg.contains("chmod 600"), "{msg}");
        assert!(!msg.contains("k2"), "{msg}");
    }

    #[test]
    fn missing_everywhere() {
        let dir = tempfile::tempdir().unwrap();
        let msg = format!(
            "{:#}",
            load(None, &dir.path().join("nope.toml")).unwrap_err()
        );
        assert!(msg.contains("LINEAR_API_KEY"), "{msg}");
    }

    #[test]
    fn empty_env_ignored() {
        let (_d, p) = file_with("api_key = \"k2\"", 0o600);
        assert_eq!(load(Some(String::new()), &p).unwrap().api_key, "k2");
    }
}

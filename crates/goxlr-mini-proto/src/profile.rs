//! Declarative TOML configuration profile (`~/.config/goxlr-mini/profile.toml`).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::lighting::MiniColourScheme;
use crate::mic::MicParams;
use crate::mixer::{ChannelId, FaderId, RoutingMatrix, Submix};
use crate::soft_pickup::SyncMode;

#[derive(Debug, Error)]
pub enum ProfileError {
    #[error("failed to read profile {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("failed to parse TOML profile: {0}")]
    TomlDecode(#[from] toml::de::Error),
    #[error("failed to encode TOML profile: {0}")]
    TomlEncode(#[from] toml::ser::Error),
}

/// Complete GoXLR Mini declarative profile synced across daemon, CLI, GPUI, and Mímir.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MiniProfile {
    pub schema_version: u32,
    pub sync_mode: SyncMode,
    pub faders: [ChannelId; 4],
    pub volumes: [u8; 11],
    pub mutes: [bool; 11],
    pub routing: RoutingMatrix,
    pub submixes: [Submix; 8],
    pub monitored_mix: Submix,
    pub mic: MicParams,
    pub colours: MiniColourScheme,
}

impl Default for MiniProfile {
    fn default() -> Self {
        Self {
            schema_version: 1,
            sync_mode: SyncMode::SoftPickup,
            faders: [
                ChannelId::Mic,
                ChannelId::System,
                ChannelId::Game,
                ChannelId::Chat,
            ],
            volumes: [200, 180, 180, 200, 200, 200, 180, 180, 220, 128, 200],
            mutes: [false; 11],
            routing: RoutingMatrix::default(),
            submixes: [Submix::MixA; 8],
            monitored_mix: Submix::MixA,
            mic: MicParams::default(),
            colours: MiniColourScheme::default(),
        }
    }
}

impl MiniProfile {
    pub fn load_or_default(path: &Path) -> Result<Self, ProfileError> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let text = std::fs::read_to_string(path).map_err(|source| ProfileError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        Ok(toml::from_str(&text)?)
    }

    pub fn save_to_file(&self, path: &Path) -> Result<(), ProfileError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|source| ProfileError::Io {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        let text = toml::to_string_pretty(self)?;
        std::fs::write(path, text).map_err(|source| ProfileError::Io {
            path: path.to_path_buf(),
            source,
        })
    }

    #[must_use]
    pub const fn fader_channel(&self, fader: FaderId) -> ChannelId {
        self.faders[fader.index()]
    }

    #[must_use]
    pub const fn channel_volume(&self, ch: ChannelId) -> u8 {
        self.volumes[ch.wire_id() as usize]
    }

    pub fn set_channel_volume(&mut self, ch: ChannelId, volume: u8) {
        self.volumes[ch.wire_id() as usize] = volume;
    }

    #[must_use]
    pub const fn channel_muted(&self, ch: ChannelId) -> bool {
        self.mutes[ch.wire_id() as usize]
    }

    pub fn set_channel_muted(&mut self, ch: ChannelId, muted: bool) {
        self.mutes[ch.wire_id() as usize] = muted;
    }
}

/// Resolves standard `$XDG_CONFIG_HOME/goxlr-mini/profile.toml` path.
#[must_use]
pub fn default_profile_path() -> PathBuf {
    default_config_dir().join("profile.toml")
}

/// Resolves standard `$XDG_CONFIG_HOME/goxlr-mini/presets` directory path.
#[must_use]
pub fn default_presets_dir() -> PathBuf {
    default_config_dir().join("presets")
}

fn default_config_dir() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME")
        && !xdg.is_empty()
    {
        return PathBuf::from(xdg).join("goxlr-mini");
    }
    if let Ok(home) = std::env::var("HOME")
        && !home.is_empty()
    {
        return PathBuf::from(home).join(".config/goxlr-mini");
    }
    PathBuf::from(".")
}

/// Resolves either an explicit `.toml` path or a bare preset name under `default_presets_dir()`.
#[must_use]
pub fn resolve_preset_path(name_or_path: &str) -> PathBuf {
    if name_or_path.contains('/') || name_or_path.ends_with(".toml") {
        PathBuf::from(name_or_path)
    } else {
        default_presets_dir().join(format!("{name_or_path}.toml"))
    }
}

/// Lists sorted `.toml` preset stems inside `dir`, returning empty if missing or unreadable.
#[must_use]
pub fn list_preset_names(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) == Some("toml") {
                path.file_stem()
                    .and_then(|s| s.to_str())
                    .map(ToOwned::to_owned)
            } else {
                None
            }
        })
        .collect();
    names.sort();
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_default_toml_profile() {
        let profile = MiniProfile::default();
        let encoded = toml::to_string_pretty(&profile).expect("encode toml");
        let decoded: MiniProfile = toml::from_str(&encoded).expect("decode toml");
        assert_eq!(profile, decoded);
    }

    #[test]
    fn resolves_and_lists_presets_safely() {
        assert_eq!(
            resolve_preset_path("/tmp/custom/test.toml"),
            PathBuf::from("/tmp/custom/test.toml")
        );
        assert_eq!(
            resolve_preset_path("local.toml"),
            PathBuf::from("local.toml")
        );
        assert_eq!(
            resolve_preset_path("jam-discord"),
            default_presets_dir().join("jam-discord.toml")
        );

        let missing = std::env::temp_dir().join("goxlr-missing-presets-test");
        let _ = std::fs::remove_dir_all(&missing);
        assert!(list_preset_names(&missing).is_empty());

        let tmp = std::env::temp_dir().join(format!("goxlr-presets-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).expect("create preset dir");
        std::fs::write(tmp.join("studio-record.toml"), "").expect("write preset");
        std::fs::write(tmp.join("everyday-discord.toml"), "").expect("write preset");
        std::fs::write(tmp.join("notes.txt"), "").expect("write notes");
        assert_eq!(
            list_preset_names(&tmp),
            vec![
                String::from("everyday-discord"),
                String::from("studio-record")
            ]
        );
        let _ = std::fs::remove_dir_all(&tmp);
    }
}

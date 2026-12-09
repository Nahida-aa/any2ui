//! provider 目录的持久化。配置很小，直接用 std::fs 同步读写，
//! 通过「同目录临时文件 + rename」保证写入原子性。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use any2ui_contracts::{ProviderConfig, ProviderId};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ProviderCatalog {
    #[serde(default)]
    pub providers: BTreeMap<ProviderId, ProviderConfig>,
}

impl ProviderCatalog {
    pub fn insert(&mut self, id: ProviderId, config: ProviderConfig) {
        self.providers.insert(id, config);
    }

    pub fn remove(&mut self, id: &str) -> Option<ProviderConfig> {
        self.providers.remove(id)
    }
}

#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("无法确定配置目录")]
    NoConfigDir,
    #[error("读取配置 {path}: {source}")]
    Read {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("解析配置 {path}: {source}")]
    Parse {
        path: PathBuf,
        source: serde_json::Error,
    },
    #[error("写入配置 {path}: {source}")]
    Write {
        path: PathBuf,
        source: std::io::Error,
    },
}

#[derive(Clone, Debug)]
pub struct Store {
    path: PathBuf,
}

impl Store {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// `$XDG_CONFIG_HOME/any2ui/providers.json`（可用 ANY2UI_HOME 覆盖）。
    pub fn default_path() -> Result<PathBuf, StorageError> {
        if let Ok(home) = std::env::var("ANY2UI_HOME") {
            if !home.trim().is_empty() {
                return Ok(PathBuf::from(home).join("providers.json"));
            }
        }
        let base = dirs::config_dir().ok_or(StorageError::NoConfigDir)?;
        Ok(base.join("any2ui").join("providers.json"))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn load(&self) -> Result<ProviderCatalog, StorageError> {
        if !self.path.exists() {
            return Ok(ProviderCatalog::default());
        }
        let text = std::fs::read_to_string(&self.path).map_err(|source| StorageError::Read {
            path: self.path.clone(),
            source,
        })?;
        serde_json::from_str(&text).map_err(|source| StorageError::Parse {
            path: self.path.clone(),
            source,
        })
    }

    pub fn save(&self, catalog: &ProviderCatalog) -> Result<(), StorageError> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent).map_err(|source| StorageError::Write {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        let text = serde_json::to_string_pretty(catalog).map_err(|source| StorageError::Parse {
            path: self.path.clone(),
            source,
        })?;

        let tmp = self.path.with_extension("json.tmp");
        std::fs::write(&tmp, text).map_err(|source| StorageError::Write {
            path: tmp.clone(),
            source,
        })?;
        restrict_private(&tmp);
        std::fs::rename(&tmp, &self.path).map_err(|source| StorageError::Write {
            path: self.path.clone(),
            source,
        })?;
        Ok(())
    }
}

#[cfg(unix)]
fn restrict_private(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
}

#[cfg(not(unix))]
fn restrict_private(_path: &Path) {}

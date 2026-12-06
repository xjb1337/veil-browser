use std::fs;
use std::path::{Path, PathBuf};

use uuid::Uuid;
use veil_core::{Result, VeilError};

#[derive(Debug, Clone)]
pub struct ProfilePaths {
    pub root: PathBuf,
    pub user_data_dir: PathBuf,
    pub runtime_ext_dir: PathBuf,
    pub native_patch_config: PathBuf,
}

#[derive(Debug, Clone)]
pub struct ProfileDirManager {
    profiles_root: PathBuf,
}

impl ProfileDirManager {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            profiles_root: data_dir.join("profiles"),
        }
    }

    pub fn profiles_root(&self) -> &Path {
        &self.profiles_root
    }

    /// Resolve and ensure the isolated directories for a profile UUID exist on disk.
    pub fn ensure_profile_dirs(&self, profile_id: Uuid) -> Result<ProfilePaths> {
        let root = self.profiles_root.join(profile_id.to_string());
        let user_data_dir = root.join("user_data");
        let runtime_ext_dir = root.join("runtime_ext");
        let native_patch_config = root.join("veil_config.json");

        fs::create_dir_all(&user_data_dir)?;
        fs::create_dir_all(&runtime_ext_dir)?;

        Ok(ProfilePaths {
            root,
            user_data_dir,
            runtime_ext_dir,
            native_patch_config,
        })
    }

    /// Safely delete the isolated directory belonging to `profile_id`.
    pub fn remove_profile_dir(&self, profile_id: Uuid) -> Result<()> {
        let target = self.profiles_root.join(profile_id.to_string());
        if target.parent() != Some(self.profiles_root.as_path()) {
            return Err(VeilError::Validation("invalid profile directory path".to_string()));
        }
        if target.exists() {
            fs::remove_dir_all(&target)?;
        }
        Ok(())
    }
}

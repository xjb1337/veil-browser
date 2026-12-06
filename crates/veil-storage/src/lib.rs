pub mod db;
pub mod profile_dir;

pub use db::Storage;
pub use profile_dir::{ProfileDirManager, ProfilePaths};

use std::path::PathBuf;

/// Resolve the default application data directory, overridable via `VEIL_DATA_DIR`.
pub fn default_data_dir() -> PathBuf {
    if let Ok(custom) = std::env::var("VEIL_DATA_DIR") {
        if !custom.trim().is_empty() {
            return PathBuf::from(custom);
        }
    }

    if let Some(proj) = directories::ProjectDirs::from("io", "veil", "veil-browser") {
        return proj.data_local_dir().to_path_buf();
    }

    PathBuf::from("./data")
}

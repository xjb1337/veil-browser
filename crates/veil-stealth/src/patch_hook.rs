use std::fs;
use std::path::{Path, PathBuf};

use veil_core::{FingerprintConfig, Result, VeilError};

/// Export full `FingerprintConfig` JSON for future C++ `PatchedChromium` binaries (`--veil-fingerprint-config`).
pub fn write_native_patch_config(path: &Path, fp: &FingerprintConfig) -> Result<PathBuf> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let payload = serde_json::to_string_pretty(fp)
        .map_err(|e| VeilError::Internal(format!("serialize native patch config failed: {e}")))?;
    fs::write(path, payload)?;
    Ok(path.to_path_buf())
}

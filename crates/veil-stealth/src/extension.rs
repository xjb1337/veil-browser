use std::fs;
use std::path::{Path, PathBuf};

use veil_core::{FingerprintConfig, Result};

use crate::script::build_stealth_script;

/// Generate a Manifest V3 extension directory running `inject.js` in the `MAIN` world at `document_start`.
pub fn write_stealth_extension(ext_dir: &Path, fp: &FingerprintConfig) -> Result<PathBuf> {
    fs::create_dir_all(ext_dir)?;

    let manifest = serde_json::json!({
        "manifest_version": 3,
        "name": "Veil Runtime Guard",
        "version": "1.0.0",
        "content_scripts": [
            {
                "matches": ["<all_urls>"],
                "js": ["inject.js"],
                "run_at": "document_start",
                "world": "MAIN",
                "all_frames": true,
                "match_about_blank": true
            }
        ]
    });

    let manifest_path = ext_dir.join("manifest.json");
    let inject_path = ext_dir.join("inject.js");

    fs::write(&manifest_path, serde_json::to_string_pretty(&manifest).unwrap())?;
    fs::write(&inject_path, build_stealth_script(fp))?;

    Ok(ext_dir.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;
    use veil_core::{FingerprintGenerator, OsType};

    #[test]
    fn writes_valid_mv3_main_world_extension() {
        let dir = std::env::temp_dir().join("veil_ext_test");
        let _ = fs::remove_dir_all(&dir);
        let fp = FingerprintGenerator::generate(9001, OsType::MacOS, 158);
        write_stealth_extension(&dir, &fp).expect("write ext");

        let manifest: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(dir.join("manifest.json")).unwrap()).unwrap();
        assert_eq!(manifest["manifest_version"], 3);
        assert_eq!(manifest["content_scripts"][0]["world"], "MAIN");
        assert_eq!(manifest["content_scripts"][0]["run_at"], "document_start");
        assert!(dir.join("inject.js").exists());

        let _ = fs::remove_dir_all(&dir);
    }
}

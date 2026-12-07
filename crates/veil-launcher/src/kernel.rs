use std::path::{Path, PathBuf};
use std::process::Command;

use chrono::Utc;
use uuid::Uuid;
use veil_core::{KernelEntry, KernelKind};

/// Infer kernel kind from executable filename / path.
pub fn infer_kernel_kind(path: &Path) -> KernelKind {
    let lower = path.to_string_lossy().to_ascii_lowercase();
    if lower.contains("veil") || lower.contains("patched") {
        KernelKind::PatchedChromium
    } else if lower.contains("ungoogled") || lower.contains("chrome-for-testing") || lower.contains("chromium") {
        KernelKind::ChromiumForTesting
    } else {
        KernelKind::StandardChrome
    }
}

/// Fast filesystem-only Chrome/Edge version detection from sibling `.manifest` files or versioned subdirectories.
fn parse_four_part_version(raw: &str) -> Option<(u32, u32, u32, u32)> {
    let mut parts = raw.split('.');
    let a = parts.next()?.parse::<u32>().ok()?;
    let b = parts.next()?.parse::<u32>().ok()?;
    let c = parts.next()?.parse::<u32>().ok()?;
    let d = parts.next()?.parse::<u32>().ok()?;
    if parts.next().is_some() || a == 0 {
        return None;
    }
    Some((a, b, c, d))
}

fn probe_version_from_sibling_entries(path: &Path) -> Option<String> {
    let parent = path.parent()?;
    let entries = std::fs::read_dir(parent).ok()?;
    let mut best: Option<((u32, u32, u32, u32), String)> = None;

    for entry in entries.flatten() {
        let fname = entry.file_name();
        let name = fname.to_string_lossy();
        let candidate = name.strip_suffix(".manifest").unwrap_or(&name);
        if let Some(parsed) = parse_four_part_version(candidate) {
            let replace = best.as_ref().map(|(cur, _)| parsed > *cur).unwrap_or(true);
            if replace {
                best = Some((parsed, candidate.to_string()));
            }
        }
    }

    best.map(|(_, s)| s)
}

/// Probe Chromium/Chrome executable version string (best-effort).
pub fn probe_binary_version(path: &Path) -> String {
    if let Some(ver) = probe_version_from_sibling_entries(path) {
        return ver;
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let escaped = path.to_string_lossy().replace('\'', "''");
        let cmd = format!("(Get-Item -LiteralPath '{escaped}').VersionInfo.ProductVersion");
        if let Ok(output) = Command::new("powershell")
            .args(["-NoProfile", "-Command", &cmd])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        {
            if output.status.success() {
                let ver = String::from_utf8_lossy(&output.stdout).trim().to_string();
                if !ver.is_empty() {
                    return ver;
                }
            }
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        if let Ok(output) = Command::new(path).arg("--version").output() {
            if output.status.success() {
                let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
                if let Some(ver) = text.split_whitespace().last() {
                    return ver.to_string();
                }
            }
        }
    }

    "136.0.0.0".to_string()
}

pub fn parse_major_version(version: &str) -> u32 {
    version
        .split('.')
        .next()
        .and_then(|s| s.parse::<u32>().ok())
        .filter(|&v| v > 0)
        .unwrap_or(136)
}

/// Scan standard system locations for Chrome / Chromium / Edge binaries.
pub fn discover_system_kernels() -> Vec<KernelEntry> {
    let mut candidates: Vec<(&str, PathBuf, KernelKind)> = Vec::new();

    #[cfg(target_os = "windows")]
    {
        let local_app_data = std::env::var("LOCALAPPDATA").unwrap_or_default();
        let program_files = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".to_string());
        let program_files_x86 =
            std::env::var("ProgramFiles(x86)").unwrap_or_else(|_| r"C:\Program Files (x86)".to_string());

        let win_paths: Vec<(&str, PathBuf, KernelKind)> = vec![
            (
                "Google Chrome",
                PathBuf::from(&program_files).join(r"Google\Chrome\Application\chrome.exe"),
                KernelKind::StandardChrome,
            ),
            (
                "Google Chrome (x86)",
                PathBuf::from(&program_files_x86).join(r"Google\Chrome\Application\chrome.exe"),
                KernelKind::StandardChrome,
            ),
            (
                "Google Chrome (User)",
                PathBuf::from(&local_app_data).join(r"Google\Chrome\Application\chrome.exe"),
                KernelKind::StandardChrome,
            ),
            (
                "Chromium",
                PathBuf::from(&local_app_data).join(r"Chromium\Application\chrome.exe"),
                KernelKind::ChromiumForTesting,
            ),
            (
                "Ungoogled Chromium",
                PathBuf::from(&program_files).join(r"Ungoogled Chromium\chrome.exe"),
                KernelKind::ChromiumForTesting,
            ),
            (
                "Microsoft Edge",
                PathBuf::from(&program_files_x86).join(r"Microsoft\Edge\Application\msedge.exe"),
                KernelKind::StandardChrome,
            ),
        ];
        candidates.extend(win_paths);
    }

    #[cfg(target_os = "macos")]
    {
        candidates.extend(vec![
            (
                "Google Chrome",
                PathBuf::from("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"),
                KernelKind::StandardChrome,
            ),
            (
                "Chromium",
                PathBuf::from("/Applications/Chromium.app/Contents/MacOS/Chromium"),
                KernelKind::ChromiumForTesting,
            ),
        ]);
    }

    #[cfg(target_os = "linux")]
    {
        candidates.extend(vec![
            (
                "Google Chrome",
                PathBuf::from("/usr/bin/google-chrome"),
                KernelKind::StandardChrome,
            ),
            (
                "Chromium",
                PathBuf::from("/usr/bin/chromium"),
                KernelKind::ChromiumForTesting,
            ),
            (
                "Chromium Browser",
                PathBuf::from("/usr/bin/chromium-browser"),
                KernelKind::ChromiumForTesting,
            ),
        ]);
    }

    let mut found = Vec::new();
    let mut seen_paths = std::collections::HashSet::new();

    for (name, path, kind) in candidates {
        if path.exists() {
            let norm = path.to_string_lossy().to_string();
            if seen_paths.insert(norm.clone()) {
                let version = probe_binary_version(&path);
                let is_default = found.is_empty();
                found.push(KernelEntry {
                    id: Uuid::new_v4().to_string(),
                    name: name.to_string(),
                    executable_path: norm,
                    version,
                    kind,
                    is_default,
                    created_at: Utc::now(),
                });
            }
        }
    }

    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probes_highest_sibling_version_without_subprocess() {
        let dir = std::env::temp_dir().join(format!("veil-kernel-ver-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("134.0.6998.89.manifest"), b"").unwrap();
        std::fs::create_dir_all(dir.join("158.0.8127.108")).unwrap();
        std::fs::create_dir_all(dir.join("not-a-version")).unwrap();

        let exe = dir.join("chrome.exe");
        std::fs::write(&exe, b"").unwrap();

        assert_eq!(
            probe_version_from_sibling_entries(&exe).as_deref(),
            Some("158.0.8127.108")
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}

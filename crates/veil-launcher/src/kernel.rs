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

/// Probe Chromium/Chrome executable version string (best-effort).
pub fn probe_binary_version(path: &Path) -> String {
    #[cfg(target_os = "windows")]
    {
        let escaped = path.to_string_lossy().replace('\'', "''");
        let cmd = format!("(Get-Item -LiteralPath '{escaped}').VersionInfo.ProductVersion");
        if let Ok(output) = Command::new("powershell")
            .args(["-NoProfile", "-Command", &cmd])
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

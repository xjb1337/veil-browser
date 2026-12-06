use rand::seq::SliceRandom;
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OsType {
    Windows,
    MacOS,
    Linux,
}

impl Default for OsType {
    fn default() -> Self {
        Self::Windows
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WebRtcMode {
    Disabled,
    Altered,
    Real,
}

impl Default for WebRtcMode {
    fn default() -> Self {
        Self::Disabled
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoiseMode {
    Noise,
    Off,
}

impl Default for NoiseMode {
    fn default() -> Self {
        Self::Noise
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StealthMode {
    Native,
    Spoofed,
}

impl Default for StealthMode {
    fn default() -> Self {
        Self::Native
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GeoLocation {
    pub latitude: f64,
    pub longitude: f64,
    pub accuracy: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FingerprintConfig {
    pub seed: u64,
    pub os: OsType,
    pub os_version: String,
    pub browser_version: String,
    pub user_agent: String,
    pub platform: String,
    pub languages: Vec<String>,
    pub timezone: String,
    pub geolocation: Option<GeoLocation>,
    pub screen_width: u32,
    pub screen_height: u32,
    pub device_scale_factor: f64,
    pub hardware_concurrency: u8,
    pub device_memory: u8,
    pub webgl_vendor: String,
    pub webgl_renderer: String,
    pub canvas_mode: NoiseMode,
    pub audio_mode: NoiseMode,
    pub client_rects_mode: NoiseMode,
    pub webrtc_mode: WebRtcMode,
    #[serde(default)]
    pub stealth_mode: StealthMode,
    pub fonts: Vec<String>,
}

struct GpuSpec {
    vendor: &'static str,
    renderer: &'static str,
}

const WIN_GPUS: &[GpuSpec] = &[
    GpuSpec {
        vendor: "Google Inc. (NVIDIA)",
        renderer: "ANGLE (NVIDIA, NVIDIA GeForce RTX 3060 (0x00002504) Direct3D11 vs_5_0 ps_5_0, D3D11)",
    },
    GpuSpec {
        vendor: "Google Inc. (NVIDIA)",
        renderer: "ANGLE (NVIDIA, NVIDIA GeForce RTX 4070 (0x00002786) Direct3D11 vs_5_0 ps_5_0, D3D11)",
    },
    GpuSpec {
        vendor: "Google Inc. (Intel)",
        renderer: "ANGLE (Intel, Intel(R) UHD Graphics 770 (0x00004680) Direct3D11 vs_5_0 ps_5_0, D3D11)",
    },
    GpuSpec {
        vendor: "Google Inc. (AMD)",
        renderer: "ANGLE (AMD, AMD Radeon RX 6700 XT (0x000073DF) Direct3D11 vs_5_0 ps_5_0, D3D11)",
    },
];

const MAC_GPUS: &[GpuSpec] = &[
    GpuSpec {
        vendor: "Google Inc. (Apple)",
        renderer: "ANGLE (Apple, ANGLE Metal Renderer: Apple M1 Pro, Unspecified Version)",
    },
    GpuSpec {
        vendor: "Google Inc. (Apple)",
        renderer: "ANGLE (Apple, ANGLE Metal Renderer: Apple M2, Unspecified Version)",
    },
    GpuSpec {
        vendor: "Google Inc. (Apple)",
        renderer: "ANGLE (Apple, ANGLE Metal Renderer: Apple M3 Pro, Unspecified Version)",
    },
];

const LINUX_GPUS: &[GpuSpec] = &[
    GpuSpec {
        vendor: "Google Inc. (Intel)",
        renderer: "ANGLE (Intel, Mesa Intel(R) Iris(R) Xe Graphics (ADL GT2), OpenGL 4.6)",
    },
    GpuSpec {
        vendor: "Google Inc. (AMD)",
        renderer: "ANGLE (AMD, AMD Radeon RX 6600 (radeonsi, navi23, LLVM 16.0.6, DRM 3.54, 6.5.0), OpenGL 4.6)",
    },
    GpuSpec {
        vendor: "Google Inc. (NVIDIA)",
        renderer: "ANGLE (NVIDIA Corporation, NVIDIA GeForce RTX 3070/PCIe/SSE2, OpenGL 4.6.0)",
    },
];

const RESOLUTIONS: &[(u32, u32)] = &[
    (1920, 1080),
    (2560, 1440),
    (1680, 1050),
    (1536, 864),
    (1440, 900),
    (1366, 768),
];

const MAC_RESOLUTIONS: &[(u32, u32)] = &[
    (1440, 900),
    (1512, 982),
    (1728, 1117),
    (1920, 1080),
    (2560, 1440),
];

const WIN_FONTS: &[&str] = &[
    "Arial",
    "Bahnschrift",
    "Calibri",
    "Cambria",
    "Candara",
    "Comic Sans MS",
    "Consolas",
    "Constantia",
    "Corbel",
    "Courier New",
    "Georgia",
    "Impact",
    "Lucida Console",
    "Sans Serif Collection",
    "Segoe Fluent Icons",
    "Segoe UI",
    "Segoe UI Emoji",
    "Segoe UI Historic",
    "Segoe UI Symbol",
    "Segoe UI Variable",
    "Tahoma",
    "Times New Roman",
    "Trebuchet MS",
    "Verdana",
];

const MAC_FONTS: &[&str] = &[
    "American Typewriter",
    "Arial",
    "Avenir",
    "Courier New",
    "Geneva",
    "Georgia",
    "Helvetica",
    "Helvetica Neue",
    "Menlo",
    "Monaco",
    "SF Pro Display",
    "Times New Roman",
];

const LINUX_FONTS: &[&str] = &[
    "Cantarell",
    "DejaVu Sans",
    "DejaVu Sans Mono",
    "DejaVu Serif",
    "Droid Sans",
    "FreeSans",
    "Liberation Mono",
    "Liberation Sans",
    "Noto Sans",
    "Ubuntu",
];

/// Return clean OS-consistent fonts without leaking CJK fonts unless target language is Chinese.
pub fn default_fonts_for(os: OsType, primary_lang: &str) -> Vec<String> {
    let mut base: Vec<String> = match os {
        OsType::Windows => WIN_FONTS.iter().map(|s| (*s).to_string()).collect(),
        OsType::MacOS => MAC_FONTS.iter().map(|s| (*s).to_string()).collect(),
        OsType::Linux => LINUX_FONTS.iter().map(|s| (*s).to_string()).collect(),
    };
    if primary_lang.to_ascii_lowercase().starts_with("zh") {
        match os {
            OsType::Windows => {
                base.push("Microsoft YaHei".to_string());
                base.push("SimSun".to_string());
            }
            OsType::MacOS => {
                base.push("PingFang SC".to_string());
            }
            OsType::Linux => {
                base.push("Noto Sans CJK SC".to_string());
            }
        }
    }
    base
}

/// Detect the host Windows Client Hints `platformVersion` string (cached once per process).
pub fn detect_host_windows_platform_version() -> &'static str {
    use std::sync::OnceLock;
    static CACHED: OnceLock<&'static str> = OnceLock::new();
    CACHED.get_or_init(|| {
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            if let Ok(output) = std::process::Command::new("reg")
                .args([
                    "query",
                    r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion",
                    "/v",
                    "CurrentBuildNumber",
                ])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
            {
                if output.status.success() {
                    let stdout = String::from_utf8_lossy(&output.stdout);
                    for token in stdout.split_whitespace().rev() {
                        if let Ok(build) = token.parse::<u32>() {
                            if build >= 26100 {
                                return "19.0.0";
                            }
                            if build >= 22621 {
                                return "15.0.0";
                            }
                            if build >= 22000 {
                                return "14.0.0";
                            }
                            return "10.0.0";
                        }
                    }
                }
            }
            "15.0.0"
        }
        #[cfg(not(target_os = "windows"))]
        {
            "15.0.0"
        }
    })
}

pub struct FingerprintGenerator;

impl FingerprintGenerator {
    /// Deterministically generate a self-consistent `FingerprintConfig` from a seed, OS, and Chromium major version.
    pub fn generate(seed: u64, os: OsType, browser_major: u32) -> FingerprintConfig {
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        let major = if browser_major == 0 { 136 } else { browser_major };
        let browser_version = format!("{major}.0.0.0");

        let (os_version, platform, user_agent, gpu, resolution, dpr, fonts) = match os {
            OsType::Windows => {
                let win_ver = detect_host_windows_platform_version();
                let ua = format!(
                    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/{major}.0.0.0 Safari/537.36"
                );
                let gpu = WIN_GPUS.choose(&mut rng).unwrap();
                let res = *RESOLUTIONS.choose(&mut rng).unwrap();
                let dpr = *[1.0, 1.25, 1.5].choose(&mut rng).unwrap();
                let fonts = default_fonts_for(OsType::Windows, "en-US");
                (
                    win_ver.to_string(),
                    "Win32".to_string(),
                    ua,
                    gpu,
                    res,
                    dpr,
                    fonts,
                )
            }
            OsType::MacOS => {
                let mac_ver = *["14.5.0", "15.1.0", "13.6.0"].choose(&mut rng).unwrap();
                let ua = format!(
                    "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/{major}.0.0.0 Safari/537.36"
                );
                let gpu = MAC_GPUS.choose(&mut rng).unwrap();
                let res = *MAC_RESOLUTIONS.choose(&mut rng).unwrap();
                let dpr = 2.0;
                let fonts = default_fonts_for(OsType::MacOS, "en-US");
                (
                    mac_ver.to_string(),
                    "MacIntel".to_string(),
                    ua,
                    gpu,
                    res,
                    dpr,
                    fonts,
                )
            }
            OsType::Linux => {
                let linux_ver = "6.8.0";
                let ua = format!(
                    "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/{major}.0.0.0 Safari/537.36"
                );
                let gpu = LINUX_GPUS.choose(&mut rng).unwrap();
                let res = *RESOLUTIONS.choose(&mut rng).unwrap();
                let dpr = *[1.0, 1.25].choose(&mut rng).unwrap();
                let fonts = default_fonts_for(OsType::Linux, "en-US");
                (
                    linux_ver.to_string(),
                    "Linux x86_64".to_string(),
                    ua,
                    gpu,
                    res,
                    dpr,
                    fonts,
                )
            }
        };

        let hardware_concurrency = *[4u8, 8, 12, 16].choose(&mut rng).unwrap();
        let device_memory = *[4u8, 8].choose(&mut rng).unwrap();
        // Consume one rng draw so subtle future additions don't bias current fields.
        let _: u32 = rng.gen();

        FingerprintConfig {
            seed,
            os,
            os_version,
            browser_version,
            user_agent,
            platform,
            languages: vec!["en-US".to_string(), "en".to_string()],
            timezone: "America/New_York".to_string(),
            geolocation: None,
            screen_width: resolution.0,
            screen_height: resolution.1,
            device_scale_factor: dpr,
            hardware_concurrency,
            device_memory,
            webgl_vendor: gpu.vendor.to_string(),
            webgl_renderer: gpu.renderer.to_string(),
            canvas_mode: NoiseMode::Noise,
            audio_mode: NoiseMode::Noise,
            client_rects_mode: NoiseMode::Noise,
            webrtc_mode: WebRtcMode::Disabled,
            stealth_mode: StealthMode::Native,
            fonts,
        }
    }

    /// Validate that OS, platform, user-agent, and WebGL renderer do not contradict each other.
    pub fn validate_consistency(fp: &FingerprintConfig) -> Vec<String> {
        let mut warnings = Vec::new();
        let ua_lower = fp.user_agent.to_lowercase();
        let renderer_lower = fp.webgl_renderer.to_lowercase();

        match fp.os {
            OsType::Windows => {
                if fp.platform != "Win32" {
                    warnings.push(format!(
                        "Windows OS should use platform Win32, got {}",
                        fp.platform
                    ));
                }
                if !ua_lower.contains("windows nt") {
                    warnings.push("User-Agent does not match Windows OS".to_string());
                }
                if renderer_lower.contains("apple m") || renderer_lower.contains("mesa") {
                    warnings.push("WebGL renderer does not look like a Windows GPU".to_string());
                }
            }
            OsType::MacOS => {
                if fp.platform != "MacIntel" {
                    warnings.push(format!(
                        "macOS should use platform MacIntel, got {}",
                        fp.platform
                    ));
                }
                if !ua_lower.contains("macintosh") {
                    warnings.push("User-Agent does not match macOS".to_string());
                }
                if renderer_lower.contains("direct3d") || renderer_lower.contains("mesa") {
                    warnings.push("WebGL renderer does not look like a macOS GPU".to_string());
                }
            }
            OsType::Linux => {
                if !fp.platform.starts_with("Linux") {
                    warnings.push(format!(
                        "Linux OS should use Linux platform, got {}",
                        fp.platform
                    ));
                }
                if !ua_lower.contains("linux") {
                    warnings.push("User-Agent does not match Linux OS".to_string());
                }
                if renderer_lower.contains("direct3d") || renderer_lower.contains("apple m") {
                    warnings.push("WebGL renderer does not look like a Linux GPU".to_string());
                }
            }
        }

        if fp.languages.is_empty() {
            warnings.push("languages list is empty".to_string());
        }
        if fp.screen_width < 640 || fp.screen_height < 480 {
            warnings.push("screen resolution is unusually small".to_string());
        }

        warnings
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_generation_matches_across_calls() {
        let a = FingerprintGenerator::generate(42_4242, OsType::Windows, 158);
        let b = FingerprintGenerator::generate(42_4242, OsType::Windows, 158);
        assert_eq!(a, b);
        assert!(FingerprintGenerator::validate_consistency(&a).is_empty());
    }

    #[test]
    fn different_seeds_produce_different_fingerprints() {
        let mut seen = std::collections::HashSet::new();
        for seed in 1..=20 {
            let fp = FingerprintGenerator::generate(seed, OsType::Windows, 158);
            assert!(FingerprintGenerator::validate_consistency(&fp).is_empty());
            seen.insert((
                fp.webgl_renderer,
                fp.screen_width,
                fp.hardware_concurrency,
                fp.device_memory,
            ));
        }
        assert!(seen.len() > 3);
    }

    #[test]
    fn consistency_catches_os_mismatch() {
        let mut fp = FingerprintGenerator::generate(99, OsType::Windows, 158);
        fp.platform = "MacIntel".to_string();
        fp.webgl_renderer = "ANGLE (Apple, Apple M2)".to_string();
        let warnings = FingerprintGenerator::validate_consistency(&fp);
        assert!(warnings.len() >= 2);
    }

    #[test]
    fn generated_device_memory_respects_spec_cap() {
        for seed in 1..=50 {
            for os in [OsType::Windows, OsType::MacOS, OsType::Linux] {
                let fp = FingerprintGenerator::generate(seed, os, 158);
                assert!(fp.device_memory <= 8, "device_memory exceeded 8GB cap for seed {seed}");
            }
        }
    }

    #[test]
    fn stealth_mode_defaults_to_native_and_deserializes_legacy_json() {
        let fp = FingerprintGenerator::generate(123, OsType::Windows, 158);
        assert_eq!(fp.stealth_mode, StealthMode::Native);
        let ver = detect_host_windows_platform_version();
        assert!(["10.0.0", "14.0.0", "15.0.0", "19.0.0"].contains(&ver));

        let mut val = serde_json::to_value(&fp).unwrap();
        val.as_object_mut().unwrap().remove("stealth_mode");
        let restored: FingerprintConfig = serde_json::from_value(val).unwrap();
        assert_eq!(restored.stealth_mode, StealthMode::Native);
    }
}

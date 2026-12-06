use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::fingerprint::{
    FingerprintConfig, FingerprintGenerator, NoiseMode, OsType, WebRtcMode,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProxyProtocol {
    Direct,
    Http,
    Https,
    Socks5,
}

impl Default for ProxyProtocol {
    fn default() -> Self {
        Self::Direct
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProxyConfig {
    pub protocol: ProxyProtocol,
    #[serde(default)]
    pub host: String,
    #[serde(default)]
    pub port: u16,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub password: Option<String>,
    #[serde(default = "default_true")]
    pub sync_geo: bool,
}

fn default_true() -> bool {
    true
}

impl Default for ProxyConfig {
    fn default() -> Self {
        Self {
            protocol: ProxyProtocol::Direct,
            host: String::new(),
            port: 0,
            username: None,
            password: None,
            sync_geo: true,
        }
    }
}

impl ProxyConfig {
    /// Format proxy endpoint without ever leaking credentials into logs or UI strings.
    pub fn display_endpoint(&self) -> String {
        match self.protocol {
            ProxyProtocol::Direct => "direct".to_string(),
            ProxyProtocol::Http => format!("http://{}:{}", self.host, self.port),
            ProxyProtocol::Https => format!("https://{}:{}", self.host, self.port),
            ProxyProtocol::Socks5 => format!("socks5://{}:{}", self.host, self.port),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetectedProxy {
    pub label: String,
    pub source: String,
    pub proxy: ProxyConfig,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GeoProbeResult {
    pub ip: String,
    pub country: String,
    pub country_code: String,
    pub region: String,
    pub city: String,
    pub timezone: String,
    pub latitude: f64,
    pub longitude: f64,
    pub language: String,
    pub languages: Vec<String>,
    pub latency_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KernelKind {
    StandardChrome,
    ChromiumForTesting,
    PatchedChromium,
}

impl Default for KernelKind {
    fn default() -> Self {
        Self::StandardChrome
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KernelEntry {
    pub id: String,
    pub name: String,
    pub executable_path: String,
    pub version: String,
    pub kind: KernelKind,
    pub is_default: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub id: Uuid,
    pub name: String,
    pub group_name: String,
    pub notes: String,
    pub proxy: ProxyConfig,
    pub fingerprint: FingerprintConfig,
    pub kernel_id: Option<String>,
    pub extensions: Vec<String>,
    pub start_url: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub sync_version: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateProfileRequest {
    pub name: String,
    #[serde(default = "default_group")]
    pub group_name: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub proxy: ProxyConfig,
    pub fingerprint: Option<FingerprintConfig>,
    #[serde(default)]
    pub os: OsType,
    pub seed: Option<u64>,
    pub browser_major: Option<u32>,
    pub kernel_id: Option<String>,
    #[serde(default)]
    pub extensions: Vec<String>,
    pub start_url: Option<String>,
}

fn default_group() -> String {
    "Default".to_string()
}

impl CreateProfileRequest {
    pub fn into_profile(self, default_browser_major: u32) -> Profile {
        let now = Utc::now();
        let seed = self.seed.unwrap_or_else(rand::random);
        let major = self.browser_major.unwrap_or(default_browser_major);
        let fingerprint = self
            .fingerprint
            .unwrap_or_else(|| FingerprintGenerator::generate(seed, self.os, major));

        Profile {
            id: Uuid::new_v4(),
            name: self.name,
            group_name: if self.group_name.trim().is_empty() {
                default_group()
            } else {
                self.group_name
            },
            notes: self.notes,
            proxy: self.proxy,
            fingerprint,
            kernel_id: self.kernel_id,
            extensions: self.extensions,
            start_url: self.start_url,
            created_at: now,
            updated_at: now,
            sync_version: 1,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UpdateProfileRequest {
    pub name: Option<String>,
    pub group_name: Option<String>,
    pub notes: Option<String>,
    pub proxy: Option<ProxyConfig>,
    pub fingerprint: Option<FingerprintConfig>,
    pub kernel_id: Option<Option<String>>,
    pub extensions: Option<Vec<String>>,
    pub start_url: Option<Option<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StartProfileOptions {
    #[serde(default)]
    pub enable_cdp: bool,
    pub start_url: Option<String>,
    #[serde(default)]
    pub headless: bool,
}

impl Default for StartProfileOptions {
    fn default() -> Self {
        Self {
            enable_cdp: false,
            start_url: None,
            headless: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeProfileStatus {
    pub profile_id: Uuid,
    pub running: bool,
    pub pid: Option<u32>,
    pub local_proxy_port: Option<u16>,
    pub cdp_port: Option<u16>,
    pub ws_endpoint: Option<String>,
    pub started_at: Option<DateTime<Utc>>,
}

impl RuntimeProfileStatus {
    pub fn stopped(profile_id: Uuid) -> Self {
        Self {
            profile_id,
            running: false,
            pid: None,
            local_proxy_port: None,
            cdp_port: None,
            ws_endpoint: None,
            started_at: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileWithStatus {
    #[serde(flatten)]
    pub profile: Profile,
    pub runtime: RuntimeProfileStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AddKernelRequest {
    pub name: String,
    pub executable_path: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub kind: KernelKind,
    #[serde(default)]
    pub is_default: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProfileTemplate {
    pub id: String,
    pub name: String,
    pub description: String,
    pub is_builtin: bool,
    pub group_name: String,
    pub os: OsType,
    pub timezone: String,
    pub languages: Vec<String>,
    pub webrtc_mode: WebRtcMode,
    pub canvas_mode: NoiseMode,
    pub audio_mode: NoiseMode,
    pub client_rects_mode: NoiseMode,
    pub proxy: ProxyConfig,
    pub kernel_id: Option<String>,
    pub start_url: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateTemplateRequest {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_group")]
    pub group_name: String,
    #[serde(default)]
    pub os: OsType,
    #[serde(default = "default_timezone")]
    pub timezone: String,
    #[serde(default = "default_languages")]
    pub languages: Vec<String>,
    #[serde(default)]
    pub webrtc_mode: WebRtcMode,
    #[serde(default)]
    pub canvas_mode: NoiseMode,
    #[serde(default)]
    pub audio_mode: NoiseMode,
    #[serde(default)]
    pub client_rects_mode: NoiseMode,
    #[serde(default)]
    pub proxy: ProxyConfig,
    pub kernel_id: Option<String>,
    pub start_url: Option<String>,
}

fn default_timezone() -> String {
    "America/New_York".to_string()
}

fn default_languages() -> Vec<String> {
    vec!["en-US".to_string(), "en".to_string()]
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UpdateTemplateRequest {
    pub name: Option<String>,
    pub description: Option<String>,
    pub group_name: Option<String>,
    pub os: Option<OsType>,
    pub timezone: Option<String>,
    pub languages: Option<Vec<String>>,
    pub webrtc_mode: Option<WebRtcMode>,
    pub canvas_mode: Option<NoiseMode>,
    pub audio_mode: Option<NoiseMode>,
    pub client_rects_mode: Option<NoiseMode>,
    pub proxy: Option<ProxyConfig>,
    pub kernel_id: Option<Option<String>>,
    pub start_url: Option<Option<String>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct InstantiateTemplateRequest {
    pub name: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CloneProfileRequest {
    pub name: Option<String>,
}

/// Built-in scenario presets ready for one-click profile instantiation.
pub fn builtin_templates() -> Vec<ProfileTemplate> {
    let ts = DateTime::parse_from_rfc3339("2026-01-01T00:00:00Z")
        .unwrap()
        .with_timezone(&Utc);

    vec![
        ProfileTemplate {
            id: "builtin-amazon-us".to_string(),
            name: "跨境电商 · 美区 Windows".to_string(),
            description: "美东纽约时区 + 严格防泄露策略，适用 Amazon / Shopify".to_string(),
            is_builtin: true,
            group_name: "Ecommerce".to_string(),
            os: OsType::Windows,
            timezone: "America/New_York".to_string(),
            languages: vec!["en-US".to_string(), "en".to_string()],
            webrtc_mode: WebRtcMode::Disabled,
            canvas_mode: NoiseMode::Noise,
            audio_mode: NoiseMode::Noise,
            client_rects_mode: NoiseMode::Noise,
            proxy: ProxyConfig::default(),
            kernel_id: None,
            start_url: Some("https://www.amazon.com/".to_string()),
            created_at: ts,
            updated_at: ts,
        },
        ProfileTemplate {
            id: "builtin-tiktok-us".to_string(),
            name: "TikTok / 社媒 · 美西".to_string(),
            description: "洛杉矶时区 + 硬件指纹微扰，适用 TikTok / X / YouTube".to_string(),
            is_builtin: true,
            group_name: "Social".to_string(),
            os: OsType::Windows,
            timezone: "America/Los_Angeles".to_string(),
            languages: vec!["en-US".to_string(), "en".to_string()],
            webrtc_mode: WebRtcMode::Disabled,
            canvas_mode: NoiseMode::Noise,
            audio_mode: NoiseMode::Noise,
            client_rects_mode: NoiseMode::Noise,
            proxy: ProxyConfig::default(),
            kernel_id: None,
            start_url: Some("https://www.tiktok.com/".to_string()),
            created_at: ts,
            updated_at: ts,
        },
        ProfileTemplate {
            id: "builtin-mac-jp".to_string(),
            name: "macOS 桌面 · 东京".to_string(),
            description: "Apple M 系列 GPU + 东京时区与日语偏好".to_string(),
            is_builtin: true,
            group_name: "Workspace".to_string(),
            os: OsType::MacOS,
            timezone: "Asia/Tokyo".to_string(),
            languages: vec!["ja-JP".to_string(), "ja".to_string(), "en-US".to_string()],
            webrtc_mode: WebRtcMode::Disabled,
            canvas_mode: NoiseMode::Noise,
            audio_mode: NoiseMode::Noise,
            client_rects_mode: NoiseMode::Noise,
            proxy: ProxyConfig::default(),
            kernel_id: None,
            start_url: Some("https://www.google.com/".to_string()),
            created_at: ts,
            updated_at: ts,
        },
        ProfileTemplate {
            id: "builtin-fingerprint-lab".to_string(),
            name: "指纹检测实验室".to_string(),
            description: "启动即进入 BrowserScan 验证指纹隔离效果".to_string(),
            is_builtin: true,
            group_name: "Testing".to_string(),
            os: OsType::Windows,
            timezone: "America/New_York".to_string(),
            languages: vec!["en-US".to_string(), "en".to_string()],
            webrtc_mode: WebRtcMode::Disabled,
            canvas_mode: NoiseMode::Noise,
            audio_mode: NoiseMode::Noise,
            client_rects_mode: NoiseMode::Noise,
            proxy: ProxyConfig::default(),
            kernel_id: None,
            start_url: Some("https://www.browserscan.net/".to_string()),
            created_at: ts,
            updated_at: ts,
        },
    ]
}

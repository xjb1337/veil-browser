use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use tokio::sync::RwLock;
use uuid::Uuid;
use veil_core::{KernelEntry, KernelKind, ProxyConfig, ProxyProtocol, Result, VeilError};
use veil_proxy::detect_local_proxies;
use veil_storage::Storage;
use zip::ZipArchive;

const OFFICIAL_METADATA_URL: &str =
    "https://googlechromelabs.github.io/chrome-for-testing/last-known-good-versions-with-downloads.json";
const NPMMIRROR_METADATA_URL: &str =
    "https://registry.npmmirror.com/-/binary/chrome-for-testing/";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DownloadState {
    Idle,
    FetchingMeta,
    Downloading,
    Extracting,
    Done,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KernelDownloadStatus {
    pub state: DownloadState,
    pub version: String,
    pub source: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub percent: f64,
    pub message: String,
    pub kernel_id: Option<String>,
}

impl Default for KernelDownloadStatus {
    fn default() -> Self {
        Self {
            state: DownloadState::Idle,
            version: String::new(),
            source: String::new(),
            downloaded_bytes: 0,
            total_bytes: None,
            percent: 0.0,
            message: String::new(),
            kernel_id: None,
        }
    }
}

pub fn current_cft_platform() -> &'static str {
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        "win64"
    }
    #[cfg(all(target_os = "windows", target_arch = "x86"))]
    {
        "win32"
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        "mac-arm64"
    }
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    {
        "mac-x64"
    }
    #[cfg(target_os = "linux")]
    {
        "linux64"
    }
}

pub fn rewrite_url_to_npmmirror(official_url: &str) -> String {
    official_url.replace(
        "https://storage.googleapis.com/chrome-for-testing-public/",
        "https://cdn.npmmirror.com/binaries/chrome-for-testing/",
    )
}

#[derive(Debug, Deserialize)]
struct OfficialRoot {
    channels: OfficialChannels,
}

#[derive(Debug, Deserialize)]
struct OfficialChannels {
    #[serde(rename = "Stable")]
    stable: OfficialStable,
}

#[derive(Debug, Deserialize)]
struct OfficialStable {
    version: String,
    downloads: OfficialDownloads,
}

#[derive(Debug, Deserialize)]
struct OfficialDownloads {
    chrome: Option<Vec<OfficialPlatformItem>>,
}

#[derive(Debug, Deserialize)]
struct OfficialPlatformItem {
    platform: String,
    url: String,
}

#[derive(Debug, Deserialize)]
struct NpmMirrorEntry {
    name: String,
    #[serde(rename = "type")]
    entry_type: String,
}

fn build_http_client(proxy: Option<&ProxyConfig>, timeout_secs: u64) -> Result<reqwest::Client> {
    let mut builder = reqwest::Client::builder().timeout(Duration::from_secs(timeout_secs));
    if let Some(cfg) = proxy {
        if cfg.protocol != ProxyProtocol::Direct && !cfg.host.trim().is_empty() && cfg.port > 0 {
            let scheme = match cfg.protocol {
                ProxyProtocol::Http => "http",
                ProxyProtocol::Https => "https",
                ProxyProtocol::Socks5 => "socks5h",
                ProxyProtocol::Direct => unreachable!(),
            };
            let url = format!("{scheme}://{}:{}", cfg.host.trim(), cfg.port);
            if let Ok(mut p) = reqwest::Proxy::all(&url) {
                if let Some(u) = cfg.username.as_deref().filter(|s| !s.is_empty()) {
                    p = p.basic_auth(u, cfg.password.as_deref().unwrap_or(""));
                }
                builder = builder.proxy(p);
            }
        }
    } else {
        builder = builder.no_proxy();
    }
    builder
        .build()
        .map_err(|e| VeilError::Launcher(format!("failed to build download client: {e}")))
}

async fn resolve_stable_download(
    platform: &str,
    local_proxy: Option<&ProxyConfig>,
) -> Result<(String, Vec<(String, String)>)> {
    // 1. Try official metadata via local proxy first (or direct), plus npmmirror fallback.
    if let Ok(client) = build_http_client(local_proxy, 15) {
        if let Ok(resp) = client.get(OFFICIAL_METADATA_URL).send().await {
            if resp.status().is_success() {
                if let Ok(root) = resp.json::<OfficialRoot>().await {
                    let version = root.channels.stable.version;
                    if let Some(item) = root
                        .channels
                        .stable
                        .downloads
                        .chrome
                        .unwrap_or_default()
                        .into_iter()
                        .find(|i| i.platform == platform)
                    {
                        let mirror_url = rewrite_url_to_npmmirror(&item.url);
                        return Ok((
                            version,
                            vec![
                                ("npmmirror".to_string(), mirror_url),
                                ("official".to_string(), item.url),
                            ],
                        ));
                    }
                }
            }
        }
    }

    // 2. Fallback: query npmmirror directory listing directly without proxy
    let direct_client = build_http_client(None, 20)?;
    let resp = direct_client
        .get(NPMMIRROR_METADATA_URL)
        .send()
        .await
        .map_err(|e| VeilError::Launcher(format!("无法获取 Chrome for Testing 版本列表: {e}")))?;
    if !resp.status().is_success() {
        return Err(VeilError::Launcher(format!(
            "npmmirror 元数据请求失败: HTTP {}",
            resp.status()
        )));
    }
    let entries = resp
        .json::<Vec<NpmMirrorEntry>>()
        .await
        .map_err(|e| VeilError::Launcher(format!("解析镜像版本列表失败: {e}")))?;

    let mut versions: Vec<(Vec<u32>, String)> = entries
        .into_iter()
        .filter(|e| e.entry_type == "dir")
        .filter_map(|e| {
            let ver = e.name.trim_end_matches('/').to_string();
            let parts: Vec<u32> = ver.split('.').filter_map(|p| p.parse::<u32>().ok()).collect();
            if parts.len() == 4 {
                Some((parts, ver))
            } else {
                None
            }
        })
        .collect();
    versions.sort_by(|a, b| a.0.cmp(&b.0));

    let latest = versions
        .pop()
        .map(|(_, v)| v)
        .ok_or_else(|| VeilError::Launcher("镜像站未找到可用版本号".to_string()))?;

    let mirror_zip = format!(
        "https://cdn.npmmirror.com/binaries/chrome-for-testing/{latest}/{platform}/chrome-{platform}.zip"
    );
    let official_zip = format!(
        "https://storage.googleapis.com/chrome-for-testing-public/{latest}/{platform}/chrome-{platform}.zip"
    );

    Ok((
        latest,
        vec![
            ("npmmirror".to_string(), mirror_zip),
            ("official".to_string(), official_zip),
        ],
    ))
}

fn locate_chrome_executable(extract_root: &Path, platform: &str) -> Result<PathBuf> {
    let sub = format!("chrome-{platform}");
    let candidates: Vec<PathBuf> = if platform.starts_with("win") {
        vec![
            extract_root.join(&sub).join("chrome.exe"),
            extract_root.join("chrome.exe"),
        ]
    } else if platform.starts_with("mac") {
        vec![
            extract_root
                .join(&sub)
                .join("Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing"),
        ]
    } else {
        vec![
            extract_root.join(&sub).join("chrome"),
            extract_root.join("chrome"),
        ]
    };

    for path in candidates {
        if path.exists() {
            return Ok(path);
        }
    }

    Err(VeilError::Launcher(format!(
        "解压完成但未找到浏览器可执行文件: {}",
        extract_root.display()
    )))
}

fn extract_zip_to_dir(zip_path: &Path, dest_dir: &Path) -> Result<()> {
    let file = File::open(zip_path)?;
    let mut archive = ZipArchive::new(file)
        .map_err(|e| VeilError::Launcher(format!("无效的 zip 压缩包: {e}")))?;

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| VeilError::Launcher(format!("读取 zip 条目失败: {e}")))?;
        let Some(rel_path) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
            continue;
        };
        let out_path = dest_dir.join(rel_path);

        if entry.is_dir() {
            fs::create_dir_all(&out_path)?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut out_file = File::create(&out_path)?;
            std::io::copy(&mut entry, &mut out_file)?;
        }
    }

    Ok(())
}

/// Start an asynchronous background download of Chrome for Testing (Stable).
pub async fn start_cft_download(
    storage: Storage,
    status_state: Arc<RwLock<KernelDownloadStatus>>,
) -> Result<KernelDownloadStatus> {
    {
        let current = status_state.read().await;
        if matches!(
            current.state,
            DownloadState::FetchingMeta | DownloadState::Downloading | DownloadState::Extracting
        ) {
            return Ok(current.clone());
        }
    }

    let initial = KernelDownloadStatus {
        state: DownloadState::FetchingMeta,
        version: String::new(),
        source: String::new(),
        downloaded_bytes: 0,
        total_bytes: None,
        percent: 0.0,
        message: "正在获取 Chrome for Testing 稳定版信息...".to_string(),
        kernel_id: None,
    };
    *status_state.write().await = initial.clone();

    let status_ref = status_state.clone();
    tokio::spawn(async move {
        if let Err(err) = run_download_job(storage, status_ref.clone()).await {
            let mut st = status_ref.write().await;
            st.state = DownloadState::Error;
            st.message = err.to_string();
        }
    });

    Ok(initial)
}

async fn run_download_job(
    storage: Storage,
    status_state: Arc<RwLock<KernelDownloadStatus>>,
) -> Result<()> {
    let platform = current_cft_platform();
    let local_proxies = detect_local_proxies().await;
    let first_proxy = local_proxies.first().map(|d| d.proxy.clone());

    let (version, candidates) = resolve_stable_download(platform, first_proxy.as_ref()).await?;

    let kernels_root = storage.data_dir().join("kernels");
    fs::create_dir_all(&kernels_root)?;
    let target_dir = kernels_root.join(format!("cft-{version}"));
    let zip_path = kernels_root.join(format!("cft-{version}-{platform}.zip"));

    // Fast path: if already extracted locally, register directly.
    if let Ok(existing_exe) = locate_chrome_executable(&target_dir, platform) {
        let entry = register_cft_kernel(&storage, &version, &existing_exe)?;
        let mut st = status_state.write().await;
        st.state = DownloadState::Done;
        st.version = version;
        st.source = "local-cache".to_string();
        st.percent = 100.0;
        st.message = "已从本地缓存注册 Chrome for Testing".to_string();
        st.kernel_id = Some(entry.id);
        return Ok(());
    }

    let mut last_err = String::new();
    let mut downloaded_ok = false;

    for (src_name, url) in candidates {
        {
            let mut st = status_state.write().await;
            st.state = DownloadState::Downloading;
            st.version = version.clone();
            st.source = src_name.clone();
            st.downloaded_bytes = 0;
            st.total_bytes = None;
            st.percent = 0.0;
            st.message = format!("正在从 {src_name} 下载 Chrome for Testing {version}...");
        }

        let client_res = if src_name == "official" {
            build_http_client(first_proxy.as_ref(), 600)
        } else {
            build_http_client(None, 600)
        };

        let Ok(client) = client_res else {
            continue;
        };

        match client.get(&url).send().await {
            Ok(mut resp) if resp.status().is_success() => {
                let total = resp.content_length();
                {
                    let mut st = status_state.write().await;
                    st.total_bytes = total;
                }

                let mut file = File::create(&zip_path)?;
                let mut downloaded: u64 = 0;
                let mut stream_err = None;

                while let Some(chunk_res) = resp.chunk().await.transpose() {
                    match chunk_res {
                        Ok(bytes) => {
                            if let Err(e) = file.write_all(&bytes) {
                                stream_err = Some(e.to_string());
                                break;
                            }
                            downloaded += bytes.len() as u64;
                            let pct = total
                                .filter(|&t| t > 0)
                                .map(|t| ((downloaded as f64 / t as f64) * 100.0).min(100.0))
                                .unwrap_or(0.0);
                            let mut st = status_state.write().await;
                            st.downloaded_bytes = downloaded;
                            st.percent = pct;
                        }
                        Err(e) => {
                            stream_err = Some(e.to_string());
                            break;
                        }
                    }
                }

                if let Some(err) = stream_err {
                    last_err = err;
                    let _ = fs::remove_file(&zip_path);
                    continue;
                }

                downloaded_ok = true;
                break;
            }
            Ok(resp) => {
                last_err = format!("{src_name} HTTP {}", resp.status());
            }
            Err(e) => {
                last_err = format!("{src_name}: {e}");
            }
        }
    }

    if !downloaded_ok {
        return Err(VeilError::Launcher(format!("下载失败: {last_err}")));
    }

    {
        let mut st = status_state.write().await;
        st.state = DownloadState::Extracting;
        st.percent = 100.0;
        st.message = format!("正在解压 Chrome for Testing {version}...");
    }

    if target_dir.exists() {
        let _ = fs::remove_dir_all(&target_dir);
    }
    fs::create_dir_all(&target_dir)?;

    let zip_clone = zip_path.clone();
    let dir_clone = target_dir.clone();
    tokio::task::spawn_blocking(move || extract_zip_to_dir(&zip_clone, &dir_clone))
        .await
        .map_err(|e| VeilError::Launcher(format!("解压任务失败: {e}")))??;

    let _ = fs::remove_file(&zip_path);

    let exe_path = locate_chrome_executable(&target_dir, platform)?;
    let entry = register_cft_kernel(&storage, &version, &exe_path)?;

    {
        let mut st = status_state.write().await;
        st.state = DownloadState::Done;
        st.version = version.clone();
        st.percent = 100.0;
        st.message = format!("Chrome for Testing {version} 已就绪");
        st.kernel_id = Some(entry.id);
    }

    Ok(())
}

fn register_cft_kernel(
    storage: &Storage,
    version: &str,
    exe_path: &Path,
) -> Result<KernelEntry> {
    let entry = KernelEntry {
        id: Uuid::new_v4().to_string(),
        name: format!("Chrome for Testing {version}"),
        executable_path: exe_path.to_string_lossy().to_string(),
        version: version.to_string(),
        kind: KernelKind::ChromiumForTesting,
        is_default: false,
        created_at: Utc::now(),
    };
    storage.upsert_kernel(&entry)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrites_official_url_to_npmmirror() {
        let off = "https://storage.googleapis.com/chrome-for-testing-public/136.0.7103.92/win64/chrome-win64.zip";
        let mirror = rewrite_url_to_npmmirror(off);
        assert_eq!(
            mirror,
            "https://cdn.npmmirror.com/binaries/chrome-for-testing/136.0.7103.92/win64/chrome-win64.zip"
        );
    }

    #[test]
    fn extracts_zip_archive_safely() {
        let dir = std::env::temp_dir().join(format!("veil_zip_test_{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let zip_path = dir.join("sample.zip");
        {
            let file = File::create(&zip_path).unwrap();
            let mut zw = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("chrome-win64/chrome.exe", opts).unwrap();
            zw.write_all(b"MZ-test").unwrap();
            zw.finish().unwrap();
        }
        let out_dir = dir.join("out");
        extract_zip_to_dir(&zip_path, &out_dir).unwrap();
        let exe = locate_chrome_executable(&out_dir, "win64").unwrap();
        assert!(exe.exists());
        let _ = fs::remove_dir_all(&dir);
    }
}

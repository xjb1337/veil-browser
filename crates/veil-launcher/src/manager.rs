use std::collections::HashMap;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;
use futures_util::future::join_all;
use serde::Serialize;
use tokio::process::Command;
use tokio::sync::{broadcast, oneshot, Mutex, RwLock, Semaphore};
use tracing::{info, warn};
use uuid::Uuid;
use veil_core::{
    builtin_templates, AddKernelRequest, CreateProfileRequest, CreateTemplateRequest,
    DetectedProxy, FingerprintConfig, FingerprintGenerator, GeoLocation, GeoProbeResult,
    KernelEntry, KernelKind, OsType, Profile, ProfileTemplate, ProfileWithStatus, ProxyConfig,
    ProxyProtocol, Result, RuntimeProfileStatus, StartProfileOptions, StealthMode,
    UpdateProfileRequest, UpdateTemplateRequest, VeilError,
};
use veil_proxy::{
    detect_local_proxies, parse_proxy_config_text, probe_proxy, probe_proxy_cached,
    LocalProxyServer,
};
use veil_stealth::{write_native_patch_config, write_stealth_extension};
use veil_storage::Storage;

use crate::args::{build_launch_args, LaunchArgsInput};
use crate::cdp::{spawn_cdp_stealth_guard, wait_for_cdp_endpoint, CdpGuardHandle};
use crate::downloader::{start_cft_download, KernelDownloadStatus};
use crate::kernel::{discover_system_kernels, infer_kernel_kind, parse_major_version, probe_binary_version};

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ManagerEvent {
    ProfileStarted { status: RuntimeProfileStatus },
    ProfileStopped { profile_id: Uuid },
    ProfileUpserted { profile: Profile },
    ProfileDeleted { profile_id: Uuid },
    ProfilesChanged,
    TemplatesChanged,
    KernelsChanged,
}

#[derive(Debug, Clone, Serialize)]
pub struct BatchStartResult {
    pub profile_id: Uuid,
    pub status: Option<RuntimeProfileStatus>,
    pub error: Option<String>,
}

struct RunningInstance {
    kill_tx: Arc<Mutex<Option<oneshot::Sender<oneshot::Sender<()>>>>>,
    status: RuntimeProfileStatus,
}

pub struct ProfileManager {
    storage: Storage,
    running: Arc<RwLock<HashMap<Uuid, RunningInstance>>>,
    download_status: Arc<RwLock<KernelDownloadStatus>>,
    events_tx: broadcast::Sender<ManagerEvent>,
    kernels_scanned_once: Arc<AtomicBool>,
}

impl ProfileManager {
    pub fn new(storage: Storage) -> Self {
        let (events_tx, _) = broadcast::channel(128);
        Self {
            storage,
            running: Arc::new(RwLock::new(HashMap::new())),
            download_status: Arc::new(RwLock::new(KernelDownloadStatus::default())),
            events_tx,
            kernels_scanned_once: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn subscribe_events(&self) -> broadcast::Receiver<ManagerEvent> {
        self.events_tx.subscribe()
    }

    fn emit_event(&self, event: ManagerEvent) {
        let _ = self.events_tx.send(event);
    }

    pub async fn start_cft_download(&self) -> Result<KernelDownloadStatus> {
        start_cft_download(self.storage.clone(), self.download_status.clone()).await
    }

    pub async fn get_cft_download_status(&self) -> KernelDownloadStatus {
        self.download_status.read().await.clone()
    }

    pub fn storage(&self) -> &Storage {
        &self.storage
    }

    /// Scan system Chromium binaries if none are stored yet (at most once automatically per process).
    pub fn ensure_kernels_discovered(&self) -> Result<Vec<KernelEntry>> {
        ensure_kernels_discovered_with(
            &self.storage,
            &self.kernels_scanned_once,
            &self.events_tx,
        )
    }

    pub fn rescan_kernels(&self) -> Result<Vec<KernelEntry>> {
        rescan_kernels_with(
            &self.storage,
            &self.kernels_scanned_once,
            &self.events_tx,
        )
    }

    pub fn list_kernels(&self) -> Result<Vec<KernelEntry>> {
        self.storage.list_kernels()
    }

    pub fn add_kernel(&self, req: AddKernelRequest) -> Result<KernelEntry> {
        let path = PathBuf::from(req.executable_path.trim());
        if !path.exists() {
            return Err(VeilError::Validation(format!(
                "kernel executable does not exist: {}",
                path.display()
            )));
        }

        let version = if req.version.trim().is_empty() {
            probe_binary_version(&path)
        } else {
            req.version.trim().to_string()
        };
        let kind = if req.kind == KernelKind::StandardChrome {
            infer_kernel_kind(&path)
        } else {
            req.kind
        };

        let entry = KernelEntry {
            id: Uuid::new_v4().to_string(),
            name: if req.name.trim().is_empty() {
                "Custom Chromium".to_string()
            } else {
                req.name.trim().to_string()
            },
            executable_path: path.to_string_lossy().to_string(),
            version,
            kind,
            is_default: req.is_default,
            created_at: Utc::now(),
        };

        let saved = self.storage.upsert_kernel(&entry)?;
        self.emit_event(ManagerEvent::KernelsChanged);
        Ok(saved)
    }

    pub fn set_default_kernel(&self, id: &str) -> Result<()> {
        self.storage.set_default_kernel(id)?;
        self.emit_event(ManagerEvent::KernelsChanged);
        Ok(())
    }

    pub fn delete_kernel(&self, id: &str) -> Result<()> {
        self.storage.delete_kernel(id)?;
        self.emit_event(ManagerEvent::KernelsChanged);
        Ok(())
    }

    pub fn default_browser_major(&self) -> u32 {
        self.storage
            .list_kernels()
            .ok()
            .and_then(|list| {
                list.into_iter()
                    .find(|k| k.is_default)
                    .map(|k| parse_major_version(&k.version))
            })
            .unwrap_or(136)
    }

    pub async fn list_profiles(&self) -> Result<Vec<ProfileWithStatus>> {
        let storage = self.storage.clone();
        let profiles = tokio::task::spawn_blocking(move || storage.list_profiles())
            .await
            .map_err(|e| VeilError::Internal(format!("blocking task join error: {e}")))??;
        let running = self.running.read().await;
        Ok(profiles
            .into_iter()
            .map(|profile| {
                let runtime = running
                    .get(&profile.id)
                    .map(|inst| inst.status.clone())
                    .unwrap_or_else(|| RuntimeProfileStatus::stopped(profile.id));
                ProfileWithStatus { profile, runtime }
            })
            .collect())
    }

    pub async fn get_profile(&self, id: Uuid) -> Result<ProfileWithStatus> {
        let storage = self.storage.clone();
        let profile = tokio::task::spawn_blocking(move || storage.get_profile(id))
            .await
            .map_err(|e| VeilError::Internal(format!("blocking task join error: {e}")))??;
        let running = self.running.read().await;
        let runtime = running
            .get(&id)
            .map(|inst| inst.status.clone())
            .unwrap_or_else(|| RuntimeProfileStatus::stopped(id));
        Ok(ProfileWithStatus { profile, runtime })
    }

    pub fn create_profile(&self, req: CreateProfileRequest) -> Result<Profile> {
        let major = self.default_browser_major();
        let profile = req.into_profile(major);
        let created = self.storage.create_profile(&profile)?;
        self.emit_event(ManagerEvent::ProfileUpserted {
            profile: created.clone(),
        });
        Ok(created)
    }

    pub async fn update_profile(&self, id: Uuid, patch: UpdateProfileRequest) -> Result<Profile> {
        let storage = self.storage.clone();
        let updated = tokio::task::spawn_blocking(move || storage.update_profile(id, patch))
            .await
            .map_err(|e| VeilError::Internal(format!("blocking task join error: {e}")))??;
        self.emit_event(ManagerEvent::ProfileUpserted {
            profile: updated.clone(),
        });
        Ok(updated)
    }

    pub async fn delete_profile(&self, id: Uuid) -> Result<()> {
        if self.running.read().await.contains_key(&id) {
            self.stop_profile(id).await?;
        }
        let storage = self.storage.clone();
        tokio::task::spawn_blocking(move || storage.delete_profile(id))
            .await
            .map_err(|e| VeilError::Internal(format!("blocking task join error: {e}")))??;
        self.emit_event(ManagerEvent::ProfileDeleted { profile_id: id });
        Ok(())
    }

    pub fn generate_fingerprint(
        &self,
        seed: Option<u64>,
        os: Option<OsType>,
        browser_major: Option<u32>,
    ) -> (FingerprintConfig, Vec<String>) {
        let s = seed.unwrap_or_else(rand_seed);
        let target_os = os.unwrap_or(OsType::Windows);
        let major = browser_major.unwrap_or_else(|| self.default_browser_major());
        let fp = FingerprintGenerator::generate(s, target_os, major);
        let warnings = FingerprintGenerator::validate_consistency(&fp);
        (fp, warnings)
    }

    pub async fn probe_proxy(&self, proxy: &ProxyConfig) -> Result<GeoProbeResult> {
        probe_proxy(proxy).await
    }

    pub async fn detect_local_proxies(&self) -> Vec<DetectedProxy> {
        detect_local_proxies().await
    }

    pub fn import_proxies(
        &self,
        content: &str,
        filename_hint: Option<&str>,
    ) -> Result<Vec<DetectedProxy>> {
        parse_proxy_config_text(content, filename_hint)
    }

    pub fn list_templates(&self) -> Result<Vec<ProfileTemplate>> {
        let mut all = builtin_templates();
        let custom = self.storage.list_custom_templates()?;
        all.extend(custom);
        Ok(all)
    }

    pub fn get_template(&self, id: &str) -> Result<ProfileTemplate> {
        if let Some(tpl) = builtin_templates().into_iter().find(|t| t.id == id) {
            return Ok(tpl);
        }
        self.storage.get_custom_template(id)
    }

    pub fn create_template(&self, req: CreateTemplateRequest) -> Result<ProfileTemplate> {
        let created = self.storage.create_template(req)?;
        self.emit_event(ManagerEvent::TemplatesChanged);
        Ok(created)
    }

    pub fn update_template(&self, id: &str, patch: UpdateTemplateRequest) -> Result<ProfileTemplate> {
        if builtin_templates().iter().any(|t| t.id == id) {
            return Err(VeilError::Validation("内置预设模板不支持修改，可新建自定义模板".to_string()));
        }
        let updated = self.storage.update_template(id, patch)?;
        self.emit_event(ManagerEvent::TemplatesChanged);
        Ok(updated)
    }

    pub fn delete_template(&self, id: &str) -> Result<()> {
        if builtin_templates().iter().any(|t| t.id == id) {
            return Err(VeilError::Validation("内置预设模板不可删除".to_string()));
        }
        self.storage.delete_template(id)?;
        self.emit_event(ManagerEvent::TemplatesChanged);
        Ok(())
    }

    pub fn create_profile_from_template(
        &self,
        template_id: &str,
        custom_name: Option<String>,
    ) -> Result<Profile> {
        let tpl = self.get_template(template_id)?;
        let major = self.default_browser_major();
        let seed = rand_seed();
        let mut fp = FingerprintGenerator::generate(seed, tpl.os, major);
        fp.timezone = tpl.timezone;
        if !tpl.languages.is_empty() {
            fp.languages = tpl.languages;
        }
        fp.webrtc_mode = tpl.webrtc_mode;
        fp.canvas_mode = tpl.canvas_mode;
        fp.audio_mode = tpl.audio_mode;
        fp.client_rects_mode = tpl.client_rects_mode;

        let name = custom_name
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("{} #{}", tpl.name, seed % 10_000));

        let req = CreateProfileRequest {
            name,
            group_name: tpl.group_name,
            notes: tpl.description,
            proxy: tpl.proxy,
            fingerprint: Some(fp),
            os: tpl.os,
            seed: Some(seed),
            browser_major: Some(major),
            kernel_id: tpl.kernel_id,
            extensions: vec![],
            start_url: tpl.start_url,
        };
        let created = self.storage.create_profile(&req.into_profile(major))?;
        self.emit_event(ManagerEvent::ProfileUpserted {
            profile: created.clone(),
        });
        Ok(created)
    }

    pub fn clone_profile(&self, id: Uuid, custom_name: Option<String>) -> Result<Profile> {
        let src = self.storage.get_profile(id)?;
        let major = self.default_browser_major();
        let seed = rand_seed();
        let mut fp = FingerprintGenerator::generate(seed, src.fingerprint.os, major);
        fp.timezone = src.fingerprint.timezone;
        fp.languages = src.fingerprint.languages;
        fp.geolocation = src.fingerprint.geolocation;
        fp.webrtc_mode = src.fingerprint.webrtc_mode;
        fp.canvas_mode = src.fingerprint.canvas_mode;
        fp.audio_mode = src.fingerprint.audio_mode;
        fp.client_rects_mode = src.fingerprint.client_rects_mode;
        fp.stealth_mode = src.fingerprint.stealth_mode;

        let name = custom_name
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("{} (副本)", src.name));

        let req = CreateProfileRequest {
            name,
            group_name: src.group_name,
            notes: src.notes,
            proxy: src.proxy,
            fingerprint: Some(fp),
            os: src.fingerprint.os,
            seed: Some(seed),
            browser_major: Some(major),
            kernel_id: src.kernel_id,
            extensions: src.extensions,
            start_url: src.start_url,
        };
        let created = self.storage.create_profile(&req.into_profile(major))?;
        self.emit_event(ManagerEvent::ProfileUpserted {
            profile: created.clone(),
        });
        Ok(created)
    }

    pub async fn running_count(&self) -> usize {
        self.running.read().await.len()
    }

    /// Start an isolated Chromium instance for `id`.
    pub async fn start_profile(
        &self,
        id: Uuid,
        options: StartProfileOptions,
    ) -> Result<RuntimeProfileStatus> {
        if let Some(existing) = self.running.read().await.get(&id) {
            return Ok(existing.status.clone());
        }

        let storage = self.storage.clone();
        let scanned_once = self.kernels_scanned_once.clone();
        let events_tx = self.events_tx.clone();
        let (mut profile, kernel, kernel_path) = tokio::task::spawn_blocking(move || -> Result<_> {
            let profile = storage.get_profile(id)?;
            let kernel = resolve_kernel_with(
                &storage,
                &scanned_once,
                &events_tx,
                profile.kernel_id.as_deref(),
            )?;
            let kernel_path = PathBuf::from(&kernel.executable_path);
            if !kernel_path.exists() {
                return Err(VeilError::Launcher(format!(
                    "kernel binary not found at {}",
                    kernel_path.display()
                )));
            }
            Ok((profile, kernel, kernel_path))
        })
        .await
        .map_err(|e| VeilError::Internal(format!("blocking task join error: {e}")))??;

        // Optionally synchronize exit IP geo traits before launch (uses 15s TTL cache + concurrent probe race).
        if profile.proxy.protocol != ProxyProtocol::Direct && profile.proxy.sync_geo {
            match probe_proxy_cached(&profile.proxy).await {
                Ok(geo) => {
                    let mut fp = profile.fingerprint.clone();
                    fp.timezone = geo.timezone;
                    fp.languages = geo.languages;
                    fp.geolocation = Some(GeoLocation {
                        latitude: geo.latitude,
                        longitude: geo.longitude,
                        accuracy: 25.0,
                    });
                    let storage = self.storage.clone();
                    let update_res = tokio::task::spawn_blocking(move || {
                        storage.update_profile(
                            id,
                            UpdateProfileRequest {
                                fingerprint: Some(fp),
                                ..Default::default()
                            },
                        )
                    })
                    .await;
                    if let Ok(Ok(updated)) = update_res {
                        profile = updated.clone();
                        self.emit_event(ManagerEvent::ProfileUpserted { profile: updated });
                    }
                }
                Err(err) => {
                    warn!("geo sync probe skipped for profile {}: {}", id, err);
                }
            }
        }

        let storage = self.storage.clone();
        let profile_for_fs = profile.clone();
        let kernel_kind = kernel.kind;
        let paths = tokio::task::spawn_blocking(move || -> Result<_> {
            let paths = storage.dir_manager().ensure_profile_dirs(id)?;
            let _ = seed_browser_preferences(&paths.user_data_dir, &profile_for_fs.fingerprint);

            match kernel_kind {
                KernelKind::PatchedChromium => {
                    write_native_patch_config(
                        &paths.native_patch_config,
                        &profile_for_fs.fingerprint,
                    )?;
                }
                KernelKind::ChromiumForTesting => {
                    if profile_for_fs.fingerprint.stealth_mode == StealthMode::Spoofed {
                        write_stealth_extension(
                            &paths.runtime_ext_dir,
                            &profile_for_fs.fingerprint,
                        )?;
                    }
                }
                KernelKind::StandardChrome => {}
            }
            Ok(paths)
        })
        .await
        .map_err(|e| VeilError::Internal(format!("blocking task join error: {e}")))??;

        // Start per-profile fail-closed local proxy gateway if proxy is configured.
        let mut proxy_handle = if profile.proxy.protocol != ProxyProtocol::Direct {
            Some(LocalProxyServer::spawn(profile.proxy.clone()).await?)
        } else {
            None
        };
        let local_proxy_port = proxy_handle.as_ref().map(|h| h.port());

        // StandardChrome and ChromiumForTesting both attach CDP Emulation guard (covering timezone/locale/workers),
        // while StandardChrome also injects JS stealth via CDP in Spoofed mode because Chrome 137+ disables --load-extension.
        let inject_js_via_cdp = kernel.kind == KernelKind::StandardChrome
            && profile.fingerprint.stealth_mode == StealthMode::Spoofed;
        let needs_cdp_guard = kernel.kind != KernelKind::PatchedChromium;
        let use_cdp = options.enable_cdp || needs_cdp_guard;
        let cdp_port = if use_cdp {
            Some(allocate_ephemeral_port()?)
        } else {
            None
        };

        let effective_start_url = options
            .start_url
            .clone()
            .or_else(|| profile.start_url.clone());

        let args = build_launch_args(LaunchArgsInput {
            profile: &profile,
            user_data_dir: &paths.user_data_dir,
            runtime_ext_dir: &paths.runtime_ext_dir,
            native_patch_config: &paths.native_patch_config,
            kernel_kind: kernel.kind,
            local_proxy_port,
            cdp_port,
            options: &options,
            defer_start_url_to_cdp: needs_cdp_guard && effective_start_url.is_some(),
        });

        let mut cmd = Command::new(&kernel_path);
        cmd.args(&args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(err) => {
                if let Some(mut h) = proxy_handle.take() {
                    h.stop();
                }
                return Err(VeilError::Launcher(format!(
                    "failed to launch Chromium ({}): {err}",
                    kernel_path.display()
                )));
            }
        };

        let pid = child.id();
        let mut cdp_guard_handle: Option<CdpGuardHandle> = None;

        let mut ws_endpoint = None;
        if let Some(port) = cdp_port {
            match wait_for_cdp_endpoint(port, Duration::from_secs(12)).await {
                Ok(endpoints) => {
                    if needs_cdp_guard {
                        match spawn_cdp_stealth_guard(
                            &endpoints.browser_ws_url,
                            profile.fingerprint.clone(),
                            inject_js_via_cdp,
                            effective_start_url.clone(),
                        )
                        .await
                        {
                            Ok(guard) => cdp_guard_handle = Some(guard),
                            Err(err) => {
                                warn!("CDP stealth guard warning for {}: {err}", id);
                            }
                        }
                    }
                    if options.enable_cdp || needs_cdp_guard {
                        ws_endpoint = Some(endpoints.browser_ws_url);
                    }
                }
                Err(err) => {
                    // Cleanup child and proxy if CDP failed to initialize
                    let _ = child.kill().await;
                    let _ = child.wait().await;
                    if let Some(mut h) = proxy_handle.take() {
                        h.stop();
                    }
                    return Err(err);
                }
            }
        }

        let (kill_tx, mut kill_rx) = oneshot::channel::<oneshot::Sender<()>>();

        let status = RuntimeProfileStatus {
            profile_id: id,
            running: true,
            pid,
            local_proxy_port,
            cdp_port,
            ws_endpoint,
            started_at: Some(Utc::now()),
        };

        {
            let mut map = self.running.write().await;
            map.insert(
                id,
                RunningInstance {
                    kill_tx: Arc::new(Mutex::new(Some(kill_tx))),
                    status: status.clone(),
                },
            );
        }
        self.emit_event(ManagerEvent::ProfileStarted {
            status: status.clone(),
        });

        // Event-driven background reaper: zero polling overhead, instant exit notification.
        let running_ref = self.running.clone();
        let events_tx = self.events_tx.clone();
        tokio::spawn(async move {
            let ack = tokio::select! {
                _ = child.wait() => None,
                ack_res = &mut kill_rx => {
                    let _ = child.kill().await;
                    let _ = child.wait().await;
                    ack_res.ok()
                }
            };
            if let Some(mut g) = cdp_guard_handle.take() {
                g.stop();
            }
            if let Some(mut h) = proxy_handle.take() {
                h.stop();
            }
            let removed = running_ref.write().await.remove(&id).is_some();
            let _ = events_tx.send(ManagerEvent::ProfileStopped { profile_id: id });
            if removed {
                info!("profile {} browser exited and resources cleaned up", id);
            }
            if let Some(tx) = ack {
                let _ = tx.send(());
            }
        });

        Ok(status)
    }

    pub async fn stop_profile(&self, id: Uuid) -> Result<()> {
        let instance = self.running.write().await.remove(&id);
        let Some(inst) = instance else {
            return Ok(());
        };

        if let Some(kill_tx) = inst.kill_tx.lock().await.take() {
            let (ack_tx, ack_rx) = oneshot::channel();
            if kill_tx.send(ack_tx).is_ok() {
                let _ = tokio::time::timeout(Duration::from_secs(5), ack_rx).await;
            }
        }
        Ok(())
    }

    pub async fn batch_start_profiles(
        &self,
        ids: Vec<Uuid>,
        options: StartProfileOptions,
    ) -> Vec<BatchStartResult> {
        let sem = Arc::new(Semaphore::new(4));
        let futs = ids.into_iter().map(|id| {
            let sem = sem.clone();
            let opts = options.clone();
            async move {
                let _permit = sem.acquire_owned().await;
                match self.start_profile(id, opts).await {
                    Ok(status) => BatchStartResult {
                        profile_id: id,
                        status: Some(status),
                        error: None,
                    },
                    Err(err) => BatchStartResult {
                        profile_id: id,
                        status: None,
                        error: Some(err.to_string()),
                    },
                }
            }
        });
        join_all(futs).await
    }

    pub async fn batch_stop_profiles(&self, ids: Vec<Uuid>) -> usize {
        let active_ids: Vec<Uuid> = {
            let map = self.running.read().await;
            ids.into_iter().filter(|id| map.contains_key(id)).collect()
        };
        let count = active_ids.len();
        if count == 0 {
            return 0;
        }
        join_all(active_ids.into_iter().map(|id| self.stop_profile(id))).await;
        count
    }

    pub async fn shutdown_all(&self) -> usize {
        let ids: Vec<Uuid> = self.running.read().await.keys().copied().collect();
        self.batch_stop_profiles(ids).await
    }
}

fn kernel_signature(list: &[KernelEntry]) -> Vec<(String, String, String, bool)> {
    list.iter()
        .map(|k| {
            (
                k.id.clone(),
                k.executable_path.clone(),
                k.version.clone(),
                k.is_default,
            )
        })
        .collect()
}

fn ensure_kernels_discovered_with(
    storage: &Storage,
    scanned_once: &AtomicBool,
    events_tx: &broadcast::Sender<ManagerEvent>,
) -> Result<Vec<KernelEntry>> {
    let existing = storage.list_kernels()?;
    if !existing.is_empty() {
        return Ok(existing);
    }
    if scanned_once.swap(true, Ordering::AcqRel) {
        return Ok(existing);
    }
    rescan_kernels_with(storage, scanned_once, events_tx)
}

fn rescan_kernels_with(
    storage: &Storage,
    scanned_once: &AtomicBool,
    events_tx: &broadcast::Sender<ManagerEvent>,
) -> Result<Vec<KernelEntry>> {
    scanned_once.store(true, Ordering::Release);
    let before = storage.list_kernels()?;
    let before_sig = kernel_signature(&before);
    let has_default = before.iter().any(|k| k.is_default);

    let discovered = discover_system_kernels();
    for (idx, mut entry) in discovered.into_iter().enumerate() {
        if has_default || idx > 0 {
            entry.is_default = false;
        }
        let _ = storage.upsert_kernel(&entry);
    }

    let list = storage.list_kernels()?;
    if kernel_signature(&list) != before_sig {
        let _ = events_tx.send(ManagerEvent::KernelsChanged);
    }
    Ok(list)
}

fn resolve_kernel_with(
    storage: &Storage,
    scanned_once: &AtomicBool,
    events_tx: &broadcast::Sender<ManagerEvent>,
    kernel_id: Option<&str>,
) -> Result<KernelEntry> {
    let kernels = ensure_kernels_discovered_with(storage, scanned_once, events_tx)?;
    if let Some(id) = kernel_id {
        if let Some(found) = kernels.iter().find(|k| k.id == id) {
            return Ok(found.clone());
        }
    }
    kernels
        .iter()
        .find(|k| k.is_default)
        .cloned()
        .or_else(|| kernels.into_iter().next())
        .ok_or_else(|| {
            VeilError::Launcher(
                "no Chromium/Chrome kernel found; add one in Kernel Manager".to_string(),
            )
        })
}

fn allocate_ephemeral_port() -> Result<u16> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    Ok(listener.local_addr()?.port())
}

fn rand_seed() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};
    static COUNTER: AtomicU64 = AtomicU64::new(1);
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(1);
    nanos ^ seq.wrapping_mul(0x9e3779b97f4a7c15)
}

fn seed_browser_preferences(user_data_dir: &Path, fp: &FingerprintConfig) -> Result<()> {
    let default_dir = user_data_dir.join("Default");
    std::fs::create_dir_all(&default_dir)?;
    let prefs_path = default_dir.join("Preferences");

    let mut root: serde_json::Value = if prefs_path.exists() {
        std::fs::read_to_string(&prefs_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_else(|| serde_json::json!({}))
    } else {
        serde_json::json!({})
    };

    if !root.is_object() {
        root = serde_json::json!({});
    }

    let langs_csv = if fp.languages.is_empty() {
        "en-US,en".to_string()
    } else {
        fp.languages.join(",")
    };
    let primary = fp.languages.first().cloned().unwrap_or_else(|| "en-US".to_string());

    if let Some(obj) = root.as_object_mut() {
        let intl = obj
            .entry("intl")
            .or_insert_with(|| serde_json::json!({}));
        if let Some(intl_obj) = intl.as_object_mut() {
            intl_obj.insert("accept_languages".to_string(), serde_json::json!(langs_csv));
            intl_obj.insert("selected_languages".to_string(), serde_json::json!(langs_csv));
            intl_obj.insert("app_locale".to_string(), serde_json::json!(primary));
        }
    }

    std::fs::write(&prefs_path, serde_json::to_string(&root).unwrap_or_default())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn emits_events_and_handles_batch_stop() {
        let dir = std::env::temp_dir().join(format!("veil-mgr-test-{}", Uuid::new_v4()));
        let storage = Storage::open(&dir).unwrap();
        let manager = ProfileManager::new(storage);
        let mut rx = manager.subscribe_events();

        let created = manager
            .create_profile(CreateProfileRequest {
                name: "Test Profile".to_string(),
                group_name: "Default".to_string(),
                notes: String::new(),
                proxy: ProxyConfig::default(),
                fingerprint: None,
                os: OsType::Windows,
                seed: Some(42),
                browser_major: Some(158),
                kernel_id: None,
                extensions: vec![],
                start_url: None,
            })
            .unwrap();

        assert!(matches!(
            rx.recv().await.unwrap(),
            ManagerEvent::ProfileUpserted { profile } if profile.id == created.id
        ));

        let stopped = manager.batch_stop_profiles(vec![created.id]).await;
        assert_eq!(stopped, 0);

        manager.delete_profile(created.id).await.unwrap();
        assert!(matches!(
            rx.recv().await.unwrap(),
            ManagerEvent::ProfileDeleted { profile_id } if profile_id == created.id
        ));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn ensure_kernels_discovered_does_not_loop_or_emit_when_unchanged() {
        let dir = std::env::temp_dir().join(format!("veil-mgr-kernel-test-{}", Uuid::new_v4()));
        let storage = Storage::open(&dir).unwrap();
        let manager = ProfileManager::new(storage);
        let mut rx = manager.subscribe_events();

        let first = manager.ensure_kernels_discovered().unwrap();
        // Drain any initial event if the test machine happens to have system browsers installed.
        let mut initial_events = 0usize;
        while let Ok(ev) = rx.try_recv() {
            if matches!(ev, ManagerEvent::KernelsChanged) {
                initial_events += 1;
            }
        }
        assert!(initial_events <= 1);
        if first.is_empty() {
            assert_eq!(initial_events, 0);
        }

        // Subsequent ensure and rescan with identical kernel state must not emit KernelsChanged.
        let second = manager.ensure_kernels_discovered().unwrap();
        assert_eq!(second.len(), first.len());
        let third = manager.rescan_kernels().unwrap();
        assert_eq!(third.len(), first.len());

        let mut follow_up_events = 0usize;
        while let Ok(ev) = rx.try_recv() {
            if matches!(ev, ManagerEvent::KernelsChanged) {
                follow_up_events += 1;
            }
        }
        assert_eq!(follow_up_events, 0);

        let _ = std::fs::remove_dir_all(&dir);
    }
}

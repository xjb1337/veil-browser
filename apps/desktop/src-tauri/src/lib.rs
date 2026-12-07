use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;

use serde::Serialize;
use tauri::{Emitter, Manager, RunEvent, State};
use uuid::Uuid;
use veil_api::spawn_api_server;
use veil_core::{
    AddKernelRequest, CreateProfileRequest, CreateTemplateRequest, DetectedProxy,
    FingerprintConfig, GeoProbeResult, KernelEntry, OsType, Profile, ProfileTemplate,
    ProfileWithStatus, ProxyConfig, RuntimeProfileStatus, StartProfileOptions,
    UpdateProfileRequest, UpdateTemplateRequest,
};
use veil_launcher::{BatchStartResult, KernelDownloadStatus, ProfileManager};
use veil_storage::{default_data_dir, Storage};

pub struct AppContext {
    pub manager: Arc<ProfileManager>,
    pub api_addr: String,
    pub data_dir: String,
}

#[derive(Debug, Serialize)]
pub struct ApiInfo {
    pub api_url: String,
    pub data_dir: String,
    pub running_count: usize,
}

#[derive(Debug, Serialize)]
pub struct GeneratedFingerprintResult {
    pub fingerprint: FingerprintConfig,
    pub warnings: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct BootstrapPayload {
    pub profiles: Vec<ProfileWithStatus>,
    pub templates: Vec<ProfileTemplate>,
    pub kernels: Vec<KernelEntry>,
    pub api_info: ApiInfo,
}

fn map_err<E: std::fmt::Display>(err: E) -> String {
    err.to_string()
}

async fn run_blocking<F, T>(f: F) -> Result<T, String>
where
    F: FnOnce() -> veil_core::Result<T> + Send + 'static,
    T: Send + 'static,
{
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| format!("blocking task join error: {e}"))?
        .map_err(map_err)
}

#[tauri::command]
async fn get_api_info(ctx: State<'_, AppContext>) -> Result<ApiInfo, String> {
    Ok(ApiInfo {
        api_url: format!("http://{}", ctx.api_addr),
        data_dir: ctx.data_dir.clone(),
        running_count: ctx.manager.running_count().await,
    })
}

#[tauri::command]
async fn bootstrap_state(ctx: State<'_, AppContext>) -> Result<BootstrapPayload, String> {
    let manager = ctx.manager.clone();
    let (profiles, (templates, kernels)) = tokio::try_join!(
        async { ctx.manager.list_profiles().await.map_err(map_err) },
        run_blocking(move || {
            let templates = manager.list_templates()?;
            let kernels = manager.list_kernels()?;
            Ok((templates, kernels))
        }),
    )?;
    let running_count = ctx.manager.running_count().await;
    Ok(BootstrapPayload {
        profiles,
        templates,
        kernels,
        api_info: ApiInfo {
            api_url: format!("http://{}", ctx.api_addr),
            data_dir: ctx.data_dir.clone(),
            running_count,
        },
    })
}

#[tauri::command]
async fn batch_start_profiles(
    ctx: State<'_, AppContext>,
    ids: Vec<Uuid>,
    options: Option<StartProfileOptions>,
) -> Result<Vec<BatchStartResult>, String> {
    Ok(ctx
        .manager
        .batch_start_profiles(ids, options.unwrap_or_default())
        .await)
}

#[tauri::command]
async fn batch_stop_profiles(ctx: State<'_, AppContext>, ids: Vec<Uuid>) -> Result<usize, String> {
    Ok(ctx.manager.batch_stop_profiles(ids).await)
}

#[tauri::command]
async fn stop_all_profiles(ctx: State<'_, AppContext>) -> Result<usize, String> {
    Ok(ctx.manager.shutdown_all().await)
}

#[tauri::command]
async fn list_profiles(ctx: State<'_, AppContext>) -> Result<Vec<ProfileWithStatus>, String> {
    ctx.manager.list_profiles().await.map_err(map_err)
}

#[tauri::command]
async fn create_profile(
    ctx: State<'_, AppContext>,
    req: CreateProfileRequest,
) -> Result<Profile, String> {
    let manager = ctx.manager.clone();
    run_blocking(move || manager.create_profile(req)).await
}

#[tauri::command]
async fn update_profile(
    ctx: State<'_, AppContext>,
    id: Uuid,
    patch: UpdateProfileRequest,
) -> Result<Profile, String> {
    ctx.manager.update_profile(id, patch).await.map_err(map_err)
}

#[tauri::command]
async fn delete_profile(ctx: State<'_, AppContext>, id: Uuid) -> Result<(), String> {
    ctx.manager.delete_profile(id).await.map_err(map_err)
}

#[tauri::command]
async fn start_profile(
    ctx: State<'_, AppContext>,
    id: Uuid,
    options: Option<StartProfileOptions>,
) -> Result<RuntimeProfileStatus, String> {
    ctx.manager
        .start_profile(id, options.unwrap_or_default())
        .await
        .map_err(map_err)
}

#[tauri::command]
async fn stop_profile(ctx: State<'_, AppContext>, id: Uuid) -> Result<(), String> {
    ctx.manager.stop_profile(id).await.map_err(map_err)
}

#[tauri::command]
async fn clone_profile(
    ctx: State<'_, AppContext>,
    id: Uuid,
    name: Option<String>,
) -> Result<Profile, String> {
    let manager = ctx.manager.clone();
    run_blocking(move || manager.clone_profile(id, name)).await
}

#[tauri::command]
async fn list_templates(ctx: State<'_, AppContext>) -> Result<Vec<ProfileTemplate>, String> {
    let manager = ctx.manager.clone();
    run_blocking(move || manager.list_templates()).await
}

#[tauri::command]
async fn create_template(
    ctx: State<'_, AppContext>,
    req: CreateTemplateRequest,
) -> Result<ProfileTemplate, String> {
    let manager = ctx.manager.clone();
    run_blocking(move || manager.create_template(req)).await
}

#[tauri::command]
async fn update_template(
    ctx: State<'_, AppContext>,
    id: String,
    patch: UpdateTemplateRequest,
) -> Result<ProfileTemplate, String> {
    let manager = ctx.manager.clone();
    run_blocking(move || manager.update_template(&id, patch)).await
}

#[tauri::command]
async fn delete_template(ctx: State<'_, AppContext>, id: String) -> Result<(), String> {
    let manager = ctx.manager.clone();
    run_blocking(move || manager.delete_template(&id)).await
}

#[tauri::command]
async fn create_profile_from_template(
    ctx: State<'_, AppContext>,
    template_id: String,
    name: Option<String>,
) -> Result<Profile, String> {
    let manager = ctx.manager.clone();
    run_blocking(move || manager.create_profile_from_template(&template_id, name)).await
}

#[tauri::command]
async fn generate_fingerprint(
    ctx: State<'_, AppContext>,
    seed: Option<u64>,
    os: Option<OsType>,
    browser_major: Option<u32>,
) -> Result<GeneratedFingerprintResult, String> {
    let manager = ctx.manager.clone();
    run_blocking(move || {
        let (fingerprint, warnings) = manager.generate_fingerprint(seed, os, browser_major);
        Ok(GeneratedFingerprintResult {
            fingerprint,
            warnings,
        })
    })
    .await
}

#[tauri::command]
async fn probe_proxy(
    ctx: State<'_, AppContext>,
    proxy: ProxyConfig,
) -> Result<GeoProbeResult, String> {
    ctx.manager.probe_proxy(&proxy).await.map_err(map_err)
}

#[tauri::command]
async fn detect_local_proxies(ctx: State<'_, AppContext>) -> Result<Vec<DetectedProxy>, String> {
    Ok(ctx.manager.detect_local_proxies().await)
}

#[tauri::command]
async fn import_proxies(
    ctx: State<'_, AppContext>,
    content: String,
    filename: Option<String>,
) -> Result<Vec<DetectedProxy>, String> {
    let manager = ctx.manager.clone();
    run_blocking(move || manager.import_proxies(&content, filename.as_deref())).await
}

#[tauri::command]
async fn list_kernels(ctx: State<'_, AppContext>) -> Result<Vec<KernelEntry>, String> {
    let manager = ctx.manager.clone();
    run_blocking(move || manager.list_kernels()).await
}

#[tauri::command]
async fn add_kernel(
    ctx: State<'_, AppContext>,
    req: AddKernelRequest,
) -> Result<KernelEntry, String> {
    let manager = ctx.manager.clone();
    run_blocking(move || manager.add_kernel(req)).await
}

#[tauri::command]
async fn rescan_kernels(ctx: State<'_, AppContext>) -> Result<Vec<KernelEntry>, String> {
    let manager = ctx.manager.clone();
    run_blocking(move || manager.rescan_kernels()).await
}

#[tauri::command]
async fn set_default_kernel(ctx: State<'_, AppContext>, id: String) -> Result<(), String> {
    let manager = ctx.manager.clone();
    run_blocking(move || manager.set_default_kernel(&id)).await
}

#[tauri::command]
async fn delete_kernel(ctx: State<'_, AppContext>, id: String) -> Result<(), String> {
    let manager = ctx.manager.clone();
    run_blocking(move || manager.delete_kernel(&id)).await
}

#[tauri::command]
async fn start_cft_download(ctx: State<'_, AppContext>) -> Result<KernelDownloadStatus, String> {
    ctx.manager.start_cft_download().await.map_err(map_err)
}

#[tauri::command]
async fn get_cft_download_status(
    ctx: State<'_, AppContext>,
) -> Result<KernelDownloadStatus, String> {
    Ok(ctx.manager.get_cft_download_status().await)
}

pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let data_dir = default_data_dir();
    let storage = Storage::open(&data_dir).expect("failed to initialize Veil storage");
    let manager = Arc::new(ProfileManager::new(storage));

    let preferred = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 47890);
    let bound_addr = tauri::async_runtime::block_on(async {
        match spawn_api_server(manager.clone(), preferred).await {
            Ok(addr) => addr,
            Err(_) => {
                let fallback = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0);
                spawn_api_server(manager.clone(), fallback)
                    .await
                    .expect("failed to bind local API server")
            }
        }
    });

    let ctx = AppContext {
        manager: manager.clone(),
        api_addr: bound_addr.to_string(),
        data_dir: data_dir.display().to_string(),
    };

    let manager_for_setup = manager.clone();

    let app = tauri::Builder::default()
        .manage(ctx)
        .setup(move |app| {
            let app_handle = app.handle().clone();
            let mut rx = manager_for_setup.subscribe_events();
            let mgr_kernels = manager_for_setup.clone();

            tauri::async_runtime::spawn(async move {
                loop {
                    match rx.recv().await {
                        Ok(ev) => {
                            let _ = app_handle.emit("veil://event", &ev);
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                    }
                }
            });

            tauri::async_runtime::spawn(async move {
                let _ = tokio::task::spawn_blocking(move || {
                    let _ = mgr_kernels.ensure_kernels_discovered();
                })
                .await;
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_api_info,
            bootstrap_state,
            batch_start_profiles,
            batch_stop_profiles,
            stop_all_profiles,
            list_profiles,
            create_profile,
            update_profile,
            delete_profile,
            start_profile,
            stop_profile,
            clone_profile,
            list_templates,
            create_template,
            update_template,
            delete_template,
            create_profile_from_template,
            generate_fingerprint,
            probe_proxy,
            detect_local_proxies,
            import_proxies,
            list_kernels,
            add_kernel,
            rescan_kernels,
            set_default_kernel,
            delete_kernel,
            start_cft_download,
            get_cft_download_status,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Veil Browser desktop application");

    app.run(move |app_handle, event| {
        if let RunEvent::ExitRequested { .. } | RunEvent::Exit = event {
            let state = app_handle.state::<AppContext>();
            tauri::async_runtime::block_on(state.manager.shutdown_all());
        }
    });
}

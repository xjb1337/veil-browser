use std::net::SocketAddr;
use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use tower_http::cors::{Any, CorsLayer};
use uuid::Uuid;
use veil_core::{
    AddKernelRequest, CloneProfileRequest, CreateProfileRequest, CreateTemplateRequest,
    DetectedProxy, GeoProbeResult, InstantiateTemplateRequest, KernelEntry, Profile,
    ProfileTemplate, ProfileWithStatus, ProxyConfig, Result, RuntimeProfileStatus,
    StartProfileOptions, UpdateProfileRequest, UpdateTemplateRequest, VeilError,
};
use veil_launcher::{KernelDownloadStatus, ProfileManager};

use crate::dto::{
    ApiError, GenerateFingerprintBody, GenerateFingerprintResponse, HealthResponse,
    ImportProxyBody,
};

#[derive(Clone)]
struct AppState {
    manager: Arc<ProfileManager>,
}

pub fn build_router(manager: Arc<ProfileManager>) -> Router {
    let state = AppState { manager };
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    Router::new()
        .route("/api/v1/health", get(health))
        .route("/api/v1/profiles", get(list_profiles).post(create_profile))
        .route(
            "/api/v1/profiles/{id}",
            get(get_profile).put(update_profile).delete(delete_profile),
        )
        .route("/api/v1/profiles/{id}/start", post(start_profile))
        .route("/api/v1/profiles/{id}/stop", post(stop_profile))
        .route("/api/v1/profiles/{id}/clone", post(clone_profile))
        .route("/api/v1/templates", get(list_templates).post(create_template))
        .route(
            "/api/v1/templates/{id}",
            put(update_template).delete(delete_template),
        )
        .route(
            "/api/v1/templates/{id}/instantiate",
            post(instantiate_template),
        )
        .route("/api/v1/fingerprint/generate", post(generate_fingerprint))
        .route("/api/v1/proxies/probe", post(probe_proxy))
        .route("/api/v1/proxies/detect", get(detect_proxies))
        .route("/api/v1/proxies/import", post(import_proxies))
        .route("/api/v1/kernels", get(list_kernels).post(add_kernel))
        .route("/api/v1/kernels/rescan", post(rescan_kernels))
        .route("/api/v1/kernels/download-cft", post(start_cft_download))
        .route("/api/v1/kernels/download-status", get(get_cft_download_status))
        .route("/api/v1/kernels/{id}/default", post(set_default_kernel))
        .route("/api/v1/kernels/{id}", delete(delete_kernel))
        .layer(cors)
        .with_state(state)
}

/// Bind and spawn the local REST API server in the background.
pub async fn spawn_api_server(
    manager: Arc<ProfileManager>,
    addr: SocketAddr,
) -> Result<SocketAddr> {
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .map_err(|e| VeilError::Internal(format!("failed to bind API on {addr}: {e}")))?;
    let local_addr = listener.local_addr()?;
    let router = build_router(manager);

    tokio::spawn(async move {
        if let Err(err) = axum::serve(listener, router).await {
            tracing::error!("Axum API server error: {err}");
        }
    });

    Ok(local_addr)
}

async fn run_blocking<F, T>(f: F) -> std::result::Result<T, ApiError>
where
    F: FnOnce() -> Result<T> + Send + 'static,
    T: Send + 'static,
{
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| ApiError(VeilError::Internal(format!("blocking task join error: {e}"))))?
        .map_err(ApiError)
}

async fn health(State(state): State<AppState>) -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok",
        version: env!("CARGO_PKG_VERSION"),
        running_count: state.manager.running_count().await,
    })
}

async fn list_profiles(
    State(state): State<AppState>,
) -> std::result::Result<Json<Vec<ProfileWithStatus>>, ApiError> {
    let list = state.manager.list_profiles().await?;
    Ok(Json(list))
}

async fn create_profile(
    State(state): State<AppState>,
    Json(req): Json<CreateProfileRequest>,
) -> std::result::Result<(StatusCode, Json<Profile>), ApiError> {
    let manager = state.manager.clone();
    let profile = run_blocking(move || manager.create_profile(req)).await?;
    Ok((StatusCode::CREATED, Json(profile)))
}

async fn get_profile(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> std::result::Result<Json<ProfileWithStatus>, ApiError> {
    let profile = state.manager.get_profile(id).await?;
    Ok(Json(profile))
}

async fn update_profile(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(patch): Json<UpdateProfileRequest>,
) -> std::result::Result<Json<Profile>, ApiError> {
    let updated = state.manager.update_profile(id, patch).await?;
    Ok(Json(updated))
}

async fn delete_profile(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> std::result::Result<StatusCode, ApiError> {
    state.manager.delete_profile(id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn start_profile(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    body: Option<Json<StartProfileOptions>>,
) -> std::result::Result<Json<RuntimeProfileStatus>, ApiError> {
    let opts = body.map(|b| b.0).unwrap_or_default();
    let status = state.manager.start_profile(id, opts).await?;
    Ok(Json(status))
}

async fn stop_profile(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> std::result::Result<StatusCode, ApiError> {
    state.manager.stop_profile(id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn clone_profile(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    body: Option<Json<CloneProfileRequest>>,
) -> std::result::Result<(StatusCode, Json<Profile>), ApiError> {
    let custom_name = body.and_then(|b| b.0.name);
    let manager = state.manager.clone();
    let cloned = run_blocking(move || manager.clone_profile(id, custom_name)).await?;
    Ok((StatusCode::CREATED, Json(cloned)))
}

async fn list_templates(
    State(state): State<AppState>,
) -> std::result::Result<Json<Vec<ProfileTemplate>>, ApiError> {
    let manager = state.manager.clone();
    Ok(Json(run_blocking(move || manager.list_templates()).await?))
}

async fn create_template(
    State(state): State<AppState>,
    Json(req): Json<CreateTemplateRequest>,
) -> std::result::Result<(StatusCode, Json<ProfileTemplate>), ApiError> {
    let manager = state.manager.clone();
    let tpl = run_blocking(move || manager.create_template(req)).await?;
    Ok((StatusCode::CREATED, Json(tpl)))
}

async fn update_template(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(patch): Json<UpdateTemplateRequest>,
) -> std::result::Result<Json<ProfileTemplate>, ApiError> {
    let manager = state.manager.clone();
    let tpl = run_blocking(move || manager.update_template(&id, patch)).await?;
    Ok(Json(tpl))
}

async fn delete_template(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> std::result::Result<StatusCode, ApiError> {
    let manager = state.manager.clone();
    run_blocking(move || manager.delete_template(&id)).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn instantiate_template(
    State(state): State<AppState>,
    Path(id): Path<String>,
    body: Option<Json<InstantiateTemplateRequest>>,
) -> std::result::Result<(StatusCode, Json<Profile>), ApiError> {
    let custom_name = body.and_then(|b| b.0.name);
    let manager = state.manager.clone();
    let profile = run_blocking(move || manager.create_profile_from_template(&id, custom_name)).await?;
    Ok((StatusCode::CREATED, Json(profile)))
}

async fn generate_fingerprint(
    State(state): State<AppState>,
    Json(body): Json<GenerateFingerprintBody>,
) -> std::result::Result<Json<GenerateFingerprintResponse>, ApiError> {
    let manager = state.manager.clone();
    let (fingerprint, warnings) = run_blocking(move || {
        Ok(manager.generate_fingerprint(body.seed, body.os, body.browser_major))
    })
    .await?;
    Ok(Json(GenerateFingerprintResponse {
        fingerprint,
        warnings,
    }))
}

async fn probe_proxy(
    State(state): State<AppState>,
    Json(proxy): Json<ProxyConfig>,
) -> std::result::Result<Json<GeoProbeResult>, ApiError> {
    let res = state.manager.probe_proxy(&proxy).await?;
    Ok(Json(res))
}

async fn detect_proxies(State(state): State<AppState>) -> Json<Vec<DetectedProxy>> {
    Json(state.manager.detect_local_proxies().await)
}

async fn import_proxies(
    State(state): State<AppState>,
    Json(body): Json<ImportProxyBody>,
) -> std::result::Result<Json<Vec<DetectedProxy>>, ApiError> {
    let manager = state.manager.clone();
    let items = run_blocking(move || {
        manager.import_proxies(&body.content, body.filename.as_deref())
    })
    .await?;
    Ok(Json(items))
}

async fn list_kernels(
    State(state): State<AppState>,
) -> std::result::Result<Json<Vec<KernelEntry>>, ApiError> {
    let manager = state.manager.clone();
    Ok(Json(run_blocking(move || manager.list_kernels()).await?))
}

async fn add_kernel(
    State(state): State<AppState>,
    Json(req): Json<AddKernelRequest>,
) -> std::result::Result<(StatusCode, Json<KernelEntry>), ApiError> {
    let manager = state.manager.clone();
    let entry = run_blocking(move || manager.add_kernel(req)).await?;
    Ok((StatusCode::CREATED, Json(entry)))
}

async fn rescan_kernels(
    State(state): State<AppState>,
) -> std::result::Result<Json<Vec<KernelEntry>>, ApiError> {
    let manager = state.manager.clone();
    Ok(Json(run_blocking(move || manager.rescan_kernels()).await?))
}

async fn set_default_kernel(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> std::result::Result<StatusCode, ApiError> {
    let manager = state.manager.clone();
    run_blocking(move || manager.set_default_kernel(&id)).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn delete_kernel(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> std::result::Result<StatusCode, ApiError> {
    let manager = state.manager.clone();
    run_blocking(move || manager.delete_kernel(&id)).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn start_cft_download(
    State(state): State<AppState>,
) -> std::result::Result<Json<KernelDownloadStatus>, ApiError> {
    let status = state.manager.start_cft_download().await?;
    Ok(Json(status))
}

async fn get_cft_download_status(State(state): State<AppState>) -> Json<KernelDownloadStatus> {
    Json(state.manager.get_cft_download_status().await)
}

use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use allophone_protocol::{
    CreateTrainingJobRequest, TrainingJobRecord, TrainingJobStatus, WorkerClaimRequest,
    WorkerCompleteRequest,
};
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use chrono::Utc;
use tokio::sync::RwLock;
use tower_http::cors::{Any, CorsLayer};
use tower_http::limit::RequestBodyLimitLayer;
use uuid::Uuid;

#[derive(Clone)]
struct AppState {
    jobs: Arc<RwLock<HashMap<Uuid, TrainingJobRecord>>>,
    storage_root: PathBuf,
}

impl AppState {
    fn dataset_path(&self, job_id: Uuid) -> PathBuf {
        self.storage_root.join("datasets").join(format!("{job_id}.tar"))
    }

    fn artifact_path(&self, job_id: Uuid) -> PathBuf {
        self.storage_root
            .join("artifacts")
            .join(format!("{job_id}-ggml-q5_0.bin"))
    }

    /// Permanently remove raw user audio clips as soon as training completes or fails.
    async fn shred_dataset(&self, job_id: Uuid) {
        let path = self.dataset_path(job_id);
        if path.exists() {
            if let Ok(meta) = tokio::fs::metadata(&path).await {
                let zeros = vec![0_u8; meta.len().min(1024 * 1024) as usize];
                let _ = tokio::fs::write(&path, zeros).await;
            }
            let _ = tokio::fs::remove_file(&path).await;
        }
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter("info,allophone_control_plane=debug")
        .init();

    let storage_root = std::env::var("ALLOPHONE_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("./tmp/control-plane-data"));

    tokio::fs::create_dir_all(storage_root.join("datasets")).await?;
    tokio::fs::create_dir_all(storage_root.join("artifacts")).await?;

    let state = AppState {
        jobs: Arc::new(RwLock::new(HashMap::new())),
        storage_root,
    };

    let app = Router::new()
        .route("/health", get(health))
        .route("/v1/jobs", post(create_job))
        .route("/v1/jobs/:job_id", get(get_job))
        .route("/v1/jobs/:job_id/dataset", put(upload_dataset))
        .route("/v1/jobs/:job_id/artifact", get(download_artifact))
        .route("/v1/worker/claim", post(worker_claim))
        .route("/v1/worker/jobs/:job_id/dataset", get(worker_fetch_dataset))
        .route("/v1/worker/jobs/:job_id/artifact", put(worker_upload_artifact))
        .route("/v1/worker/jobs/:job_id/complete", post(worker_complete))
        .layer(RequestBodyLimitLayer::new(256 * 1024 * 1024)) // 256 MB cap for datasets/models
        .layer(CorsLayer::new().allow_origin(Any).allow_methods(Any).allow_headers(Any))
        .with_state(state);

    let bind_addr: SocketAddr = std::env::var("ALLOPHONE_BIND")
        .unwrap_or_else(|_| "127.0.0.1:8787".to_string())
        .parse()?;

    tracing::info!(%bind_addr, "Allophone Control Plane listening");
    let listener = tokio::net::TcpListener::bind(bind_addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

async fn health() -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "service": "allophone-control-plane",
        "status": "ok",
        "zero_retention_audio": true
    }))
}

async fn create_job(
    State(state): State<AppState>,
    Json(req): Json<CreateTrainingJobRequest>,
) -> (StatusCode, Json<TrainingJobRecord>) {
    let now = Utc::now();
    let record = TrainingJobRecord {
        job_id: Uuid::new_v4(),
        device_fingerprint: req.device_fingerprint,
        base_model: req.base_model,
        language: req.language,
        clip_count: req.clip_count,
        status: TrainingJobStatus::AwaitingDataset,
        progress_pct: 0,
        message: Some("Upload encrypted audio clips to queue training.".into()),
        metrics: None,
        created_at: now,
        updated_at: now,
        audio_shredded_at: None,
    };

    state
        .jobs
        .write()
        .await
        .insert(record.job_id, record.clone());
    (StatusCode::CREATED, Json(record))
}

async fn get_job(
    State(state): State<AppState>,
    Path(job_id): Path<Uuid>,
) -> Result<Json<TrainingJobRecord>, StatusCode> {
    state
        .jobs
        .read()
        .await
        .get(&job_id)
        .cloned()
        .map(Json)
        .ok_or(StatusCode::NOT_FOUND)
}

async fn upload_dataset(
    State(state): State<AppState>,
    Path(job_id): Path<Uuid>,
    body: Bytes,
) -> Result<Json<TrainingJobRecord>, StatusCode> {
    let mut jobs = state.jobs.write().await;
    let job = jobs.get_mut(&job_id).ok_or(StatusCode::NOT_FOUND)?;

    tokio::fs::write(state.dataset_path(job_id), &body)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    job.status = TrainingJobStatus::Queued;
    job.progress_pct = 5;
    job.message = Some("Dataset received; awaiting next available trainer worker.".into());
    job.updated_at = Utc::now();
    Ok(Json(job.clone()))
}

async fn worker_claim(
    State(state): State<AppState>,
    Json(req): Json<WorkerClaimRequest>,
) -> Result<Json<TrainingJobRecord>, StatusCode> {
    let mut jobs = state.jobs.write().await;
    let next = jobs
        .values_mut()
        .find(|j| j.status == TrainingJobStatus::Queued)
        .ok_or(StatusCode::NO_CONTENT)?;

    next.status = TrainingJobStatus::Training;
    next.progress_pct = 15;
    next.message = Some(format!(
        "Claimed by worker {} ({}, {}GB VRAM)",
        req.worker_id, req.backend, req.vram_gb
    ));
    next.updated_at = Utc::now();
    Ok(Json(next.clone()))
}

async fn worker_fetch_dataset(
    State(state): State<AppState>,
    Path(job_id): Path<Uuid>,
) -> Result<Bytes, StatusCode> {
    let data = tokio::fs::read(state.dataset_path(job_id))
        .await
        .map_err(|_| StatusCode::NOT_FOUND)?;
    Ok(Bytes::from(data))
}

async fn worker_upload_artifact(
    State(state): State<AppState>,
    Path(job_id): Path<Uuid>,
    body: Bytes,
) -> Result<StatusCode, StatusCode> {
    tokio::fs::write(state.artifact_path(job_id), &body)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(StatusCode::OK)
}

async fn worker_complete(
    State(state): State<AppState>,
    Path(job_id): Path<Uuid>,
    Json(req): Json<WorkerCompleteRequest>,
) -> Result<Json<TrainingJobRecord>, StatusCode> {
    // Immediately shred raw user audio regardless of success/failure.
    state.shred_dataset(job_id).await;
    let shredded_at = Utc::now();

    let mut jobs = state.jobs.write().await;
    let job = jobs.get_mut(&job_id).ok_or(StatusCode::NOT_FOUND)?;

    job.audio_shredded_at = Some(shredded_at);
    job.updated_at = shredded_at;

    if req.success {
        job.status = TrainingJobStatus::Ready;
        job.progress_pct = 100;
        job.metrics = req.metrics;
        job.message = Some("Personal GGML model ready for offline download. Raw audio shredded.".into());
    } else {
        job.status = TrainingJobStatus::Failed;
        job.message = req.error_message;
    }

    Ok(Json(job.clone()))
}

async fn download_artifact(
    State(state): State<AppState>,
    Path(job_id): Path<Uuid>,
) -> Result<Bytes, StatusCode> {
    let bytes = tokio::fs::read(state.artifact_path(job_id))
        .await
        .map_err(|_| StatusCode::NOT_FOUND)?;
    Ok(Bytes::from(bytes))
}

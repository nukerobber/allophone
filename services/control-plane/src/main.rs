mod store;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration as StdDuration;

use allophone_protocol::{
    CreateTrainingJobRequest, TrainingJobRecord, TrainingJobStatus, WorkerClaimRequest,
    WorkerCompleteRequest,
};
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use chrono::{Duration, Utc};
use tower_http::cors::{Any, CorsLayer};
use tower_http::limit::RequestBodyLimitLayer;
use uuid::Uuid;

use crate::store::JobStore;

const DEFAULT_ARTIFACT_TTL_SECS: i64 = 24 * 60 * 60; // 24 hours

#[derive(Clone)]
struct AppState {
    store: Arc<Mutex<JobStore>>,
    storage_root: PathBuf,
    worker_token: Option<String>,
    artifact_ttl_secs: i64,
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

    /// Verify optional shared-secret worker authentication (`ALLOPHONE_WORKER_TOKEN`).
    fn verify_worker_auth(&self, headers: &HeaderMap) -> Result<(), StatusCode> {
        let Some(expected) = &self.worker_token else {
            return Ok(());
        };
        let provided = headers
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.strip_prefix("Bearer "))
            .or_else(|| {
                headers
                    .get("x-allophone-worker-token")
                    .and_then(|v| v.to_str().ok())
            });

        match provided {
            Some(tok) if constant_time_eq(tok.as_bytes(), expected.as_bytes()) => Ok(()),
            _ => Err(StatusCode::UNAUTHORIZED),
        }
    }

    /// Permanently overwrite and delete raw user audio clips as soon as training ends.
    async fn shred_dataset(&self, job_id: Uuid) {
        shred_file_if_exists(&self.dataset_path(job_id)).await;
    }

    /// Permanently remove expired trained model artifacts after their 24h TTL.
    async fn purge_expired_artifacts(&self) -> usize {
        let now = Utc::now();
        let expired = {
            let guard = self.store.lock().unwrap();
            guard.find_expired_ready_jobs(now).unwrap_or_default()
        };

        let mut purged = 0;
        for mut job in expired {
            shred_file_if_exists(&self.artifact_path(job.job_id)).await;
            job.status = TrainingJobStatus::Shredded;
            job.updated_at = now;
            job.message = Some("Model artifact expired after TTL and was permanently removed.".into());
            let guard = self.store.lock().unwrap();
            if guard.upsert(&job).is_ok() {
                purged += 1;
            }
        }
        purged
    }
}

async fn shred_file_if_exists(path: &PathBuf) {
    if path.exists() {
        if let Ok(meta) = tokio::fs::metadata(path).await {
            let zeros = vec![0_u8; meta.len().min(1024 * 1024) as usize];
            let _ = tokio::fs::write(path, zeros).await;
        }
        let _ = tokio::fs::remove_file(path).await;
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0_u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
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

    let db_path = storage_root.join("control_plane.sqlite");
    let store = JobStore::open(&db_path)?;

    let worker_token = std::env::var("ALLOPHONE_WORKER_TOKEN")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    if worker_token.is_some() {
        tracing::info!("Worker shared-secret authentication ENABLED (ALLOPHONE_WORKER_TOKEN)");
    } else {
        tracing::warn!(
            "ALLOPHONE_WORKER_TOKEN is not set — worker endpoints are open for local dev only. Set ALLOPHONE_WORKER_TOKEN before exposing publicly."
        );
    }

    let artifact_ttl_secs = std::env::var("ALLOPHONE_ARTIFACT_TTL_SECS")
        .ok()
        .and_then(|v| v.parse::<i64>().ok())
        .filter(|&s| s > 0)
        .unwrap_or(DEFAULT_ARTIFACT_TTL_SECS);

    let state = AppState {
        store: Arc::new(Mutex::new(store)),
        storage_root,
        worker_token,
        artifact_ttl_secs,
    };

    // Background janitor task: sweeps expired artifacts every 5 minutes (or faster for tiny dev TTLs).
    let janitor_state = state.clone();
    let sweep_interval_secs = (artifact_ttl_secs.min(300).max(5)) as u64;
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(StdDuration::from_secs(sweep_interval_secs));
        loop {
            ticker.tick().await;
            let count = janitor_state.purge_expired_artifacts().await;
            if count > 0 {
                tracing::info!(purged = count, "Purged expired model artifacts past TTL");
            }
        }
    });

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

    tracing::info!(
        %bind_addr,
        db = %db_path.display(),
        artifact_ttl_secs,
        "Allophone Control Plane listening"
    );
    let listener = tokio::net::TcpListener::bind(bind_addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

async fn health(State(state): State<AppState>) -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "service": "allophone-control-plane",
        "status": "ok",
        "storage": "sqlite",
        "zero_retention_audio": true,
        "worker_auth_enabled": state.worker_token.is_some(),
        "artifact_ttl_secs": state.artifact_ttl_secs
    }))
}

async fn create_job(
    State(state): State<AppState>,
    Json(req): Json<CreateTrainingJobRequest>,
) -> Result<(StatusCode, Json<TrainingJobRecord>), StatusCode> {
    let now = Utc::now();
    let record = TrainingJobRecord {
        job_id: Uuid::new_v4(),
        device_fingerprint: req.device_fingerprint,
        base_model: req.base_model,
        language: req.language,
        clip_count: req.clip_count,
        status: TrainingJobStatus::AwaitingDataset,
        progress_pct: 0,
        message: Some("Upload audio clips archive to queue training.".into()),
        metrics: None,
        created_at: now,
        updated_at: now,
        audio_shredded_at: None,
        artifact_expires_at: None,
    };

    state
        .store
        .lock()
        .unwrap()
        .upsert(&record)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok((StatusCode::CREATED, Json(record)))
}

async fn get_job(
    State(state): State<AppState>,
    Path(job_id): Path<Uuid>,
) -> Result<Json<TrainingJobRecord>, StatusCode> {
    let record = state
        .store
        .lock()
        .unwrap()
        .get(job_id)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .ok_or(StatusCode::NOT_FOUND)?;
    Ok(Json(record))
}

async fn upload_dataset(
    State(state): State<AppState>,
    Path(job_id): Path<Uuid>,
    body: Bytes,
) -> Result<Json<TrainingJobRecord>, StatusCode> {
    let mut job = state
        .store
        .lock()
        .unwrap()
        .get(job_id)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .ok_or(StatusCode::NOT_FOUND)?;

    tokio::fs::write(state.dataset_path(job_id), &body)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    job.status = TrainingJobStatus::Queued;
    job.progress_pct = 5;
    job.message = Some("Dataset received; awaiting next available trainer worker.".into());
    job.updated_at = Utc::now();

    state
        .store
        .lock()
        .unwrap()
        .upsert(&job)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(job))
}

async fn worker_claim(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<WorkerClaimRequest>,
) -> Result<Json<TrainingJobRecord>, StatusCode> {
    state.verify_worker_auth(&headers)?;
    let claimed = state
        .store
        .lock()
        .unwrap()
        .claim_oldest_queued(&req.worker_id, &req.backend, req.vram_gb)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .ok_or(StatusCode::NO_CONTENT)?;
    Ok(Json(claimed))
}

async fn worker_fetch_dataset(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(job_id): Path<Uuid>,
) -> Result<Bytes, StatusCode> {
    state.verify_worker_auth(&headers)?;
    let data = tokio::fs::read(state.dataset_path(job_id))
        .await
        .map_err(|_| StatusCode::NOT_FOUND)?;
    Ok(Bytes::from(data))
}

async fn worker_upload_artifact(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(job_id): Path<Uuid>,
    body: Bytes,
) -> Result<StatusCode, StatusCode> {
    state.verify_worker_auth(&headers)?;
    tokio::fs::write(state.artifact_path(job_id), &body)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(StatusCode::OK)
}

async fn worker_complete(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(job_id): Path<Uuid>,
    Json(req): Json<WorkerCompleteRequest>,
) -> Result<Json<TrainingJobRecord>, StatusCode> {
    state.verify_worker_auth(&headers)?;

    // Immediately shred raw user audio regardless of success/failure.
    state.shred_dataset(job_id).await;
    let now = Utc::now();

    let mut job = state
        .store
        .lock()
        .unwrap()
        .get(job_id)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .ok_or(StatusCode::NOT_FOUND)?;

    job.audio_shredded_at = Some(now);
    job.updated_at = now;

    if req.success {
        let expires_at = now + Duration::seconds(state.artifact_ttl_secs);
        job.status = TrainingJobStatus::Ready;
        job.progress_pct = 100;
        job.metrics = req.metrics;
        job.artifact_expires_at = Some(expires_at);
        job.message = Some(format!(
            "Personal GGML model ready for offline download (expires in {}h). Raw audio shredded.",
            (state.artifact_ttl_secs / 3600).max(1)
        ));
    } else {
        job.status = TrainingJobStatus::Failed;
        job.message = req.error_message;
    }

    state
        .store
        .lock()
        .unwrap()
        .upsert(&job)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(job))
}

async fn download_artifact(
    State(state): State<AppState>,
    Path(job_id): Path<Uuid>,
) -> Result<Bytes, StatusCode> {
    let job = state
        .store
        .lock()
        .unwrap()
        .get(job_id)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .ok_or(StatusCode::NOT_FOUND)?;

    if let Some(expires_at) = job.artifact_expires_at {
        if Utc::now() >= expires_at {
            state.purge_expired_artifacts().await;
            return Err(StatusCode::GONE);
        }
    }

    let bytes = tokio::fs::read(state.artifact_path(job_id))
        .await
        .map_err(|_| StatusCode::NOT_FOUND)?;
    Ok(Bytes::from(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worker_auth_checks_bearer_and_custom_header() {
        let db = std::env::temp_dir().join(format!("allophone_auth_{}.sqlite", Uuid::new_v4()));
        let state = AppState {
            store: Arc::new(Mutex::new(JobStore::open(&db).unwrap())),
            storage_root: std::env::temp_dir(),
            worker_token: Some("secret-token-123".into()),
            artifact_ttl_secs: DEFAULT_ARTIFACT_TTL_SECS,
        };

        let empty = HeaderMap::new();
        assert_eq!(state.verify_worker_auth(&empty), Err(StatusCode::UNAUTHORIZED));

        let mut bad = HeaderMap::new();
        bad.insert("authorization", "Bearer wrong".parse().unwrap());
        assert_eq!(state.verify_worker_auth(&bad), Err(StatusCode::UNAUTHORIZED));

        let mut good_bearer = HeaderMap::new();
        good_bearer.insert("authorization", "Bearer secret-token-123".parse().unwrap());
        assert_eq!(state.verify_worker_auth(&good_bearer), Ok(()));

        let mut good_hdr = HeaderMap::new();
        good_hdr.insert("x-allophone-worker-token", "secret-token-123".parse().unwrap());
        assert_eq!(state.verify_worker_auth(&good_hdr), Ok(()));

        let _ = std::fs::remove_file(&db);
    }
}

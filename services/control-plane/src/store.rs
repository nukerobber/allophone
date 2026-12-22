use std::path::Path;

use allophone_protocol::{TrainingJobRecord, TrainingJobStatus};
use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

/// Persistent SQLite job store for the Allophone Control Plane.
/// Survives restarts without losing queued or completed training jobs.
pub struct JobStore {
    conn: Connection,
}

impl JobStore {
    pub fn open(db_path: &Path) -> Result<Self> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(db_path)
            .with_context(|| format!("Failed to open Control Plane DB at {}", db_path.display()))?;
        let store = Self { conn };
        store.init_schema()?;
        store.recover_interrupted_jobs()?;
        Ok(store)
    }

    fn init_schema(&self) -> Result<()> {
        self.conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            CREATE TABLE IF NOT EXISTS jobs (
                job_id TEXT PRIMARY KEY,
                status TEXT NOT NULL,
                record_json TEXT NOT NULL,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                artifact_expires_at TEXT
            );
            CREATE INDEX IF NOT EXISTS idx_jobs_status_created
                ON jobs (status, created_at);
            CREATE INDEX IF NOT EXISTS idx_jobs_expires
                ON jobs (artifact_expires_at);
            ",
        )?;
        Ok(())
    }

    /// Re-queue any job that was mid-training when the server restarted.
    fn recover_interrupted_jobs(&self) -> Result<()> {
        let mut stmt = self
            .conn
            .prepare("SELECT record_json FROM jobs WHERE status IN ('training', 'converting')")?;
        let rows: Vec<TrainingJobRecord> = stmt
            .query_map([], |r| r.get::<_, String>(0))?
            .filter_map(|r| r.ok())
            .filter_map(|raw| serde_json::from_str::<TrainingJobRecord>(&raw).ok())
            .collect();

        for mut job in rows {
            job.status = TrainingJobStatus::Queued;
            job.progress_pct = 5;
            job.message = Some("Recovered after Control Plane restart; re-queued for worker.".into());
            job.updated_at = Utc::now();
            self.upsert(&job)?;
        }
        Ok(())
    }

    pub fn upsert(&self, job: &TrainingJobRecord) -> Result<()> {
        let status_str = status_key(job.status);
        let json = serde_json::to_string(job)?;
        let expires = job.artifact_expires_at.map(|dt| dt.to_rfc3339());
        self.conn.execute(
            "INSERT INTO jobs (job_id, status, record_json, created_at, updated_at, artifact_expires_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(job_id) DO UPDATE SET
                 status = excluded.status,
                 record_json = excluded.record_json,
                 updated_at = excluded.updated_at,
                 artifact_expires_at = excluded.artifact_expires_at",
            params![
                job.job_id.to_string(),
                status_str,
                json,
                job.created_at.to_rfc3339(),
                job.updated_at.to_rfc3339(),
                expires,
            ],
        )?;
        Ok(())
    }

    pub fn get(&self, job_id: Uuid) -> Result<Option<TrainingJobRecord>> {
        let raw: Option<String> = self
            .conn
            .query_row(
                "SELECT record_json FROM jobs WHERE job_id = ?1",
                params![job_id.to_string()],
                |r| r.get(0),
            )
            .optional()?;
        match raw {
            Some(s) => Ok(Some(serde_json::from_str(&s)?)),
            None => Ok(None),
        }
    }

    /// Claim the oldest `queued` job atomically.
    pub fn claim_oldest_queued(
        &self,
        worker_id: &str,
        backend: &str,
        vram_gb: u32,
    ) -> Result<Option<TrainingJobRecord>> {
        let raw: Option<String> = self
            .conn
            .query_row(
                "SELECT record_json FROM jobs WHERE status = 'queued' ORDER BY created_at ASC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .optional()?;
        let Some(s) = raw else {
            return Ok(None);
        };
        let mut job: TrainingJobRecord = serde_json::from_str(&s)?;
        job.status = TrainingJobStatus::Training;
        job.progress_pct = 15;
        job.message = Some(format!(
            "Claimed by worker {worker_id} ({backend}, {vram_gb}GB VRAM)"
        ));
        job.updated_at = Utc::now();
        self.upsert(&job)?;
        Ok(Some(job))
    }

    /// Return all `ready` jobs whose `artifact_expires_at <= now`.
    pub fn find_expired_ready_jobs(&self, now: DateTime<Utc>) -> Result<Vec<TrainingJobRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT record_json FROM jobs
             WHERE status = 'ready' AND artifact_expires_at IS NOT NULL AND artifact_expires_at <= ?1",
        )?;
        let expired = stmt
            .query_map(params![now.to_rfc3339()], |r| r.get::<_, String>(0))?
            .filter_map(|r| r.ok())
            .filter_map(|raw| serde_json::from_str::<TrainingJobRecord>(&raw).ok())
            .collect();
        Ok(expired)
    }
}

fn status_key(status: TrainingJobStatus) -> &'static str {
    match status {
        TrainingJobStatus::AwaitingDataset => "awaiting_dataset",
        TrainingJobStatus::Queued => "queued",
        TrainingJobStatus::Training => "training",
        TrainingJobStatus::Converting => "converting",
        TrainingJobStatus::Ready => "ready",
        TrainingJobStatus::Failed => "failed",
        TrainingJobStatus::Shredded => "shredded",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use allophone_protocol::BaseWhisperModel;
    use chrono::Duration;

    #[test]
    fn persists_jobs_across_reopen_and_recovers_interrupted_training() {
        let db = std::env::temp_dir().join(format!("allophone_cp_test_{}.sqlite", Uuid::new_v4()));
        let now = Utc::now();
        let job_id = Uuid::new_v4();

        {
            let store = JobStore::open(&db).unwrap();
            let job = TrainingJobRecord {
                job_id,
                device_fingerprint: "anon-test".into(),
                base_model: BaseWhisperModel::Small,
                language: "en".into(),
                clip_count: 10,
                status: TrainingJobStatus::Queued,
                progress_pct: 5,
                message: None,
                metrics: None,
                created_at: now,
                updated_at: now,
                audio_shredded_at: None,
                artifact_expires_at: None,
            };
            store.upsert(&job).unwrap();
            let claimed = store.claim_oldest_queued("w1", "rocm", 8).unwrap().unwrap();
            assert_eq!(claimed.status, TrainingJobStatus::Training);
        }

        // Reopen DB (simulating Control Plane restart) -> interrupted Training job must recover to Queued.
        {
            let store = JobStore::open(&db).unwrap();
            let loaded = store.get(job_id).unwrap().unwrap();
            assert_eq!(loaded.status, TrainingJobStatus::Queued);
        }

        let _ = std::fs::remove_file(&db);
    }

    #[test]
    fn finds_expired_ready_artifacts_by_ttl() {
        let db = std::env::temp_dir().join(format!("allophone_cp_ttl_{}.sqlite", Uuid::new_v4()));
        let store = JobStore::open(&db).unwrap();
        let now = Utc::now();
        let job = TrainingJobRecord {
            job_id: Uuid::new_v4(),
            device_fingerprint: "anon-ttl".into(),
            base_model: BaseWhisperModel::Base,
            language: "en".into(),
            clip_count: 8,
            status: TrainingJobStatus::Ready,
            progress_pct: 100,
            message: None,
            metrics: None,
            created_at: now - Duration::hours(25),
            updated_at: now - Duration::hours(25),
            audio_shredded_at: Some(now - Duration::hours(25)),
            artifact_expires_at: Some(now - Duration::hours(1)),
        };
        store.upsert(&job).unwrap();

        let expired = store.find_expired_ready_jobs(now).unwrap();
        assert_eq!(expired.len(), 1);
        assert_eq!(expired[0].job_id, job.job_id);
        let _ = std::fs::remove_file(&db);
    }
}

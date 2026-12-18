use crate::workflow::{now, AppResult};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::Store;

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct JobRecord {
    pub id: String,
    pub project_id: String,
    pub workflow_id: String,
    pub node_id: Option<String>,
    pub shot_id: Option<String>,
    pub kind: String,
    pub external_id: Option<String>,
    pub status: String,
    pub progress: f64,
    pub stage_message: String,
    pub input_snapshot: Value,
    pub output_asset_ids: Vec<String>,
    pub error_message: String,
    pub created_at: u64,
    pub updated_at: u64,
    pub finished_at: Option<u64>,
}

fn row_to_job(row: &rusqlite::Row<'_>) -> rusqlite::Result<JobRecord> {
    let input_json: String = row.get(10)?;
    let outputs_json: String = row.get(11)?;
    Ok(JobRecord {
        id: row.get(0)?,
        project_id: row.get(1)?,
        workflow_id: row.get(2)?,
        node_id: row.get(3)?,
        shot_id: row.get(4)?,
        kind: row.get(5)?,
        external_id: row.get(6)?,
        status: row.get(7)?,
        progress: row.get(8)?,
        stage_message: row.get(9)?,
        input_snapshot: serde_json::from_str(&input_json).unwrap_or_default(),
        output_asset_ids: serde_json::from_str(&outputs_json).unwrap_or_default(),
        error_message: row.get(12)?,
        created_at: row.get::<_, i64>(13)?.max(0) as u64,
        updated_at: row.get::<_, i64>(14)?.max(0) as u64,
        finished_at: row.get::<_, Option<i64>>(15)?.map(|v| v.max(0) as u64),
    })
}

impl Store {
    pub fn recover_unfinished_jobs(&self) -> AppResult<()> {
        let ts = now() as i64;
        let conn = self.db()?;
        // Jobs without a pollable external ID cannot be safely resumed after a crash.
        conn.execute(
            "UPDATE jobs
             SET status='unknown',
                 stage_message='应用退出，无法确认任务结果；请核实后再手动重跑',
                 updated_at=?1,
                 finished_at=?1
             WHERE status IN ('running', 'queued')
               AND (external_id IS NULL OR external_id = '')",
            [ts],
        )
        .map_err(|e| e.to_string())?;
        // Pollable ComfyUI jobs return to queued state for history reconciliation.
        conn.execute(
            "UPDATE jobs
             SET status='queued',
                 stage_message='等待重新同步外部任务状态',
                 updated_at=?1
             WHERE status = 'running'
               AND external_id IS NOT NULL
               AND external_id != ''",
            [ts],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn save_job(&self, job: &JobRecord) -> AppResult<()> {
        let input_json = serde_json::to_string(&job.input_snapshot).map_err(|e| e.to_string())?;
        let outputs_json =
            serde_json::to_string(&job.output_asset_ids).map_err(|e| e.to_string())?;
        self.db()?
            .execute(
                "INSERT INTO jobs(id, project_id, workflow_id, node_id, shot_id, kind, external_id, status, progress, stage_message, input_snapshot_json, output_asset_ids_json, error_message, created_at, updated_at, finished_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)
                 ON CONFLICT(id) DO UPDATE SET
                   external_id=excluded.external_id,
                   status=excluded.status,
                   progress=excluded.progress,
                   stage_message=excluded.stage_message,
                   output_asset_ids_json=excluded.output_asset_ids_json,
                   error_message=excluded.error_message,
                   updated_at=excluded.updated_at,
                   finished_at=excluded.finished_at",
                params![
                    job.id,
                    job.project_id,
                    job.workflow_id,
                    job.node_id,
                    job.shot_id,
                    job.kind,
                    job.external_id,
                    job.status,
                    job.progress.clamp(0.0, 1.0),
                    job.stage_message,
                    input_json,
                    outputs_json,
                    job.error_message,
                    job.created_at as i64,
                    job.updated_at as i64,
                    job.finished_at.map(|v| v as i64),
                ],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn get_job(&self, id: &str) -> AppResult<Option<JobRecord>> {
        self.db()?
            .query_row(
                "SELECT id, project_id, workflow_id, node_id, shot_id, kind, external_id, status, progress, stage_message, input_snapshot_json, output_asset_ids_json, error_message, created_at, updated_at, finished_at
                 FROM jobs WHERE id=?1",
                [id],
                row_to_job,
            )
            .optional()
            .map_err(|e| e.to_string())
    }

    pub fn list_jobs(&self, project_id: &str) -> AppResult<Vec<JobRecord>> {
        let conn = self.db()?;
        let mut stmt = conn
            .prepare(
                "SELECT id, project_id, workflow_id, node_id, shot_id, kind, external_id, status, progress, stage_message, input_snapshot_json, output_asset_ids_json, error_message, created_at, updated_at, finished_at
                 FROM jobs WHERE project_id=?1 ORDER BY updated_at DESC LIMIT 200",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([project_id], row_to_job)
            .map_err(|e| e.to_string())?;
        rows.map(|r| r.map_err(|e| e.to_string())).collect()
    }
}

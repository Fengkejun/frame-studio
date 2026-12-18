use super::types::*;
use rusqlite::{params, Connection, OptionalExtension};
use std::{
    path::Path,
    sync::{Mutex, MutexGuard},
};

pub struct Store(pub Mutex<Connection>);
impl Store {
    pub fn open(path: &Path) -> AppResult<Self> {
        let c = Connection::open(path).map_err(|e| format!("无法打开项目数据库：{e}"))?;
        c.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;
            CREATE TABLE IF NOT EXISTS workflows(id TEXT PRIMARY KEY, json TEXT NOT NULL, updated_at INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS providers(id TEXT PRIMARY KEY, json TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS runs(id TEXT PRIMARY KEY, workflow_id TEXT NOT NULL, json TEXT NOT NULL, started_at INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS comfy_jobs(prompt_id TEXT PRIMARY KEY, workflow_id TEXT NOT NULL, shot_id TEXT NOT NULL, json TEXT NOT NULL, updated_at INTEGER NOT NULL);
            CREATE INDEX IF NOT EXISTS comfy_jobs_workflow_updated ON comfy_jobs(workflow_id, updated_at DESC);
            PRAGMA user_version=3;").map_err(|e| e.to_string())?;
        let store = Self(Mutex::new(c));
        // A text request has no pollable provider task ID. Never resubmit after a crash.
        for mut run in store.runs(None)? {
            if run.status == "running" || run.status == "queued" {
                run.status = "interrupted".into();
                run.finished_at = Some(now());
                for n in &mut run.nodes {
                    if n.status == "running" {
                        n.status = "unknown".into();
                        n.message = "应用退出，无法确认请求结果；检查服务端后再手动重跑".into();
                    } else if n.status == "pending" {
                        n.status = "skipped".into();
                    }
                }
                store.save_run(&run)?;
            }
        }
        Ok(store)
    }
    pub fn db(&self) -> AppResult<MutexGuard<'_, Connection>> {
        self.0.lock().map_err(|_| "数据库锁不可用".into())
    }
    pub fn save_setting(&self, key: &str, value: &str) -> AppResult<()> {
        self.db()?
            .execute(
                "INSERT INTO settings(key,value) VALUES (?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
                params![key, value],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    pub fn setting(&self, key: &str) -> AppResult<Option<String>> {
        self.db()?
            .query_row("SELECT value FROM settings WHERE key=?1", [key], |row| {
                row.get(0)
            })
            .optional()
            .map_err(|e| e.to_string())
    }
    pub fn workflows(&self) -> AppResult<Vec<Workflow>> {
        let c = self.db()?;
        let mut s = c
            .prepare("SELECT json FROM workflows ORDER BY updated_at DESC")
            .map_err(|e| e.to_string())?;
        let rows = s
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        rows.map(|r| {
            serde_json::from_str(&r.map_err(|e| e.to_string())?).map_err(|e| e.to_string())
        })
        .collect()
    }
    pub fn save_workflow(&self, w: &Workflow) -> AppResult<()> {
        validate_graph(w, false)?;
        self.db()?.execute("INSERT INTO workflows VALUES (?1,?2,?3) ON CONFLICT(id) DO UPDATE SET json=excluded.json, updated_at=excluded.updated_at", params![w.id, serde_json::to_string(w).map_err(|e|e.to_string())?, w.updated_at]).map_err(|e|e.to_string())?;
        Ok(())
    }
    pub fn providers(&self) -> AppResult<Vec<Provider>> {
        let c = self.db()?;
        let mut s = c
            .prepare("SELECT json FROM providers ORDER BY rowid")
            .map_err(|e| e.to_string())?;
        let rows = s
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        rows.map(|r| {
            serde_json::from_str(&r.map_err(|e| e.to_string())?).map_err(|e| e.to_string())
        })
        .collect()
    }
    pub fn provider(&self, id: &str) -> AppResult<Provider> {
        self.providers()?
            .into_iter()
            .find(|p| p.id == id)
            .ok_or("模型连接不存在".into())
    }
    pub fn save_provider(&self, p: &Provider) -> AppResult<()> {
        self.db()?.execute("INSERT INTO providers VALUES (?1,?2) ON CONFLICT(id) DO UPDATE SET json=excluded.json", params![p.id, serde_json::to_string(p).map_err(|e|e.to_string())?]).map_err(|e|e.to_string())?;
        Ok(())
    }
    pub fn save_comfy_job(
        &self,
        workflow_id: &str,
        shot_id: &str,
        job: &super::comfyui::ComfyJob,
    ) -> AppResult<()> {
        self.db()?.execute(
            "INSERT INTO comfy_jobs(prompt_id,workflow_id,shot_id,json,updated_at) VALUES (?1,?2,?3,?4,?5) ON CONFLICT(prompt_id) DO UPDATE SET json=excluded.json, updated_at=excluded.updated_at",
            params![job.prompt_id, workflow_id, shot_id, serde_json::to_string(job).map_err(|e| e.to_string())?, now() as i64],
        ).map_err(|e| e.to_string())?;
        Ok(())
    }
    pub fn comfy_jobs(&self, workflow_id: &str) -> AppResult<Vec<super::comfyui::ComfyJobRecord>> {
        let c = self.db()?;
        let mut s = c.prepare("SELECT workflow_id,shot_id,json FROM comfy_jobs WHERE workflow_id=?1 ORDER BY updated_at DESC").map_err(|e| e.to_string())?;
        let rows = s
            .query_map([workflow_id], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        rows.map(|row| {
            let (workflow_id, shot_id, json) = row.map_err(|e| e.to_string())?;
            let job = serde_json::from_str(&json).map_err(|e| e.to_string())?;
            Ok(super::comfyui::ComfyJobRecord {
                workflow_id,
                shot_id,
                job,
            })
        })
        .collect()
    }
    pub fn comfy_job(
        &self,
        prompt_id: &str,
    ) -> AppResult<(String, String, super::comfyui::ComfyJob)> {
        let row: Option<(String, String, String)> = self
            .db()?
            .query_row(
                "SELECT workflow_id,shot_id,json FROM comfy_jobs WHERE prompt_id=?1",
                [prompt_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        let (workflow_id, shot_id, json) = row.ok_or("没有找到此 ComfyUI 任务")?;
        let job = serde_json::from_str(&json).map_err(|e| e.to_string())?;
        Ok((workflow_id, shot_id, job))
    }
    pub fn save_run(&self, r: &RunRecord) -> AppResult<()> {
        self.db()?.execute("INSERT INTO runs VALUES (?1,?2,?3,?4) ON CONFLICT(id) DO UPDATE SET json=excluded.json",params![r.id,r.workflow_id,serde_json::to_string(r).map_err(|e|e.to_string())?,r.started_at]).map_err(|e|e.to_string())?;
        Ok(())
    }
    pub fn run(&self, id: &str) -> AppResult<RunRecord> {
        let json: Option<String> = self
            .db()?
            .query_row("SELECT json FROM runs WHERE id=?1", [id], |r| r.get(0))
            .optional()
            .map_err(|e| e.to_string())?;
        serde_json::from_str(&json.ok_or("运行记录不存在")?).map_err(|e| e.to_string())
    }
    pub fn runs(&self, workflow_id: Option<&str>) -> AppResult<Vec<RunRecord>> {
        let c = self.db()?;
        let mut s=c.prepare("SELECT json FROM runs WHERE (?1 IS NULL OR workflow_id=?1) ORDER BY started_at DESC").map_err(|e|e.to_string())?;
        let rows = s
            .query_map([workflow_id], |r| r.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        rows.map(|r| {
            serde_json::from_str(&r.map_err(|e| e.to_string())?).map_err(|e| e.to_string())
        })
        .collect()
    }
}

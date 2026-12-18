pub mod assets;
pub mod characters;
pub mod jobs;
pub mod migrations;
pub mod projects;
pub mod skills;
pub mod templates;
pub mod timelines;

use crate::workflow::comfyui::{ComfyJob, ComfyJobRecord};
use crate::workflow::{now, validate_graph, AppResult, Provider, RunRecord, Workflow};
use rusqlite::{params, Connection, OptionalExtension};
use std::{
    path::Path,
    sync::{Mutex, MutexGuard},
};

pub struct Store(pub Mutex<Connection>);

impl Store {
    pub fn open(path: &Path) -> AppResult<Self> {
        let conn = Connection::open(path).map_err(|e| format!("无法打开项目数据库：{e}"))?;
        Self::from_connection(conn)
    }

    #[cfg(test)]
    pub fn open_in_memory() -> AppResult<Self> {
        let conn = Connection::open_in_memory().map_err(|e| format!("无法创建内存数据库：{e}"))?;
        Self::from_connection(conn)
    }

    pub fn from_connection(conn: Connection) -> AppResult<Self> {
        migrations::migrate(&conn)?;
        let store = Self(Mutex::new(conn));
        store.recover_unfinished_runs()?;
        store.recover_unfinished_jobs()?;
        Ok(store)
    }

    fn recover_unfinished_runs(&self) -> AppResult<()> {
        // A text request has no pollable provider task ID. Never resubmit after a crash.
        for mut run in self.runs(None)? {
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
                self.save_run(&run)?;
            }
        }
        Ok(())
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

    pub fn protected_secret(&self, id: &str) -> AppResult<Option<Vec<u8>>> {
        self.db()?
            .query_row(
                "SELECT ciphertext FROM protected_secrets WHERE id=?1",
                [id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())
    }

    pub fn save_protected_secret(&self, id: &str, ciphertext: &[u8]) -> AppResult<()> {
        self.db()?
            .execute(
                "INSERT INTO protected_secrets(id,ciphertext) VALUES (?1,?2) ON CONFLICT(id) DO UPDATE SET ciphertext=excluded.ciphertext",
                params![id, ciphertext],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn remove_protected_secret(&self, id: &str) -> AppResult<bool> {
        let removed = self
            .db()?
            .execute("DELETE FROM protected_secrets WHERE id=?1", [id])
            .map_err(|e| e.to_string())?;
        Ok(removed > 0)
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
        self.db()?
            .execute(
                "INSERT INTO workflows VALUES (?1,?2,?3) ON CONFLICT(id) DO UPDATE SET json=excluded.json, updated_at=excluded.updated_at",
                params![w.id, serde_json::to_string(w).map_err(|e| e.to_string())?, w.updated_at as i64],
            )
            .map_err(|e| e.to_string())?;
        // Keep projects table synchronized with saved workflows.
        self.db()?
            .execute(
                "INSERT INTO projects(id, name, mode, active_workflow_id, story_bible_json, created_at, updated_at)
                 VALUES (?1, ?2, 'canvas', ?1, '{}', ?3, ?3)
                 ON CONFLICT(id) DO UPDATE SET name=excluded.name, updated_at=excluded.updated_at",
                params![w.id, w.name.trim(), w.updated_at as i64],
            )
            .map_err(|e| e.to_string())?;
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
        self.db()?
            .execute(
                "INSERT INTO providers VALUES (?1,?2) ON CONFLICT(id) DO UPDATE SET json=excluded.json",
                params![p.id, serde_json::to_string(p).map_err(|e| e.to_string())?],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn save_comfy_job(
        &self,
        workflow_id: &str,
        shot_id: &str,
        job: &ComfyJob,
    ) -> AppResult<()> {
        self.db()?
            .execute(
                "INSERT INTO comfy_jobs(prompt_id,workflow_id,shot_id,json,updated_at) VALUES (?1,?2,?3,?4,?5) ON CONFLICT(prompt_id) DO UPDATE SET json=excluded.json, updated_at=excluded.updated_at",
                params![
                    job.prompt_id,
                    workflow_id,
                    shot_id,
                    serde_json::to_string(job).map_err(|e| e.to_string())?,
                    now() as i64
                ],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn comfy_jobs(&self, workflow_id: &str) -> AppResult<Vec<ComfyJobRecord>> {
        let c = self.db()?;
        let mut s = c
            .prepare(
                "SELECT workflow_id,shot_id,json FROM comfy_jobs WHERE workflow_id=?1 ORDER BY updated_at DESC",
            )
            .map_err(|e| e.to_string())?;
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
            Ok(ComfyJobRecord {
                workflow_id,
                shot_id,
                job,
            })
        })
        .collect()
    }

    pub fn comfy_job(&self, prompt_id: &str) -> AppResult<(String, String, ComfyJob)> {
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
        self.db()?
            .execute(
                "INSERT INTO runs VALUES (?1,?2,?3,?4) ON CONFLICT(id) DO UPDATE SET json=excluded.json",
                params![
                    r.id,
                    r.workflow_id,
                    serde_json::to_string(r).map_err(|e| e.to_string())?,
                    r.started_at as i64
                ],
            )
            .map_err(|e| e.to_string())?;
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
        let mut s = c
            .prepare(
                "SELECT json FROM runs WHERE (?1 IS NULL OR workflow_id=?1) ORDER BY started_at DESC",
            )
            .map_err(|e| e.to_string())?;
        let rows = s
            .query_map([workflow_id], |r| r.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        rows.map(|r| {
            serde_json::from_str(&r.map_err(|e| e.to_string())?).map_err(|e| e.to_string())
        })
        .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::characters::{CharacterRecord, CharacterStateRecord};
    use super::jobs::JobRecord;
    use super::*;
    use serde_json::json;

    #[test]
    fn initializes_fresh_database_at_current_schema_version() {
        let store = Store::open_in_memory().unwrap();
        let version: u32 = store
            .db()
            .unwrap()
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, migrations::CURRENT_SCHEMA_VERSION);
    }

    #[test]
    fn migrates_legacy_v3_database_and_backfills_projects() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE workflows(id TEXT PRIMARY KEY, json TEXT NOT NULL, updated_at INTEGER NOT NULL);
             CREATE TABLE providers(id TEXT PRIMARY KEY, json TEXT NOT NULL);
             CREATE TABLE runs(id TEXT PRIMARY KEY, workflow_id TEXT NOT NULL, json TEXT NOT NULL, started_at INTEGER NOT NULL);
             CREATE TABLE settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE protected_secrets(id TEXT PRIMARY KEY, ciphertext BLOB NOT NULL);
             CREATE TABLE comfy_jobs(prompt_id TEXT PRIMARY KEY, workflow_id TEXT NOT NULL, shot_id TEXT NOT NULL, json TEXT NOT NULL, updated_at INTEGER NOT NULL);
             PRAGMA user_version=3;",
        )
        .unwrap();
        let legacy_wf = json!({
            "schemaVersion": 1,
            "id": "wf-legacy-1",
            "name": "老版本故事",
            "nodes": [{
                "id": "n1",
                "kind": "brief",
                "label": "创作需求",
                "position": { "x": 10.0, "y": 20.0 },
                "config": {
                    "text": "雨夜猫书店",
                    "providerId": "",
                    "instructions": "",
                    "temperature": 0.7,
                    "shotCount": 3,
                    "duration": 15
                },
                "output": null,
                "stale": false
            }],
            "edges": [],
            "viewport": { "x": 0.0, "y": 0.0, "zoom": 1.0 },
            "updatedAt": 1700000000000u64
        });
        conn.execute(
            "INSERT INTO workflows VALUES (?1, ?2, ?3)",
            params!["wf-legacy-1", legacy_wf.to_string(), 1700000000000i64],
        )
        .unwrap();

        let store = Store::from_connection(conn).unwrap();
        let projects = store.list_projects().unwrap();
        assert_eq!(projects.len(), 1);
        assert_eq!(projects[0].id, "wf-legacy-1");
        assert_eq!(projects[0].name, "老版本故事");
        assert_eq!(projects[0].active_workflow_id, "wf-legacy-1");
    }

    #[test]
    fn deletes_character_states_via_foreign_key_cascade() {
        let store = Store::open_in_memory().unwrap();
        let character = CharacterRecord {
            id: "char-1".into(),
            project_id: None,
            name: "红禅".into(),
            tags: json!({ "gender": "female" }),
            visual_dna: "silver hair, crimson kimono".into(),
            negative_dna: "bad hands".into(),
            lora_config: json!([]),
            voice_config: json!({}),
            default_state_id: Some("state-1".into()),
            created_at: 100,
            updated_at: 100,
        };
        store.save_character(&character).unwrap();
        store
            .save_character_state(&CharacterStateRecord {
                id: "state-1".into(),
                character_id: "char-1".into(),
                name: "默认造型".into(),
                outfit_prompt: "crimson kimono".into(),
                face_traits: json!({}),
                body_traits: json!({}),
                primary_asset_id: None,
                turnaround_asset_id: None,
                expression_grid_asset_id: None,
                face_anchor_asset_id: None,
                created_at: 100,
            })
            .unwrap();
        assert_eq!(store.list_character_states("char-1").unwrap().len(), 1);
        assert!(store.delete_character("char-1").unwrap());
        assert!(store.list_character_states("char-1").unwrap().is_empty());
    }

    #[test]
    fn recovers_unfinished_jobs_distinguishing_pollable_and_non_pollable() {
        let conn = Connection::open_in_memory().unwrap();
        migrations::migrate(&conn).unwrap();
        let store_initial = Store(Mutex::new(conn));
        store_initial
            .save_job(&JobRecord {
                id: "job-llm".into(),
                project_id: "p1".into(),
                workflow_id: "w1".into(),
                node_id: Some("n1".into()),
                shot_id: None,
                kind: "llm".into(),
                external_id: None,
                status: "running".into(),
                progress: 0.3,
                stage_message: "generating".into(),
                input_snapshot: json!({}),
                output_asset_ids: vec![],
                error_message: String::new(),
                created_at: 1,
                updated_at: 1,
                finished_at: None,
            })
            .unwrap();
        store_initial
            .save_job(&JobRecord {
                id: "job-comfy".into(),
                project_id: "p1".into(),
                workflow_id: "w1".into(),
                node_id: Some("n2".into()),
                shot_id: Some("shot-01".into()),
                kind: "comfy_image".into(),
                external_id: Some("prompt-123".into()),
                status: "running".into(),
                progress: 0.5,
                stage_message: "sampling".into(),
                input_snapshot: json!({}),
                output_asset_ids: vec![],
                error_message: String::new(),
                created_at: 2,
                updated_at: 2,
                finished_at: None,
            })
            .unwrap();

        store_initial.recover_unfinished_jobs().unwrap();
        let llm_job = store_initial.get_job("job-llm").unwrap().unwrap();
        let comfy_job = store_initial.get_job("job-comfy").unwrap().unwrap();
        assert_eq!(llm_job.status, "unknown");
        assert!(llm_job.finished_at.is_some());
        assert_eq!(comfy_job.status, "queued");
        assert!(comfy_job.finished_at.is_none());
    }
}

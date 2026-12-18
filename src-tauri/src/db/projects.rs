use crate::workflow::AppResult;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::Store;

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectRecord {
    pub id: String,
    pub name: String,
    pub mode: String,
    pub active_workflow_id: String,
    pub story_bible: Value,
    pub created_at: u64,
    pub updated_at: u64,
}

impl Store {
    pub fn list_projects(&self) -> AppResult<Vec<ProjectRecord>> {
        let conn = self.db()?;
        let mut stmt = conn
            .prepare(
                "SELECT id, name, mode, active_workflow_id, story_bible_json, created_at, updated_at
                 FROM projects ORDER BY updated_at DESC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, i64>(5)?,
                    row.get::<_, i64>(6)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        rows.map(|row| {
            let (id, name, mode, active_workflow_id, bible_json, created_at, updated_at) =
                row.map_err(|e| e.to_string())?;
            let story_bible = serde_json::from_str(&bible_json)
                .unwrap_or_else(|_| Value::Object(Default::default()));
            Ok(ProjectRecord {
                id,
                name,
                mode,
                active_workflow_id,
                story_bible,
                created_at: created_at.max(0) as u64,
                updated_at: updated_at.max(0) as u64,
            })
        })
        .collect()
    }

    pub fn get_project(&self, id: &str) -> AppResult<Option<ProjectRecord>> {
        let conn = self.db()?;
        let row = conn
            .query_row(
                "SELECT id, name, mode, active_workflow_id, story_bible_json, created_at, updated_at
                 FROM projects WHERE id=?1",
                [id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, i64>(5)?,
                        row.get::<_, i64>(6)?,
                    ))
                },
            )
            .optional()
            .map_err(|e| e.to_string())?;
        Ok(row.map(
            |(id, name, mode, active_workflow_id, bible_json, created_at, updated_at)| {
                let story_bible = serde_json::from_str(&bible_json)
                    .unwrap_or_else(|_| Value::Object(Default::default()));
                ProjectRecord {
                    id,
                    name,
                    mode,
                    active_workflow_id,
                    story_bible,
                    created_at: created_at.max(0) as u64,
                    updated_at: updated_at.max(0) as u64,
                }
            },
        ))
    }

    pub fn save_project(&self, project: &ProjectRecord) -> AppResult<()> {
        if project.id.is_empty()
            || project.id.len() > 128
            || project.name.trim().is_empty()
            || project.name.len() > 300
            || !matches!(project.mode.as_str(), "wizard" | "canvas")
        {
            return Err("项目参数无效".into());
        }
        let bible_json = serde_json::to_string(&project.story_bible).map_err(|e| e.to_string())?;
        self.db()?
            .execute(
                "INSERT INTO projects(id, name, mode, active_workflow_id, story_bible_json, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT(id) DO UPDATE SET
                   name=excluded.name,
                   mode=excluded.mode,
                   active_workflow_id=excluded.active_workflow_id,
                   story_bible_json=excluded.story_bible_json,
                   updated_at=excluded.updated_at",
                params![
                    project.id,
                    project.name.trim(),
                    project.mode,
                    project.active_workflow_id,
                    bible_json,
                    project.created_at as i64,
                    project.updated_at as i64,
                ],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn delete_project(&self, id: &str) -> AppResult<bool> {
        let affected = self
            .db()?
            .execute("DELETE FROM projects WHERE id=?1", [id])
            .map_err(|e| e.to_string())?;
        Ok(affected > 0)
    }
}

use crate::workflow::AppResult;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::Store;

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TimelineRecord {
    pub id: String,
    pub project_id: String,
    pub fps: u32,
    pub width: u32,
    pub height: u32,
    pub tracks: Value,
    pub updated_at: u64,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AgentSessionRecord {
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub messages: Value,
    pub tool_logs: Value,
    pub updated_at: u64,
}

impl Store {
    pub fn get_timeline(&self, project_id: &str) -> AppResult<Option<TimelineRecord>> {
        let row = self
            .db()?
            .query_row(
                "SELECT id, project_id, fps, width, height, tracks_json, updated_at
                 FROM timelines WHERE project_id=?1",
                [project_id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, i64>(2)?,
                        row.get::<_, i64>(3)?,
                        row.get::<_, i64>(4)?,
                        row.get::<_, String>(5)?,
                        row.get::<_, i64>(6)?,
                    ))
                },
            )
            .optional()
            .map_err(|e| e.to_string())?;
        Ok(row.map(
            |(id, project_id, fps, width, height, tracks_json, updated_at)| TimelineRecord {
                id,
                project_id,
                fps: fps.clamp(1, 120) as u32,
                width: width.clamp(16, 7680) as u32,
                height: height.clamp(16, 4320) as u32,
                tracks: serde_json::from_str(&tracks_json).unwrap_or(Value::Array(vec![])),
                updated_at: updated_at.max(0) as u64,
            },
        ))
    }

    pub fn save_timeline(&self, timeline: &TimelineRecord) -> AppResult<()> {
        let tracks_json = serde_json::to_string(&timeline.tracks).map_err(|e| e.to_string())?;
        self.db()?
            .execute(
                "INSERT INTO timelines(id, project_id, fps, width, height, tracks_json, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT(project_id) DO UPDATE SET
                   fps=excluded.fps,
                   width=excluded.width,
                   height=excluded.height,
                   tracks_json=excluded.tracks_json,
                   updated_at=excluded.updated_at",
                params![
                    timeline.id,
                    timeline.project_id,
                    i64::from(timeline.fps.clamp(1, 120)),
                    i64::from(timeline.width.clamp(16, 7680)),
                    i64::from(timeline.height.clamp(16, 4320)),
                    tracks_json,
                    timeline.updated_at as i64,
                ],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn list_agent_sessions(&self, project_id: &str) -> AppResult<Vec<AgentSessionRecord>> {
        let conn = self.db()?;
        let mut stmt = conn
            .prepare(
                "SELECT id, project_id, title, messages_json, tool_logs_json, updated_at
                 FROM agent_sessions WHERE project_id=?1 ORDER BY updated_at DESC LIMIT 50",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([project_id], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, i64>(5)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        rows.map(|row| {
            let (id, project_id, title, messages_json, tool_logs_json, updated_at) =
                row.map_err(|e| e.to_string())?;
            Ok(AgentSessionRecord {
                id,
                project_id,
                title,
                messages: serde_json::from_str(&messages_json).unwrap_or(Value::Array(vec![])),
                tool_logs: serde_json::from_str(&tool_logs_json).unwrap_or(Value::Array(vec![])),
                updated_at: updated_at.max(0) as u64,
            })
        })
        .collect()
    }

    pub fn save_agent_session(&self, session: &AgentSessionRecord) -> AppResult<()> {
        let messages_json = serde_json::to_string(&session.messages).map_err(|e| e.to_string())?;
        let tool_logs_json =
            serde_json::to_string(&session.tool_logs).map_err(|e| e.to_string())?;
        self.db()?
            .execute(
                "INSERT INTO agent_sessions(id, project_id, title, messages_json, tool_logs_json, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(id) DO UPDATE SET
                   title=excluded.title,
                   messages_json=excluded.messages_json,
                   tool_logs_json=excluded.tool_logs_json,
                   updated_at=excluded.updated_at",
                params![
                    session.id,
                    session.project_id,
                    session.title,
                    messages_json,
                    tool_logs_json,
                    session.updated_at as i64,
                ],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

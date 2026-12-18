use crate::workflow::AppResult;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::Store;

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CharacterRecord {
    pub id: String,
    pub project_id: Option<String>,
    pub name: String,
    pub tags: Value,
    pub visual_dna: String,
    pub negative_dna: String,
    pub lora_config: Value,
    pub voice_config: Value,
    pub default_state_id: Option<String>,
    pub created_at: u64,
    pub updated_at: u64,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CharacterStateRecord {
    pub id: String,
    pub character_id: String,
    pub name: String,
    pub outfit_prompt: String,
    pub face_traits: Value,
    pub body_traits: Value,
    pub primary_asset_id: Option<String>,
    pub turnaround_asset_id: Option<String>,
    pub expression_grid_asset_id: Option<String>,
    pub face_anchor_asset_id: Option<String>,
    pub created_at: u64,
}

impl Store {
    pub fn list_characters(&self, project_id: Option<&str>) -> AppResult<Vec<CharacterRecord>> {
        let conn = self.db()?;
        let mut stmt = conn
            .prepare(
                "SELECT id, project_id, name, tags_json, visual_dna, negative_dna, lora_config_json, voice_config_json, default_state_id, created_at, updated_at
                 FROM characters
                 WHERE (?1 IS NULL OR project_id IS NULL OR project_id = ?1)
                 ORDER BY updated_at DESC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([project_id], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, String>(6)?,
                    row.get::<_, String>(7)?,
                    row.get::<_, Option<String>>(8)?,
                    row.get::<_, i64>(9)?,
                    row.get::<_, i64>(10)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        rows.map(|row| {
            let (
                id,
                project_id,
                name,
                tags_json,
                visual_dna,
                negative_dna,
                lora_json,
                voice_json,
                default_state_id,
                created_at,
                updated_at,
            ) = row.map_err(|e| e.to_string())?;
            Ok(CharacterRecord {
                id,
                project_id,
                name,
                tags: serde_json::from_str(&tags_json).unwrap_or_default(),
                visual_dna,
                negative_dna,
                lora_config: serde_json::from_str(&lora_json).unwrap_or(Value::Array(vec![])),
                voice_config: serde_json::from_str(&voice_json).unwrap_or_default(),
                default_state_id,
                created_at: created_at.max(0) as u64,
                updated_at: updated_at.max(0) as u64,
            })
        })
        .collect()
    }

    pub fn get_character(&self, id: &str) -> AppResult<Option<CharacterRecord>> {
        let conn = self.db()?;
        let row = conn
            .query_row(
                "SELECT id, project_id, name, tags_json, visual_dna, negative_dna, lora_config_json, voice_config_json, default_state_id, created_at, updated_at
                 FROM characters WHERE id=?1",
                [id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, Option<String>>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, String>(5)?,
                        row.get::<_, String>(6)?,
                        row.get::<_, String>(7)?,
                        row.get::<_, Option<String>>(8)?,
                        row.get::<_, i64>(9)?,
                        row.get::<_, i64>(10)?,
                    ))
                },
            )
            .optional()
            .map_err(|e| e.to_string())?;
        Ok(row.map(
            |(
                id,
                project_id,
                name,
                tags_json,
                visual_dna,
                negative_dna,
                lora_json,
                voice_json,
                default_state_id,
                created_at,
                updated_at,
            )| CharacterRecord {
                id,
                project_id,
                name,
                tags: serde_json::from_str(&tags_json).unwrap_or_default(),
                visual_dna,
                negative_dna,
                lora_config: serde_json::from_str(&lora_json).unwrap_or(Value::Array(vec![])),
                voice_config: serde_json::from_str(&voice_json).unwrap_or_default(),
                default_state_id,
                created_at: created_at.max(0) as u64,
                updated_at: updated_at.max(0) as u64,
            },
        ))
    }

    pub fn save_character(&self, character: &CharacterRecord) -> AppResult<()> {
        if character.id.is_empty()
            || character.id.len() > 128
            || character.name.trim().is_empty()
            || character.name.len() > 200
        {
            return Err("角色名称或 ID 无效".into());
        }
        let tags_json = serde_json::to_string(&character.tags).map_err(|e| e.to_string())?;
        let lora_json = serde_json::to_string(&character.lora_config).map_err(|e| e.to_string())?;
        let voice_json =
            serde_json::to_string(&character.voice_config).map_err(|e| e.to_string())?;
        self.db()?
            .execute(
                "INSERT INTO characters(id, project_id, name, tags_json, visual_dna, negative_dna, lora_config_json, voice_config_json, default_state_id, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                 ON CONFLICT(id) DO UPDATE SET
                   project_id=excluded.project_id,
                   name=excluded.name,
                   tags_json=excluded.tags_json,
                   visual_dna=excluded.visual_dna,
                   negative_dna=excluded.negative_dna,
                   lora_config_json=excluded.lora_config_json,
                   voice_config_json=excluded.voice_config_json,
                   default_state_id=excluded.default_state_id,
                   updated_at=excluded.updated_at",
                params![
                    character.id,
                    character.project_id,
                    character.name.trim(),
                    tags_json,
                    character.visual_dna,
                    character.negative_dna,
                    lora_json,
                    voice_json,
                    character.default_state_id,
                    character.created_at as i64,
                    character.updated_at as i64,
                ],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn delete_character(&self, id: &str) -> AppResult<bool> {
        let affected = self
            .db()?
            .execute("DELETE FROM characters WHERE id=?1", [id])
            .map_err(|e| e.to_string())?;
        Ok(affected > 0)
    }

    pub fn list_character_states(
        &self,
        character_id: &str,
    ) -> AppResult<Vec<CharacterStateRecord>> {
        let conn = self.db()?;
        let mut stmt = conn
            .prepare(
                "SELECT id, character_id, name, outfit_prompt, face_traits_json, body_traits_json, primary_asset_id, turnaround_asset_id, expression_grid_asset_id, face_anchor_asset_id, created_at
                 FROM character_states WHERE character_id=?1 ORDER BY created_at ASC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([character_id], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, Option<String>>(6)?,
                    row.get::<_, Option<String>>(7)?,
                    row.get::<_, Option<String>>(8)?,
                    row.get::<_, Option<String>>(9)?,
                    row.get::<_, i64>(10)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        rows.map(|row| {
            let (
                id,
                character_id,
                name,
                outfit_prompt,
                face_json,
                body_json,
                primary_asset_id,
                turnaround_asset_id,
                expression_grid_asset_id,
                face_anchor_asset_id,
                created_at,
            ) = row.map_err(|e| e.to_string())?;
            Ok(CharacterStateRecord {
                id,
                character_id,
                name,
                outfit_prompt,
                face_traits: serde_json::from_str(&face_json).unwrap_or_default(),
                body_traits: serde_json::from_str(&body_json).unwrap_or_default(),
                primary_asset_id,
                turnaround_asset_id,
                expression_grid_asset_id,
                face_anchor_asset_id,
                created_at: created_at.max(0) as u64,
            })
        })
        .collect()
    }

    pub fn save_character_state(&self, state: &CharacterStateRecord) -> AppResult<()> {
        if state.id.is_empty()
            || state.id.len() > 128
            || state.character_id.is_empty()
            || state.name.trim().is_empty()
            || state.name.len() > 200
        {
            return Err("角色状态参数无效".into());
        }
        let face_json = serde_json::to_string(&state.face_traits).map_err(|e| e.to_string())?;
        let body_json = serde_json::to_string(&state.body_traits).map_err(|e| e.to_string())?;
        self.db()?
            .execute(
                "INSERT INTO character_states(id, character_id, name, outfit_prompt, face_traits_json, body_traits_json, primary_asset_id, turnaround_asset_id, expression_grid_asset_id, face_anchor_asset_id, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                 ON CONFLICT(id) DO UPDATE SET
                   name=excluded.name,
                   outfit_prompt=excluded.outfit_prompt,
                   face_traits_json=excluded.face_traits_json,
                   body_traits_json=excluded.body_traits_json,
                   primary_asset_id=excluded.primary_asset_id,
                   turnaround_asset_id=excluded.turnaround_asset_id,
                   expression_grid_asset_id=excluded.expression_grid_asset_id,
                   face_anchor_asset_id=excluded.face_anchor_asset_id",
                params![
                    state.id,
                    state.character_id,
                    state.name.trim(),
                    state.outfit_prompt,
                    face_json,
                    body_json,
                    state.primary_asset_id,
                    state.turnaround_asset_id,
                    state.expression_grid_asset_id,
                    state.face_anchor_asset_id,
                    state.created_at as i64,
                ],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn delete_character_state(&self, id: &str) -> AppResult<bool> {
        let affected = self
            .db()?
            .execute("DELETE FROM character_states WHERE id=?1", [id])
            .map_err(|e| e.to_string())?;
        Ok(affected > 0)
    }
}

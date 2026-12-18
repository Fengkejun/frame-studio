use crate::workflow::AppResult;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::Store;

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SkillRecord {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub category: String,
    pub cover_asset_id: Option<String>,
    pub manifest: Value,
    pub is_favorite: bool,
    pub is_builtin: bool,
    pub last_used_at: Option<u64>,
    pub updated_at: u64,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ToolboxMacroRecord {
    pub id: String,
    pub name: String,
    pub description: String,
    pub subgraph: Value,
    pub created_at: u64,
}

impl Store {
    pub fn list_skills(&self, kind: Option<&str>) -> AppResult<Vec<SkillRecord>> {
        let conn = self.db()?;
        let mut stmt = conn
            .prepare(
                "SELECT id, name, kind, category, cover_asset_id, manifest_json, is_favorite, is_builtin, last_used_at, updated_at
                 FROM skills
                 WHERE (?1 IS NULL OR kind=?1)
                 ORDER BY is_favorite DESC, updated_at DESC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([kind], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, Option<String>>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, i64>(6)?,
                    row.get::<_, i64>(7)?,
                    row.get::<_, Option<i64>>(8)?,
                    row.get::<_, i64>(9)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        rows.map(|row| {
            let (
                id,
                name,
                kind,
                category,
                cover_asset_id,
                manifest_json,
                is_favorite,
                is_builtin,
                last_used_at,
                updated_at,
            ) = row.map_err(|e| e.to_string())?;
            Ok(SkillRecord {
                id,
                name,
                kind,
                category,
                cover_asset_id,
                manifest: serde_json::from_str(&manifest_json).unwrap_or_default(),
                is_favorite: is_favorite != 0,
                is_builtin: is_builtin != 0,
                last_used_at: last_used_at.map(|v| v.max(0) as u64),
                updated_at: updated_at.max(0) as u64,
            })
        })
        .collect()
    }

    pub fn save_skill(&self, skill: &SkillRecord) -> AppResult<()> {
        if skill.id.is_empty() || skill.name.trim().is_empty() {
            return Err("Skill 名称或 ID 无效".into());
        }
        let manifest_json = serde_json::to_string(&skill.manifest).map_err(|e| e.to_string())?;
        self.db()?
            .execute(
                "INSERT INTO skills(id, name, kind, category, cover_asset_id, manifest_json, is_favorite, is_builtin, last_used_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                 ON CONFLICT(id) DO UPDATE SET
                   name=excluded.name,
                   kind=excluded.kind,
                   category=excluded.category,
                   cover_asset_id=excluded.cover_asset_id,
                   manifest_json=excluded.manifest_json,
                   is_favorite=excluded.is_favorite,
                   last_used_at=excluded.last_used_at,
                   updated_at=excluded.updated_at",
                params![
                    skill.id,
                    skill.name.trim(),
                    skill.kind,
                    skill.category,
                    skill.cover_asset_id,
                    manifest_json,
                    if skill.is_favorite { 1i64 } else { 0i64 },
                    if skill.is_builtin { 1i64 } else { 0i64 },
                    skill.last_used_at.map(|v| v as i64),
                    skill.updated_at as i64,
                ],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn delete_skill(&self, id: &str) -> AppResult<bool> {
        let affected = self
            .db()?
            .execute("DELETE FROM skills WHERE id=?1", [id])
            .map_err(|e| e.to_string())?;
        Ok(affected > 0)
    }

    pub fn list_toolbox_macros(&self) -> AppResult<Vec<ToolboxMacroRecord>> {
        let conn = self.db()?;
        let mut stmt = conn
            .prepare(
                "SELECT id, name, description, subgraph_json, created_at FROM toolbox_macros ORDER BY created_at DESC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, i64>(4)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        rows.map(|row| {
            let (id, name, description, subgraph_json, created_at) =
                row.map_err(|e| e.to_string())?;
            Ok(ToolboxMacroRecord {
                id,
                name,
                description,
                subgraph: serde_json::from_str(&subgraph_json).unwrap_or_default(),
                created_at: created_at.max(0) as u64,
            })
        })
        .collect()
    }

    pub fn save_toolbox_macro(&self, item: &ToolboxMacroRecord) -> AppResult<()> {
        if item.id.is_empty() || item.name.trim().is_empty() {
            return Err("工具箱宏名称或 ID 无效".into());
        }
        let subgraph_json = serde_json::to_string(&item.subgraph).map_err(|e| e.to_string())?;
        self.db()?
            .execute(
                "INSERT INTO toolbox_macros(id, name, description, subgraph_json, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(id) DO UPDATE SET
                   name=excluded.name,
                   description=excluded.description,
                   subgraph_json=excluded.subgraph_json",
                params![
                    item.id,
                    item.name.trim(),
                    item.description,
                    subgraph_json,
                    item.created_at as i64,
                ],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn delete_toolbox_macro(&self, id: &str) -> AppResult<bool> {
        let affected = self
            .db()?
            .execute("DELETE FROM toolbox_macros WHERE id=?1", [id])
            .map_err(|e| e.to_string())?;
        Ok(affected > 0)
    }
}

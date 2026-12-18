use crate::workflow::AppResult;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::Store;

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ComfyTemplateRecord {
    pub id: String,
    pub name: String,
    pub category: String,
    pub engine_kind: String,
    pub vram_tier: String,
    pub slots_schema: Value,
    pub workflow_json: String,
    pub is_builtin: bool,
    pub updated_at: u64,
}

impl Store {
    pub fn list_comfy_templates(&self) -> AppResult<Vec<ComfyTemplateRecord>> {
        let conn = self.db()?;
        let mut stmt = conn
            .prepare(
                "SELECT id, name, category, engine_kind, vram_tier, slots_schema_json, workflow_json, is_builtin, updated_at
                 FROM comfy_templates ORDER BY is_builtin DESC, updated_at DESC",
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
                    row.get::<_, String>(5)?,
                    row.get::<_, String>(6)?,
                    row.get::<_, i64>(7)?,
                    row.get::<_, i64>(8)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        rows.map(|row| {
            let (
                id,
                name,
                category,
                engine_kind,
                vram_tier,
                slots_json,
                workflow_json,
                is_builtin,
                updated_at,
            ) = row.map_err(|e| e.to_string())?;
            Ok(ComfyTemplateRecord {
                id,
                name,
                category,
                engine_kind,
                vram_tier,
                slots_schema: serde_json::from_str(&slots_json).unwrap_or(Value::Array(vec![])),
                workflow_json,
                is_builtin: is_builtin != 0,
                updated_at: updated_at.max(0) as u64,
            })
        })
        .collect()
    }

    pub fn get_comfy_template(&self, id: &str) -> AppResult<Option<ComfyTemplateRecord>> {
        let row = self
            .db()?
            .query_row(
                "SELECT id, name, category, engine_kind, vram_tier, slots_schema_json, workflow_json, is_builtin, updated_at
                 FROM comfy_templates WHERE id=?1",
                [id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, String>(5)?,
                        row.get::<_, String>(6)?,
                        row.get::<_, i64>(7)?,
                        row.get::<_, i64>(8)?,
                    ))
                },
            )
            .optional()
            .map_err(|e| e.to_string())?;
        Ok(row.map(
            |(
                id,
                name,
                category,
                engine_kind,
                vram_tier,
                slots_json,
                workflow_json,
                is_builtin,
                updated_at,
            )| ComfyTemplateRecord {
                id,
                name,
                category,
                engine_kind,
                vram_tier,
                slots_schema: serde_json::from_str(&slots_json).unwrap_or(Value::Array(vec![])),
                workflow_json,
                is_builtin: is_builtin != 0,
                updated_at: updated_at.max(0) as u64,
            },
        ))
    }

    pub fn save_comfy_template(&self, tpl: &ComfyTemplateRecord) -> AppResult<()> {
        if tpl.id.is_empty()
            || tpl.id.len() > 128
            || tpl.name.trim().is_empty()
            || tpl.workflow_json.len() > 2_000_000
        {
            return Err("ComfyUI 模板参数无效或超过 2 MB".into());
        }
        let parsed: Value =
            serde_json::from_str(&tpl.workflow_json).map_err(|_| "模板 JSON 语法无效")?;
        if !parsed.is_object() {
            return Err("ComfyUI API 模板必须是 JSON 对象".into());
        }
        let slots_json = serde_json::to_string(&tpl.slots_schema).map_err(|e| e.to_string())?;
        self.db()?
            .execute(
                "INSERT INTO comfy_templates(id, name, category, engine_kind, vram_tier, slots_schema_json, workflow_json, is_builtin, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                 ON CONFLICT(id) DO UPDATE SET
                   name=excluded.name,
                   category=excluded.category,
                   engine_kind=excluded.engine_kind,
                   vram_tier=excluded.vram_tier,
                   slots_schema_json=excluded.slots_schema_json,
                   workflow_json=excluded.workflow_json,
                   is_builtin=excluded.is_builtin,
                   updated_at=excluded.updated_at",
                params![
                    tpl.id,
                    tpl.name.trim(),
                    tpl.category,
                    tpl.engine_kind,
                    tpl.vram_tier,
                    slots_json,
                    tpl.workflow_json,
                    if tpl.is_builtin { 1i64 } else { 0i64 },
                    tpl.updated_at as i64,
                ],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn delete_comfy_template(&self, id: &str) -> AppResult<bool> {
        let affected = self
            .db()?
            .execute("DELETE FROM comfy_templates WHERE id=?1", [id])
            .map_err(|e| e.to_string())?;
        Ok(affected > 0)
    }
}

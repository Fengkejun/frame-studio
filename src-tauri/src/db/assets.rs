use crate::workflow::AppResult;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::Store;

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AssetRecord {
    pub id: String,
    pub project_id: Option<String>,
    pub kind: String,
    pub category: String,
    pub sha256: String,
    pub rel_path: String,
    pub thumb_rel_path: Option<String>,
    pub mime_type: String,
    pub byte_size: u64,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub duration_ms: Option<u64>,
    pub rating: u8,
    pub is_favorite: bool,
    pub tags: Vec<String>,
    pub metadata: Value,
    pub created_at: u64,
}

#[derive(Clone, Serialize, Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AssetFilter {
    pub project_id: Option<String>,
    pub kind: Option<String>,
    pub category: Option<String>,
    pub favorite_only: Option<bool>,
    pub min_rating: Option<u8>,
    pub query: Option<String>,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AssetMetaUpdate {
    pub id: String,
    pub category: Option<String>,
    pub rating: Option<u8>,
    pub is_favorite: Option<bool>,
    pub tags: Option<Vec<String>>,
}

fn row_to_asset(row: &rusqlite::Row<'_>) -> rusqlite::Result<AssetRecord> {
    let tags_json: String = row.get(14)?;
    let meta_json: String = row.get(15)?;
    Ok(AssetRecord {
        id: row.get(0)?,
        project_id: row.get(1)?,
        kind: row.get(2)?,
        category: row.get(3)?,
        sha256: row.get(4)?,
        rel_path: row.get(5)?,
        thumb_rel_path: row.get(6)?,
        mime_type: row.get(7)?,
        byte_size: row.get::<_, i64>(8)?.max(0) as u64,
        width: row.get::<_, Option<i64>>(9)?.map(|v| v.max(0) as u32),
        height: row.get::<_, Option<i64>>(10)?.map(|v| v.max(0) as u32),
        duration_ms: row.get::<_, Option<i64>>(11)?.map(|v| v.max(0) as u64),
        rating: row.get::<_, i64>(12)?.clamp(0, 5) as u8,
        is_favorite: row.get::<_, i64>(13)? != 0,
        tags: serde_json::from_str(&tags_json).unwrap_or_default(),
        metadata: serde_json::from_str(&meta_json).unwrap_or_default(),
        created_at: row.get::<_, i64>(16)?.max(0) as u64,
    })
}

impl Store {
    pub fn insert_asset(&self, asset: &AssetRecord) -> AppResult<()> {
        let tags_json = serde_json::to_string(&asset.tags).map_err(|e| e.to_string())?;
        let meta_json = serde_json::to_string(&asset.metadata).map_err(|e| e.to_string())?;
        self.db()?
            .execute(
                "INSERT INTO assets(id, project_id, kind, category, sha256, rel_path, thumb_rel_path, mime_type, byte_size, width, height, duration_ms, rating, is_favorite, tags_json, metadata_json, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
                params![
                    asset.id,
                    asset.project_id,
                    asset.kind,
                    asset.category,
                    asset.sha256,
                    asset.rel_path,
                    asset.thumb_rel_path,
                    asset.mime_type,
                    asset.byte_size as i64,
                    asset.width.map(i64::from),
                    asset.height.map(i64::from),
                    asset.duration_ms.map(|v| v as i64),
                    i64::from(asset.rating.min(5)),
                    if asset.is_favorite { 1i64 } else { 0i64 },
                    tags_json,
                    meta_json,
                    asset.created_at as i64,
                ],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn get_asset(&self, id: &str) -> AppResult<Option<AssetRecord>> {
        self.db()?
            .query_row(
                "SELECT id, project_id, kind, category, sha256, rel_path, thumb_rel_path, mime_type, byte_size, width, height, duration_ms, rating, is_favorite, tags_json, metadata_json, created_at
                 FROM assets WHERE id=?1",
                [id],
                row_to_asset,
            )
            .optional()
            .map_err(|e| e.to_string())
    }

    pub fn count_assets_by_sha256(&self, sha256: &str) -> AppResult<u64> {
        let count: i64 = self
            .db()?
            .query_row(
                "SELECT COUNT(*) FROM assets WHERE sha256=?1",
                [sha256],
                |row| row.get(0),
            )
            .map_err(|e| e.to_string())?;
        Ok(count.max(0) as u64)
    }

    pub fn list_assets(&self, filter: &AssetFilter) -> AppResult<Vec<AssetRecord>> {
        let conn = self.db()?;
        let mut stmt = conn
            .prepare(
                "SELECT id, project_id, kind, category, sha256, rel_path, thumb_rel_path, mime_type, byte_size, width, height, duration_ms, rating, is_favorite, tags_json, metadata_json, created_at
                 FROM assets
                 WHERE (?1 IS NULL OR project_id = ?1)
                   AND (?2 IS NULL OR kind = ?2)
                   AND (?3 IS NULL OR category = ?3)
                   AND (?4 = 0 OR is_favorite = 1)
                   AND rating >= ?5
                 ORDER BY created_at DESC
                 LIMIT 500",
            )
            .map_err(|e| e.to_string())?;
        let fav = if filter.favorite_only.unwrap_or(false) {
            1i64
        } else {
            0i64
        };
        let min_rating = i64::from(filter.min_rating.unwrap_or(0));
        let rows = stmt
            .query_map(
                params![
                    filter.project_id,
                    filter.kind,
                    filter.category,
                    fav,
                    min_rating
                ],
                row_to_asset,
            )
            .map_err(|e| e.to_string())?;
        let mut results = Vec::new();
        let needle = filter
            .query
            .as_deref()
            .map(|q| q.trim().to_lowercase())
            .filter(|q| !q.is_empty());
        for row in rows {
            let record = row.map_err(|e| e.to_string())?;
            if let Some(ref q) = needle {
                let matches_tag = record.tags.iter().any(|t| t.to_lowercase().contains(q));
                let matches_meta = record.metadata.to_string().to_lowercase().contains(q);
                let matches_cat = record.category.to_lowercase().contains(q);
                if !matches_tag && !matches_meta && !matches_cat {
                    continue;
                }
            }
            results.push(record);
        }
        Ok(results)
    }

    pub fn update_asset_meta(&self, update: &AssetMetaUpdate) -> AppResult<AssetRecord> {
        let mut asset = self
            .get_asset(&update.id)?
            .ok_or_else(|| "素材不存在".to_string())?;
        if let Some(category) = &update.category {
            if !matches!(
                category.as_str(),
                "character" | "scene" | "prop" | "vfx" | "shot" | "other"
            ) {
                return Err("素材分类无效".into());
            }
            asset.category = category.clone();
        }
        if let Some(rating) = update.rating {
            asset.rating = rating.min(5);
        }
        if let Some(fav) = update.is_favorite {
            asset.is_favorite = fav;
        }
        if let Some(tags) = &update.tags {
            asset.tags = tags
                .iter()
                .map(|t| t.trim().to_string())
                .filter(|t| !t.is_empty() && t.len() <= 64)
                .take(30)
                .collect();
        }
        let tags_json = serde_json::to_string(&asset.tags).map_err(|e| e.to_string())?;
        self.db()?
            .execute(
                "UPDATE assets SET category=?2, rating=?3, is_favorite=?4, tags_json=?5 WHERE id=?1",
                params![
                    asset.id,
                    asset.category,
                    i64::from(asset.rating),
                    if asset.is_favorite { 1i64 } else { 0i64 },
                    tags_json,
                ],
            )
            .map_err(|e| e.to_string())?;
        Ok(asset)
    }

    pub fn delete_asset_record(&self, id: &str) -> AppResult<Option<AssetRecord>> {
        let existing = self.get_asset(id)?;
        if existing.is_some() {
            self.db()?
                .execute("DELETE FROM assets WHERE id=?1", [id])
                .map_err(|e| e.to_string())?;
        }
        Ok(existing)
    }
}

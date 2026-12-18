use crate::db::assets::{AssetFilter, AssetMetaUpdate, AssetRecord};
use crate::db::Store;
use crate::workflow::{now, uid, AppResult, WorkflowState};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};

const MAX_ASSET_BYTES: usize = 256 * 1024 * 1024;

pub struct AssetStore {
    root_dir: PathBuf,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SaveAssetInput {
    pub project_id: Option<String>,
    pub kind: String,
    pub category: String,
    pub mime_type: String,
    pub bytes: Vec<u8>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub duration_ms: Option<u64>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub metadata: Value,
}

pub struct MediaChunk {
    pub status: u16,
    pub mime_type: String,
    pub body: Vec<u8>,
    pub content_range: Option<String>,
}

fn extension_for_mime(mime: &str) -> AppResult<&'static str> {
    match mime.trim().to_ascii_lowercase().as_str() {
        "image/png" => Ok("png"),
        "image/jpeg" | "image/jpg" => Ok("jpg"),
        "image/webp" => Ok("webp"),
        "image/gif" => Ok("gif"),
        "video/mp4" => Ok("mp4"),
        "video/webm" => Ok("webm"),
        "audio/mpeg" | "audio/mp3" => Ok("mp3"),
        "audio/wav" | "audio/x-wav" => Ok("wav"),
        "audio/ogg" => Ok("ogg"),
        "audio/flac" => Ok("flac"),
        "text/plain" | "application/x-subrip" => Ok("srt"),
        "application/json" => Ok("json"),
        _ => Err("不支持的素材 MIME 类型".into()),
    }
}

fn validate_kind(kind: &str) -> AppResult<()> {
    if matches!(kind, "image" | "video" | "audio" | "pose3d" | "subtitle") {
        Ok(())
    } else {
        Err("素材类型无效".into())
    }
}

fn validate_category(category: &str) -> AppResult<()> {
    if matches!(
        category,
        "character" | "scene" | "prop" | "vfx" | "shot" | "other"
    ) {
        Ok(())
    } else {
        Err("素材分类无效".into())
    }
}

pub fn validate_asset_id(id: &str) -> AppResult<()> {
    if id.is_empty() || id.len() > 128 || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    {
        return Err("素材 ID 无效".into());
    }
    Ok(())
}

/// Pure-Rust SHA-256 (FIPS 180-4) to avoid external crypto crate dependencies.
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity(data.len() + 72);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (i, word) in chunk.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = String::with_capacity(64);
    for word in h {
        out.push_str(&format!("{word:08x}"));
    }
    out
}

impl AssetStore {
    pub fn open(root_dir: PathBuf) -> AppResult<Self> {
        fs::create_dir_all(&root_dir).map_err(|e| format!("无法创建素材目录：{e}"))?;
        Ok(Self { root_dir })
    }

    pub fn resolve_safe_path(&self, rel_path: &str) -> AppResult<PathBuf> {
        if rel_path.is_empty() || rel_path.contains('\\') || rel_path.starts_with('/') {
            return Err("素材相对路径无效".into());
        }
        let path = Path::new(rel_path);
        for component in path.components() {
            match component {
                Component::Normal(_) => {}
                _ => return Err("素材路径包含非法目录跳转".into()),
            }
        }
        let full = self.root_dir.join(path);
        if !full.starts_with(&self.root_dir) {
            return Err("素材路径越界".into());
        }
        Ok(full)
    }

    pub fn save_bytes(&self, store: &Store, input: SaveAssetInput) -> AppResult<AssetRecord> {
        validate_kind(&input.kind)?;
        validate_category(&input.category)?;
        let ext = extension_for_mime(&input.mime_type)?;
        if input.bytes.is_empty() || input.bytes.len() > MAX_ASSET_BYTES {
            return Err("素材文件为空或超过 256 MB 限制".into());
        }
        let sha = sha256_hex(&input.bytes);
        let shard = &sha[0..2];
        let rel_path = format!("{shard}/{sha}.{ext}");
        let full_path = self.resolve_safe_path(&rel_path)?;
        if !full_path.exists() {
            if let Some(parent) = full_path.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("无法创建素材分片目录：{e}"))?;
            }
            let tmp_path = full_path.with_extension(format!("{ext}.{}.tmp", uid()));
            fs::write(&tmp_path, &input.bytes).map_err(|e| format!("写入素材文件失败：{e}"))?;
            if let Err(err) = fs::rename(&tmp_path, &full_path) {
                let _ = fs::remove_file(&tmp_path);
                if !full_path.exists() {
                    return Err(format!("落盘素材文件失败：{err}"));
                }
            }
        }
        let clean_tags: Vec<String> = input
            .tags
            .into_iter()
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty() && t.len() <= 64)
            .take(30)
            .collect();
        let record = AssetRecord {
            id: uid(),
            project_id: input.project_id,
            kind: input.kind,
            category: input.category,
            sha256: sha,
            rel_path,
            thumb_rel_path: None,
            mime_type: input.mime_type.trim().to_ascii_lowercase(),
            byte_size: input.bytes.len() as u64,
            width: input.width,
            height: input.height,
            duration_ms: input.duration_ms,
            rating: 0,
            is_favorite: false,
            tags: clean_tags,
            metadata: if input.metadata.is_null() {
                Value::Object(Default::default())
            } else {
                input.metadata
            },
            created_at: now(),
        };
        store.insert_asset(&record)?;
        Ok(record)
    }

    pub fn delete_asset(&self, store: &Store, asset_id: &str) -> AppResult<bool> {
        validate_asset_id(asset_id)?;
        let Some(deleted) = store.delete_asset_record(asset_id)? else {
            return Ok(false);
        };
        if store.count_assets_by_sha256(&deleted.sha256)? == 0 {
            if let Ok(full_path) = self.resolve_safe_path(&deleted.rel_path) {
                let _ = fs::remove_file(full_path);
            }
            if let Some(thumb) = deleted.thumb_rel_path {
                if let Ok(thumb_path) = self.resolve_safe_path(&thumb) {
                    let _ = fs::remove_file(thumb_path);
                }
            }
        }
        Ok(true)
    }

    pub fn read_media_chunk(
        &self,
        store: &Store,
        asset_id: &str,
        range_header: Option<&str>,
    ) -> AppResult<MediaChunk> {
        validate_asset_id(asset_id)?;
        let record = store
            .get_asset(asset_id)?
            .ok_or_else(|| "素材不存在".to_string())?;
        let full_path = self.resolve_safe_path(&record.rel_path)?;
        let mut file = File::open(&full_path).map_err(|_| "素材文件不存在或无法读取")?;
        let total_size = file.metadata().map_err(|_| "无法读取素材大小")?.len();

        if let Some(range) = range_header.and_then(|h| parse_byte_range(h, total_size)) {
            let (start, end) = range;
            let len = (end - start + 1).min(8 * 1024 * 1024) as usize;
            let actual_end = start + len as u64 - 1;
            file.seek(SeekFrom::Start(start))
                .map_err(|_| "定位素材分片失败")?;
            let mut body = vec![0u8; len];
            file.read_exact(&mut body).map_err(|_| "读取素材分片失败")?;
            return Ok(MediaChunk {
                status: 206,
                mime_type: record.mime_type,
                body,
                content_range: Some(format!("bytes {start}-{actual_end}/{total_size}")),
            });
        }

        let mut body = Vec::with_capacity(total_size.min(MAX_ASSET_BYTES as u64) as usize);
        file.read_to_end(&mut body)
            .map_err(|_| "读取素材内容失败")?;
        Ok(MediaChunk {
            status: 200,
            mime_type: record.mime_type,
            body,
            content_range: None,
        })
    }
}

fn parse_byte_range(header: &str, total_size: u64) -> Option<(u64, u64)> {
    if total_size == 0 {
        return None;
    }
    let spec = header.trim().strip_prefix("bytes=")?;
    let first_range = spec.split(',').next()?.trim();
    let (start_str, end_str) = first_range.split_once('-')?;
    if start_str.is_empty() {
        let suffix: u64 = end_str.parse().ok()?;
        if suffix == 0 {
            return None;
        }
        let start = total_size.saturating_sub(suffix);
        return Some((start, total_size - 1));
    }
    let start: u64 = start_str.parse().ok()?;
    if start >= total_size {
        return None;
    }
    let end = if end_str.is_empty() {
        total_size - 1
    } else {
        end_str.parse::<u64>().ok()?.min(total_size - 1)
    };
    if end < start {
        return None;
    }
    Some((start, end))
}

#[tauri::command]
pub fn list_assets(
    state: tauri::State<WorkflowState>,
    filter: Option<AssetFilter>,
) -> AppResult<Vec<AssetRecord>> {
    state.store.list_assets(&filter.unwrap_or_default())
}

#[tauri::command]
pub fn save_asset_bytes(
    state: tauri::State<WorkflowState>,
    input: SaveAssetInput,
) -> AppResult<AssetRecord> {
    state.assets.save_bytes(&state.store, input)
}

#[tauri::command]
pub fn update_asset_meta(
    state: tauri::State<WorkflowState>,
    update: AssetMetaUpdate,
) -> AppResult<AssetRecord> {
    validate_asset_id(&update.id)?;
    state.store.update_asset_meta(&update)
}

#[tauri::command]
pub fn delete_asset(state: tauri::State<WorkflowState>, id: String) -> AppResult<bool> {
    state.assets.delete_asset(&state.store, &id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn sha256_matches_nist_standard_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn blocks_path_traversal_and_invalid_asset_ids() {
        let dir = std::env::temp_dir().join(format!("frame-studio-assets-test-{}", uid()));
        let assets = AssetStore::open(dir.clone()).unwrap();
        assert!(assets.resolve_safe_path("../secret.txt").is_err());
        assert!(assets.resolve_safe_path("/etc/passwd").is_err());
        assert!(assets.resolve_safe_path("aa\\bb.png").is_err());
        assert!(assets.resolve_safe_path("ab/cd.png").is_ok());
        assert!(validate_asset_id("../bad").is_err());
        assert!(validate_asset_id("valid-id-123").is_ok());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn deduplicates_identical_blobs_and_supports_byte_range_reads() {
        let dir = std::env::temp_dir().join(format!("frame-studio-assets-test-{}", uid()));
        let store = Store::open_in_memory().unwrap();
        let assets = AssetStore::open(dir.clone()).unwrap();
        let payload = b"0123456789abcdef".to_vec();

        let first = assets
            .save_bytes(
                &store,
                SaveAssetInput {
                    project_id: Some("p1".into()),
                    kind: "image".into(),
                    category: "character".into(),
                    mime_type: "image/png".into(),
                    bytes: payload.clone(),
                    width: Some(512),
                    height: Some(512),
                    duration_ms: None,
                    tags: vec!["红禅".into()],
                    metadata: json!({ "seed": 42 }),
                },
            )
            .unwrap();
        let second = assets
            .save_bytes(
                &store,
                SaveAssetInput {
                    project_id: Some("p1".into()),
                    kind: "image".into(),
                    category: "shot".into(),
                    mime_type: "image/png".into(),
                    bytes: payload,
                    width: Some(512),
                    height: Some(512),
                    duration_ms: None,
                    tags: vec![],
                    metadata: json!({}),
                },
            )
            .unwrap();
        assert_eq!(first.sha256, second.sha256);
        assert_eq!(first.rel_path, second.rel_path);

        let chunk = assets
            .read_media_chunk(&store, &first.id, Some("bytes=2-5"))
            .unwrap();
        assert_eq!(chunk.status, 206);
        assert_eq!(chunk.body, b"2345");
        assert_eq!(chunk.content_range.as_deref(), Some("bytes 2-5/16"));

        // Deleting first record must keep physical blob because second still references it.
        assert!(assets.delete_asset(&store, &first.id).unwrap());
        let blob_path = assets.resolve_safe_path(&second.rel_path).unwrap();
        assert!(blob_path.exists());
        assert!(assets.delete_asset(&store, &second.id).unwrap());
        assert!(!blob_path.exists());

        let _ = fs::remove_dir_all(dir);
    }
}

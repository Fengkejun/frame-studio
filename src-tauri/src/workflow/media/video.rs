//! Wan first-frame video jobs. Persist the remote task ID before polling; never
//! repeat a possibly billable submit after an uncertain response.
pub(crate) mod models;
pub mod sequence;
pub mod wulusai;
use super::budget::{reserve_job, video_estimate_micro_usd, BillableJob};
use super::connection::{check_catalog, ConnectionCheck};
use super::*;
use crate::workflow::WorkflowState;
use image::{codecs::jpeg::JpegEncoder, GenericImageView};
use reqwest::{Client, Url};
use serde_json::{json, Value};
use std::{
    io::Cursor,
    net::ToSocketAddrs,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};
use tauri::Manager;
use tokio::io::AsyncWriteExt;

const MAX_VIDEO_BYTES: u64 = 256 * 1024 * 1024;
const API_LIMIT: usize = 128 * 1024;

pub struct ActiveVideo {
    context: ShotContext,
    cancel: Arc<AtomicBool>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VideoRequest {
    #[serde(default)]
    pub sequence: Option<sequence::Sequence>,
    #[serde(default)]
    pub wulusai: Option<wulusai::Settings>,
    pub context: ShotContext,
    pub first_frame_version_id: String,
    pub region: String,
    pub prompt: String,
    pub negative_prompt: String,
    pub duration: u8,
    pub resolution: String,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoJob {
    pub id: String,
    pub request: VideoRequest,
    pub task_id: Option<String>,
    pub status: String,
    pub message: String,
    pub created_at: u64,
    pub updated_at: u64,
    pub asset_id: Option<String>,
    #[serde(default)]
    pub estimated_cost_micro_usd: u64,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoAsset {
    #[serde(default)]
    pub sequence: Option<sequence::Sequence>,
    pub asset_id: String,
    pub version_id: String,
    pub context: ShotContext,
    pub first_frame_version_id: String,
    pub job_id: String,
    pub duration: u8,
    pub resolution: String,
    pub bytes: u64,
    pub created_at: u64,
    pub file_name: String,
    #[serde(default)]
    pub metadata: Option<video_metadata::VideoMetadata>,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub name: Option<String>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectedVideo {
    pub context: ShotContext,
    pub version_id: String,
}
pub fn collect_video_clips(
    state: &WorkflowState,
    workflow_id: &str,
    storyboard_node_id: &str,
    image_artifact: &Artifact,
) -> AppResult<FrameCollection> {
    if image_artifact.kind != NodeKind::Image {
        return Err("视频节点需要图片节点结果".into());
    }
    validate_output(&NodeKind::Image, &image_artifact.value)?;
    let artifact_id = image_artifact.value["storyboardArtifactId"]
        .as_str()
        .ok_or("分镜产物 ID 无效")?;
    let workflow = state
        .store
        .workflows()?
        .into_iter()
        .find(|w| w.id == workflow_id)
        .ok_or("项目不存在")?;
    if let Some(storyboard) = workflow
        .nodes
        .iter()
        .find(|n| n.id == storyboard_node_id)
        .and_then(|n| n.output.as_ref())
        .filter(|a| a.id == artifact_id)
    {
        if let FrameCollection::Complete(value) =
            sequence::collect(state, workflow_id, storyboard_node_id, storyboard)?
        {
            return Ok(FrameCollection::Complete(value));
        }
    }
    let frames = image_artifact.value["frames"]
        .as_array()
        .ok_or("首帧列表无效")?;
    let mut clips = Vec::with_capacity(frames.len());
    let mut missing = Vec::new();
    for frame in frames {
        let shot_id = frame["shotId"].as_str().ok_or("镜头 ID 无效")?;
        let frame_version = frame["versionId"].as_str().ok_or("首帧版本无效")?;
        let selected: Option<String> = state.store.db()?.query_row(
            "SELECT version_id FROM selected_videos WHERE workflow_id=?1 AND node_id=?2 AND artifact_id=?3 AND shot_id=?4",
            params![workflow_id, storyboard_node_id, artifact_id, shot_id],
            |row| row.get(0),
        ).optional().map_err(|e| e.to_string())?;
        if let Some(version_id) = selected {
            if let Ok(entry) = load_asset(state, &version_id) {
                if entry.first_frame_version_id == frame_version
                    && state
                        .directory
                        .join("assets")
                        .join(&entry.file_name)
                        .is_file()
                {
                    clips.push(json!({
                        "shotId": shot_id,
                        "assetId": entry.asset_id,
                        "versionId": entry.version_id,
                        "firstFrameVersionId": entry.first_frame_version_id,
                        "duration": entry.metadata.as_ref().map(|m| m.duration_ms as f64 / 1000.0).unwrap_or(entry.duration as f64),
                        "resolution": entry.metadata.as_ref().map(|m| format!("{}x{}", m.width, m.height)).unwrap_or(entry.resolution.clone()),
                    }));
                    continue;
                }
            }
        }
        missing.push(shot_id.to_owned());
    }
    if !missing.is_empty() {
        return Ok(FrameCollection::Missing(missing));
    }
    Ok(FrameCollection::Complete(
        json!({"storyboardArtifactId":artifact_id,"clips":clips}),
    ))
}

fn valid_region(region: &str) -> AppResult<&'static str> {
    match region {
        "singapore" => Ok("dashscope-intl.aliyuncs.com"),
        "beijing" => Ok("dashscope.aliyuncs.com"),
        _ => Err("视频服务地区无效".into()),
    }
}
fn key_entry(region: &str) -> AppResult<keyring::Entry> {
    valid_region(region)?;
    let service =
        if cfg!(debug_assertions) && std::env::var_os("FRAME_STUDIO_TEST_DATA_DIR").is_some() {
            "com.frame-studio.desktop.videos.test"
        } else {
            "com.frame-studio.desktop.videos"
        };
    keyring::Entry::new(service, region).map_err(|_| "无法访问系统凭据库".into())
}
fn get_key(region: &str) -> AppResult<Option<String>> {
    match key_entry(region)?.get_password() {
        Ok(key) => Ok(Some(key)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(_) => Err("无法读取视频 API Key".into()),
    }
}
#[tauri::command]
pub fn video_key_status(region: String) -> AppResult<bool> {
    Ok(get_key(&region)?.is_some())
}
#[tauri::command]
pub fn save_video_key(region: String, api_key: String) -> AppResult<()> {
    if api_key.trim().is_empty() || api_key.len() > 4096 || api_key.contains(['\r', '\n']) {
        return Err("API Key 无效".into());
    }
    key_entry(&region)?
        .set_password(api_key.trim())
        .map_err(|_| "系统凭据库保存失败".into())
}
#[tauri::command]
pub fn clear_video_key(region: String) -> AppResult<()> {
    match key_entry(&region)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(_) => Err("系统凭据库删除失败".into()),
    }
}

#[tauri::command]
pub async fn check_video_connection(region: String) -> AppResult<ConnectionCheck> {
    let key = get_key(&region)?.ok_or("请先保存对应地区的万相 API Key")?;
    let mut url = api_url(&region, None)?;
    url.set_path("/api/v1/models");
    url.query_pairs_mut()
        .append_pair("model", &models::wan()?.id)
        .append_pair("page_no", "1")
        .append_pair("page_size", "1");
    check_catalog(url, &key, &models::wan()?.id, "wan").await
}
pub(super) fn validate_request(
    state: &WorkflowState,
    request: &VideoRequest,
) -> AppResult<Option<ImageAsset>> {
    if let Some(settings) = &request.wulusai {
        wulusai::validate(settings, request)?;
    } else {
        valid_region(&request.region)?;
        models::wan()?.validate(
            request.duration,
            &request.resolution,
            models::Mode::Frame,
            None,
        )?;
    }
    validate_context(state, &request.context)?;
    if let Some(plan) = &request.sequence {
        sequence::validate(state, &request.context, plan, request.duration)?;
    }
    if ((request.wulusai.is_none() || request.sequence.is_some())
        && request.prompt.trim().is_empty())
        || request.prompt.chars().count() > 5000
        || request.negative_prompt.chars().count() > 500
    {
        return Err("请检查视频提示词、时长和分辨率".into());
    }
    if request.sequence.is_some()
        && request.first_frame_version_id.is_empty()
        && request
            .wulusai
            .as_ref()
            .is_some_and(|s| s.mode == wulusai::Mode::Text)
    {
        return Ok(None);
    }
    let selected: Option<String> = state.store.db()?.query_row(
        "SELECT version_id FROM first_frames WHERE workflow_id=?1 AND node_id=?2 AND artifact_id=?3 AND shot_id=?4",
        params![request.context.workflow_id, request.context.node_id, request.context.artifact_id, request.context.shot_id],
        |row| row.get(0),
    ).optional().map_err(|e| e.to_string())?;
    if selected.as_deref() != Some(&request.first_frame_version_id) {
        return Err("首帧版本已变化，请重新选择后提交视频".into());
    }
    let entry = asset(state, &request.first_frame_version_id)?;
    if entry.width < 240
        || entry.height < 240
        || entry.width > 8000
        || entry.height > 8000
        || u64::from(entry.width) > u64::from(entry.height) * 8
        || u64::from(entry.height) > u64::from(entry.width) * 8
    {
        return Err("万相首帧要求宽高 240–8000 像素、宽高比在 1:8–8:1".into());
    }
    if !state
        .directory
        .join("assets")
        .join(&entry.file_name)
        .is_file()
    {
        return Err("首帧原图已丢失".into());
    }
    Ok(Some(entry))
}
fn save_job(state: &WorkflowState, job: &VideoJob) -> AppResult<()> {
    state.store.db()?.execute(
        "INSERT INTO video_jobs VALUES (?1,?2,?3,?4) ON CONFLICT(id) DO UPDATE SET json=excluded.json",
        params![job.id, job.request.context.workflow_id, serde_json::to_string(job).map_err(|e| e.to_string())?, job.created_at],
    ).map_err(|e| e.to_string())?;
    Ok(())
}
fn load_job(state: &WorkflowState, id: &str) -> AppResult<VideoJob> {
    let data: String = state
        .store
        .db()?
        .query_row("SELECT json FROM video_jobs WHERE id=?1", [id], |row| {
            row.get(0)
        })
        .map_err(|_| "视频任务不存在")?;
    serde_json::from_str(&data).map_err(|e| e.to_string())
}
fn save_asset(state: &WorkflowState, entry: &VideoAsset) -> AppResult<()> {
    state
        .store
        .db()?
        .execute(
            "INSERT INTO video_assets VALUES (?1,?2,?3) ON CONFLICT(id) DO NOTHING",
            params![
                entry.version_id,
                serde_json::to_string(entry).map_err(|e| e.to_string())?,
                entry.created_at
            ],
        )
        .map_err(|e| e.to_string())?;
    Ok(())
}
fn load_asset(state: &WorkflowState, id: &str) -> AppResult<VideoAsset> {
    let data: String = state
        .store
        .db()?
        .query_row("SELECT json FROM video_assets WHERE id=?1", [id], |row| {
            row.get(0)
        })
        .map_err(|_| "视频素材不存在")?;
    serde_json::from_str(&data).map_err(|e| e.to_string())
}
pub fn recover(state: &WorkflowState) -> AppResult<()> {
    let jobs: Vec<VideoJob> = {
        let db = state.store.db()?;
        let mut query = db
            .prepare("SELECT json FROM video_jobs")
            .map_err(|e| e.to_string())?;
        let rows = query
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        rows.map(|row| {
            serde_json::from_str(&row.map_err(|e| e.to_string())?).map_err(|e| e.to_string())
        })
        .collect::<AppResult<_>>()?
    };
    for mut job in jobs {
        if matches!(
            job.status.as_str(),
            "submitting" | "queued" | "running" | "downloading"
        ) {
            let id = format!("{}-0", job.id);
            if load_asset(state, &id).is_ok_and(|entry| {
                state
                    .directory
                    .join("assets")
                    .join(entry.file_name)
                    .is_file()
            }) {
                job.asset_id = Some(id);
                job.status = "succeeded".into();
                job.message = "已找回保存到本地的视频片段".into();
            } else if job.task_id.is_some() {
                job.status = "paused".into();
                job.message = "应用重启；点击继续查询原任务，不会重新提交".into();
            } else {
                job.status = "unknown".into();
                job.message = "提交结果未知；请核对服务商用量，避免重复计费".into();
            }
            job.updated_at = now();
            save_job(state, &job)?;
        }
    }
    Ok(())
}
#[tauri::command]
pub fn list_video_jobs(
    state: tauri::State<WorkflowState>,
    workflow_id: String,
) -> AppResult<Vec<VideoJob>> {
    let db = state.store.db()?;
    let mut query = db
        .prepare(
            "SELECT json FROM video_jobs WHERE workflow_id=?1 ORDER BY created_at DESC LIMIT 100",
        )
        .map_err(|e| e.to_string())?;
    let rows = query
        .query_map([workflow_id], |row| row.get::<_, String>(0))
        .map_err(|e| e.to_string())?;
    rows.map(|row| {
        serde_json::from_str(&row.map_err(|e| e.to_string())?).map_err(|e| e.to_string())
    })
    .collect()
}
#[tauri::command]
pub fn list_video_assets(
    state: tauri::State<WorkflowState>,
    workflow_id: String,
) -> AppResult<Vec<VideoAsset>> {
    let db = state.store.db()?;
    let mut query = db
        .prepare("SELECT json FROM video_assets WHERE json_extract(json, '$.context.workflowId')=?1 ORDER BY created_at DESC LIMIT 500")
        .map_err(|e| e.to_string())?;
    let rows = query
        .query_map([workflow_id], |row| row.get::<_, String>(0))
        .map_err(|e| e.to_string())?;
    rows.map(|row| {
        serde_json::from_str::<VideoAsset>(&row.map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())
    })
    .collect()
}
#[tauri::command]
pub fn list_selected_videos(
    state: tauri::State<WorkflowState>,
    workflow_id: String,
) -> AppResult<Vec<SelectedVideo>> {
    let db = state.store.db()?;
    let mut query = db.prepare("SELECT node_id,artifact_id,shot_id,version_id FROM selected_videos WHERE workflow_id=?1").map_err(|e| e.to_string())?;
    let rows = query
        .query_map([&workflow_id], |row| {
            Ok(SelectedVideo {
                context: ShotContext {
                    workflow_id: workflow_id.clone(),
                    node_id: row.get(0)?,
                    artifact_id: row.get(1)?,
                    shot_id: row.get(2)?,
                },
                version_id: row.get(3)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.map(|row| row.map_err(|e| e.to_string())).collect()
}
#[tauri::command]
pub fn select_video(
    state: tauri::State<WorkflowState>,
    context: ShotContext,
    version_id: String,
) -> AppResult<()> {
    validate_context(&state, &context)?;
    let entry = load_asset(&state, &version_id)?;
    if let Some(plan) = &entry.sequence {
        sequence::validate(&state, &context, plan, entry.duration)?;
    }
    let first_frame: Option<String> = state.store.db()?.query_row(
        "SELECT version_id FROM first_frames WHERE workflow_id=?1 AND node_id=?2 AND artifact_id=?3 AND shot_id=?4",
        params![context.workflow_id, context.node_id, context.artifact_id, context.shot_id],
        |row| row.get(0),
    ).optional().map_err(|e| e.to_string())?;
    if !(entry.sequence.is_some() && entry.first_frame_version_id.is_empty())
        && first_frame.as_deref() != Some(&entry.first_frame_version_id)
    {
        return Err("视频的源首帧已变化，请使用当前首帧重新生成".into());
    }
    if entry.context != context
        || !state
            .directory
            .join("assets")
            .join(entry.file_name)
            .is_file()
    {
        return Err("视频版本不属于当前分镜或文件已丢失".into());
    }
    let db = state.store.db()?;
    super::cleanup::require_version(&db, "video_assets", &version_id)?;
    db.execute(
        "INSERT INTO selected_videos VALUES (?1,?2,?3,?4,?5) ON CONFLICT(workflow_id,node_id,artifact_id,shot_id) DO UPDATE SET version_id=excluded.version_id",
        params![context.workflow_id,context.node_id,context.artifact_id,context.shot_id,version_id],
    ).map_err(|e| e.to_string())?;
    Ok(())
}
#[tauri::command]
pub async fn save_video_copy(
    app: tauri::AppHandle,
    version_id: String,
    output_path: String,
) -> AppResult<()> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<WorkflowState>();
        let entry = load_asset(&state, &version_id)?;
        {
            let db = state.store.db()?;
            super::cleanup::require_version(&db, "video_assets", &version_id)?;
        }
        let destination = std::path::Path::new(&output_path);
        if !destination.is_absolute()
            || !destination
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("mp4"))
        {
            return Err("请选择 MP4 保存位置".into());
        }
        let root = state
            .directory
            .join("assets")
            .canonicalize()
            .map_err(|_| "视频原件已丢失")?;
        let source_path = root
            .join(entry.file_name)
            .canonicalize()
            .map_err(|_| "视频原件已丢失")?;
        if !source_path.starts_with(&root) {
            return Err("视频原件路径无效".into());
        }
        let mut source = std::fs::File::open(source_path).map_err(|_| "视频原件已丢失")?;
        let mut target = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(destination)
            .map_err(|_| "目标已存在或保存位置不可写，请使用新文件名")?;
        if std::io::copy(&mut source, &mut target)
            .and_then(|_| target.sync_all())
            .is_err()
        {
            drop(target);
            let _ = std::fs::remove_file(destination);
            return Err("保存视频副本失败，请检查磁盘空间".into());
        }
        Ok(())
    })
    .await
    .map_err(|_| "保存视频任务异常")?
}
#[tauri::command]
pub async fn video_preview(app: tauri::AppHandle, version_id: String) -> AppResult<String> {
    let (mut entry, path) = {
        let state = app.state::<WorkflowState>();
        let entry = load_asset(&state, &version_id)?;
        let root = state
            .directory
            .join("assets")
            .canonicalize()
            .map_err(|_| "视频文件已丢失")?;
        let path = root
            .join(&entry.file_name)
            .canonicalize()
            .map_err(|_| "视频文件已丢失")?;
        if !path.starts_with(&root) || !path.is_file() {
            return Err("视频文件路径无效".into());
        }
        (entry, path)
    };
    let metadata = video_metadata::probe(&path).await?;
    if metadata.codec != "h264" {
        return Err("当前播放器支持 H.264 MP4，请转换编码后导入".into());
    }
    entry.metadata = Some(metadata);
    let state = app.state::<WorkflowState>();
    state
        .store
        .db()?
        .execute(
            "UPDATE video_assets SET json=?1 WHERE id=?2",
            params![
                serde_json::to_string(&entry).map_err(|e| e.to_string())?,
                version_id
            ],
        )
        .map_err(|e| e.to_string())?;
    app.asset_protocol_scope()
        .allow_file(&path)
        .map_err(|e| e.to_string())?;
    Ok(path.to_string_lossy().into_owned())
}

fn validate_import_frame(
    state: &WorkflowState,
    context: &ShotContext,
    frame: &str,
) -> AppResult<()> {
    validate_context(state, context)?;
    let selected: Option<String> = state.store.db()?.query_row(
        "SELECT version_id FROM first_frames WHERE workflow_id=?1 AND node_id=?2 AND artifact_id=?3 AND shot_id=?4",
        params![context.workflow_id,context.node_id,context.artifact_id,context.shot_id], |row| row.get(0),
    ).optional().map_err(|e| e.to_string())?;
    if selected.as_deref() != Some(frame) {
        return Err("镜头首帧已变化，请重新选择镜头后导入".into());
    }
    Ok(())
}

#[tauri::command]
pub async fn import_video(
    app: tauri::AppHandle,
    context: ShotContext,
    first_frame_version_id: String,
) -> AppResult<Option<VideoAsset>> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    const IMPORT_LIMIT: u64 = 2 * 1024 * 1024 * 1024;
    static IMPORTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
    let _permit = IMPORTS
        .try_acquire()
        .map_err(|_| "正在导入视频，请等待完成")?;
    validate_import_frame(
        &app.state::<WorkflowState>(),
        &context,
        &first_frame_version_id,
    )?;
    // Tests only bypass the dialog in an isolated debug profile; release builds always prompt.
    let source =
        if cfg!(debug_assertions) && std::env::var_os("FRAME_STUDIO_TEST_DATA_DIR").is_some() {
            std::env::var_os("FRAME_STUDIO_TEST_VIDEO_PATH").map(std::path::PathBuf::from)
        } else {
            let window = app.get_webview_window("main").ok_or("窗口不可用")?;
            tauri::async_runtime::spawn_blocking(move || {
                rfd::FileDialog::new()
                    .set_parent(&window)
                    .add_filter("H.264 MP4 视频", &["mp4"])
                    .pick_file()
            })
            .await
            .map_err(|_| "文件选择对话框异常")?
        };
    let Some(source) = source else {
        return Ok(None);
    };
    if !source
        .extension()
        .is_some_and(|v| v.eq_ignore_ascii_case("mp4"))
    {
        return Err("请选择 H.264 编码的 MP4 视频".into());
    }
    let mut input = tokio::fs::File::open(&source)
        .await
        .map_err(|_| "源视频读取失败")?;
    let source_info = input.metadata().await.map_err(|_| "源视频读取失败")?;
    if !source_info.is_file() || !(12..=IMPORT_LIMIT).contains(&source_info.len()) {
        return Err("视频须为有效文件，大小不超过 2 GB".into());
    }
    let directory = app.state::<WorkflowState>().directory.join("assets");
    tokio::fs::create_dir_all(&directory)
        .await
        .map_err(|_| "素材目录创建失败")?;
    let id = uid();
    let temporary = directory.join(format!("{id}.partial"));
    let target = directory.join(format!("{id}.mp4"));
    let result: AppResult<VideoAsset> = async {
        let mut output = tokio::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .await
            .map_err(|_| "视频临时文件创建失败")?;
        let copied = tokio::io::copy(&mut (&mut input).take(IMPORT_LIMIT + 1), &mut output)
            .await
            .map_err(|_| "视频复制失败")?;
        output.flush().await.map_err(|_| "视频复制失败")?;
        drop(output);
        if copied != source_info.len() || copied > IMPORT_LIMIT {
            return Err("源视频在复制时发生变化或超过 2 GB".into());
        }
        let mut header = [0u8; 12];
        tokio::fs::File::open(&temporary)
            .await
            .map_err(|_| "视频读取失败")?
            .read_exact(&mut header)
            .await
            .map_err(|_| "视频读取失败")?;
        if &header[4..8] != b"ftyp" {
            return Err("文件不是有效 MP4 视频".into());
        }
        let metadata = video_metadata::probe(&temporary).await?;
        if metadata.codec != "h264" {
            return Err("请选择 H.264 编码的 MP4；其他编码请先转换后导入".into());
        }
        let state = app.state::<WorkflowState>();
        validate_import_frame(&state, &context, &first_frame_version_id)?;
        let entry = VideoAsset {
            sequence: None,
            asset_id: format!(
                "{}:{}:{}",
                context.workflow_id, context.node_id, context.shot_id
            ),
            version_id: id.clone(),
            context: context.clone(),
            first_frame_version_id: first_frame_version_id.clone(),
            job_id: String::new(),
            duration: (metadata.duration_ms.div_ceil(1000)).min(255) as u8,
            resolution: format!("{}x{}", metadata.width, metadata.height),
            bytes: copied,
            created_at: now(),
            file_name: format!("{id}.mp4"),
            metadata: Some(metadata),
            source: "import".into(),
            name: source
                .file_name()
                .map(|name| name.to_string_lossy().chars().take(256).collect()),
        };
        tokio::fs::rename(&temporary, &target)
            .await
            .map_err(|_| "视频保存失败")?;
        if let Err(error) = save_asset(&state, &entry) {
            let _ = tokio::fs::remove_file(&target).await;
            return Err(error);
        }
        Ok(entry)
    }
    .await;
    if result.is_err() {
        let _ = tokio::fs::remove_file(&temporary).await;
    }
    result.map(Some)
}
fn reserve(state: &WorkflowState, job: &VideoJob) -> AppResult<Arc<AtomicBool>> {
    let mut active = state.video_active.lock().map_err(|_| "视频任务锁不可用")?;
    if active.len() >= 3 {
        return Err("最多同时查询 3 个视频任务".into());
    }
    let running_same_shot = active
        .values()
        .any(|other| other.context == job.request.context);
    if running_same_shot {
        return Err("这个镜头已有视频任务正在执行".into());
    }
    let cancel = Arc::new(AtomicBool::new(false));
    active.insert(
        job.id.clone(),
        ActiveVideo {
            context: job.request.context.clone(),
            cancel: cancel.clone(),
        },
    );
    Ok(cancel)
}
fn launch(app: tauri::AppHandle, mut job: VideoJob, key: String, cancel: Arc<AtomicBool>) {
    tauri::async_runtime::spawn(async move {
        let state = app.state::<WorkflowState>();
        let result = execute(&state, &mut job, &key, &cancel).await;
        if let Err(error) = result {
            if !matches!(job.status.as_str(), "failed" | "paused" | "unknown") {
                job.status = if job.task_id.is_some() {
                    "paused"
                } else {
                    "unknown"
                }
                .into();
            }
            job.message = error.replace(&key, "[REDACTED_SECRET]");
        }
        job.updated_at = now();
        if let Err(error) = save_job(&state, &job) {
            eprintln!("Could not persist video job: {error}");
        }
        if let Ok(mut active) = state.video_active.lock() {
            active.remove(&job.id);
        };
    });
}
#[tauri::command]
pub fn start_video_job(
    app: tauri::AppHandle,
    state: tauri::State<WorkflowState>,
    request: VideoRequest,
) -> AppResult<VideoJob> {
    start_with_id(app, state, request, uid())
}
pub(crate) fn start_with_id(
    app: tauri::AppHandle,
    state: tauri::State<WorkflowState>,
    request: VideoRequest,
    id: String,
) -> AppResult<VideoJob> {
    validate_request(&state, &request)?;
    let key = request_key(&request)?;
    let estimate = estimate(&request)?;
    let mut job = VideoJob {
        id,
        request,
        task_id: None,
        status: "submitting".into(),
        message: "正在提交图生视频任务".into(),
        created_at: now(),
        updated_at: now(),
        asset_id: None,
        estimated_cost_micro_usd: estimate,
    };
    let cancel = reserve(&state, &job)?;
    if let Err(error) = reserve_job(
        &state,
        BillableJob::Video,
        &job.request.context.workflow_id,
        &job.id,
        job.created_at,
        estimate,
        &job,
    ) {
        state
            .video_active
            .lock()
            .map_err(|_| "视频任务锁不可用")?
            .remove(&job.id);
        return Err(error);
    }
    let response = job.clone();
    job.updated_at = now();
    launch(app, job, key, cancel);
    Ok(response)
}
#[tauri::command]
pub fn pause_video_job(state: tauri::State<WorkflowState>, id: String) -> AppResult<()> {
    let active = state.video_active.lock().map_err(|_| "视频任务锁不可用")?;
    let cancel = active.get(&id).ok_or("任务当前没有在查询")?;
    cancel.cancel.store(true, Ordering::SeqCst);
    Ok(())
}
#[tauri::command]
pub fn resume_video_job(
    app: tauri::AppHandle,
    state: tauri::State<WorkflowState>,
    id: String,
) -> AppResult<()> {
    let mut job = load_job(&state, &id)?;
    let queryable =
        job.status == "paused" || (job.status == "unknown" && job.request.wulusai.is_some());
    if !queryable || job.task_id.is_none() {
        return Err("只有已取得远程任务 ID 的暂停任务可以继续查询".into());
    }
    let key = request_key(&job.request)?;
    let cancel = reserve(&state, &job)?;
    job.status = "running".into();
    job.message = "正在查询原视频任务".into();
    job.updated_at = now();
    if let Err(error) = save_job(&state, &job) {
        state
            .video_active
            .lock()
            .map_err(|_| "视频任务锁不可用")?
            .remove(&job.id);
        return Err(error);
    }
    launch(app, job, key, cancel);
    Ok(())
}
pub(super) fn estimate(request: &VideoRequest) -> AppResult<u64> {
    if let Some(settings) = &request.wulusai {
        wulusai::validate(settings, request)?;
        Ok(settings.budget_reservation_micro_usd)
    } else {
        video_estimate_micro_usd(&request.region, request.duration, &request.resolution)
    }
}
fn request_key(request: &VideoRequest) -> AppResult<String> {
    if let Some(settings) = &request.wulusai {
        wulusai::key(&settings.base_url)?.ok_or("请先保存当前 Wulusai 服务的 API Key".into())
    } else {
        get_key(&request.region)?.ok_or("请先保存对应地区的万相 API Key".into())
    }
}
fn service_url(request: &VideoRequest, task_id: Option<&str>) -> AppResult<Url> {
    if let Some(settings) = &request.wulusai {
        wulusai::endpoint(settings, task_id)
    } else {
        api_url(&request.region, task_id)
    }
}
fn valid_task_id(id: &str) -> AppResult<()> {
    if id.is_empty()
        || id.len() > 128
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err("远程视频任务 ID 无效".into());
    }
    Ok(())
}
fn api_url(region: &str, task_id: Option<&str>) -> AppResult<Url> {
    let host = valid_region(region)?;
    let mut url = Url::parse(&format!("https://{host}/")).map_err(|_| "视频服务地址无效")?;
    if cfg!(debug_assertions) && std::env::var_os("FRAME_STUDIO_TEST_DATA_DIR").is_some() {
        if let Ok(value) = std::env::var("FRAME_STUDIO_TEST_WAN_URL") {
            let test = Url::parse(&value).map_err(|_| "测试视频接口地址无效")?;
            if test.scheme() != "http"
                || !matches!(test.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"))
                || test.path() != "/api/v1/services/aigc/video-generation/video-synthesis"
                || !test.username().is_empty()
                || test.password().is_some()
                || test.query().is_some()
                || test.fragment().is_some()
            {
                return Err("测试视频接口仅允许本机固定路径".into());
            }
            url = test;
        }
    }
    if let Some(id) = task_id {
        valid_task_id(id)?;
        url.set_path(&format!("/api/v1/tasks/{id}"));
    } else {
        url.set_path("/api/v1/services/aigc/video-generation/video-synthesis");
    }
    Ok(url)
}
async fn response_json(mut response: reqwest::Response) -> AppResult<Value> {
    if response
        .content_length()
        .is_some_and(|size| size > API_LIMIT as u64)
    {
        return Err("视频服务响应过大".into());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| "视频服务响应中断")? {
        if bytes.len() + chunk.len() > API_LIMIT {
            return Err("视频服务响应过大".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).map_err(|_| "视频服务响应格式无效".into())
}
fn client() -> AppResult<Client> {
    Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(180))
        .build()
        .map_err(|_| "无法初始化视频服务连接".into())
}
fn fit_reference_frame(
    source: &image::DynamicImage,
    width: u32,
    height: u32,
) -> image::DynamicImage {
    // Provider-required landscape dimensions must not silently cut off a portrait character.
    let fitted = source
        .resize(width, height, image::imageops::FilterType::Lanczos3)
        .to_rgb8();
    let mut canvas = image::RgbImage::from_pixel(width, height, image::Rgb([16, 18, 20]));
    image::imageops::overlay(
        &mut canvas,
        &fitted,
        i64::from((width - fitted.width()) / 2),
        i64::from((height - fitted.height()) / 2),
    );
    image::DynamicImage::ImageRgb8(canvas)
}
fn request_body(state: &WorkflowState, request: &VideoRequest) -> AppResult<Value> {
    let entry = validate_request(state, request)?;
    if let Some(settings) = &request.wulusai {
        if settings.mode == wulusai::Mode::Text {
            return wulusai::body(settings, request, None);
        }
    }
    let entry = entry.ok_or("图生视频需要已确认首帧")?;
    let bytes = std::fs::read(state.directory.join("assets").join(entry.file_name))
        .map_err(|_| "首帧原图已丢失")?;
    let (mut decoded, _) = super::decode(&bytes)?;
    if let Some(settings) = &request.wulusai {
        if let Some([width, height]) = settings.profile()?.frame_sizes.get(&request.resolution) {
            decoded = fit_reference_frame(&decoded, *width, *height);
        }
    }
    let (width, height) = decoded.dimensions();
    if width < 240 || height < 240 {
        return Err("万相首帧最短边不能小于 240 像素".into());
    }
    let mut jpeg = Cursor::new(Vec::new());
    JpegEncoder::new_with_quality(&mut jpeg, 90)
        .encode_image(&decoded.to_rgb8())
        .map_err(|_| "无法处理首帧图片")?;
    let jpeg = jpeg.into_inner();
    if jpeg.len() > MAX_IMAGE_BYTES {
        return Err("首帧转码后超过 20 MB 限制".into());
    }
    if let Some(settings) = &request.wulusai {
        return wulusai::body(
            settings,
            request,
            Some(&format!("data:image/jpeg;base64,{}", STANDARD.encode(jpeg))),
        );
    }
    Ok(json!({
        "model": models::wan()?.id,
        "input": {
            "prompt": request.prompt,
            "negative_prompt": request.negative_prompt,
            "media": [{"type":"first_frame","url":format!("data:image/jpeg;base64,{}", STANDARD.encode(jpeg))}]
        },
        "parameters": {
            "resolution": request.resolution,
            "duration": request.duration,
            "prompt_extend": false,
            "watermark": false
        }
    }))
}
async fn execute(
    state: &WorkflowState,
    job: &mut VideoJob,
    key: &str,
    cancel: &AtomicBool,
) -> AppResult<()> {
    // Local preparation failures are definite failures; only a sent request can
    // have an uncertain remote outcome.
    if job.task_id.is_none() {
        job.status = "failed".into();
    }
    let client = client()?;
    if job.task_id.is_none() {
        let body = request_body(state, &job.request)?;
        if cancel.load(Ordering::SeqCst) {
            return Err("提交前已停止；没有创建远程视频任务".into());
        }
        let url = service_url(&job.request, None)?;
        job.status = "submitting".into();
        let mut submission = client.post(url).bearer_auth(key);
        if job.request.wulusai.is_none() {
            submission = submission.header("X-DashScope-Async", "enable");
        }
        let response = submission
            .json(&body)
            .send()
            .await
            .map_err(|_| "提交结果未知；请核对服务商用量，避免重复计费")?;
        let status = response.status();
        let data = response_json(response).await?;
        if !status.is_success()
            || data.get("error").is_some_and(|e| !e.is_null())
            || data
                .get("code")
                .and_then(Value::as_str)
                .is_some_and(|s| !s.is_empty())
        {
            if status.is_client_error() {
                job.status = "failed".into();
            }
            return Err(format!(
                "视频服务拒绝任务（HTTP {}）：{}",
                status.as_u16(),
                data.pointer("/error/message")
                    .or_else(|| data.get("message"))
                    .and_then(Value::as_str)
                    .unwrap_or("请检查密钥、地区与模型权限")
                    .chars()
                    .take(200)
                    .collect::<String>()
            ));
        }
        let task_id = if let Some(settings) = &job.request.wulusai {
            wulusai::submitted_task_id(settings, &data)?
        } else {
            data.pointer("/output/task_id")
                .and_then(Value::as_str)
                .ok_or("提交响应缺少任务 ID；结果未知，请核对服务商用量")?
                .to_owned()
        };
        service_url(&job.request, Some(&task_id))?;
        job.task_id = Some(task_id);
        job.status = "queued".into();
        job.message = "远程任务已创建，正在等待结果".into();
        job.updated_at = now();
        save_job(state, job)?;
    }
    loop {
        if cancel.load(Ordering::SeqCst) {
            job.status = "paused".into();
            return Err("已停止本地查询；远程任务可能继续运行，可继续查询原任务".into());
        }
        let id = job.task_id.as_deref().ok_or("远程任务 ID 丢失")?;
        let response = client
            .get(service_url(&job.request, Some(id))?)
            .bearer_auth(key)
            .send()
            .await
            .map_err(|_| "查询中断；可继续查询原任务")?;
        let status = response.status();
        let data = response_json(response).await?;
        if !status.is_success() {
            return Err(format!(
                "查询任务返回 HTTP {}；可继续查询原任务",
                status.as_u16()
            ));
        }
        let normalized;
        let output = if job.request.wulusai.is_some() {
            normalized = wulusai::parse_output(
                job.request.wulusai.as_ref().ok_or("视频中转站配置丢失")?,
                &data,
                id,
            )?;
            &normalized
        } else {
            data.get("output").ok_or("查询响应缺少任务结果")?
        };
        match output["task_status"].as_str().unwrap_or("") {
            "PENDING" | "RUNNING" => {
                job.status = if output["task_status"] == "PENDING" {
                    "queued"
                } else {
                    "running"
                }
                .into();
                job.message = if job.status == "queued" {
                    "远程任务排队中"
                } else {
                    "远程正在生成视频"
                }
                .into();
                job.updated_at = now();
                save_job(state, job)?;
                tokio::time::sleep(Duration::from_secs(
                    if cfg!(debug_assertions)
                        && (std::env::var_os("FRAME_STUDIO_TEST_WAN_URL").is_some()
                            || job
                                .request
                                .wulusai
                                .as_ref()
                                .is_some_and(|s| s.base_url.starts_with("http://127.0.0.1:")))
                    {
                        1
                    } else {
                        15
                    },
                ))
                .await;
            }
            "SUCCEEDED" => {
                let url = output["video_url"]
                    .as_str()
                    .ok_or("视频任务已完成但未返回下载地址")?;
                job.status = "downloading".into();
                job.message = "远程视频已完成，正在保存片段".into();
                job.updated_at = now();
                save_job(state, job)?;
                let asset = download(state, &client, job, url).await?;
                job.asset_id = Some(asset.version_id);
                job.status = "succeeded".into();
                job.message = "视频片段已保存，请确认要使用的版本".into();
                return Ok(());
            }
            "FAILED" | "CANCELED" => {
                job.status = "failed".into();
                return Err(format!(
                    "远程视频任务失败：{}",
                    output["message"]
                        .as_str()
                        .unwrap_or("服务商没有提供详情")
                        .chars()
                        .take(200)
                        .collect::<String>()
                ));
            }
            "UNKNOWN" => {
                job.status = "unknown".into();
                return Err("远程任务状态未知或已过期；请核对服务商用量".into());
            }
            _ => return Err("远程视频任务状态无法识别；可继续查询原任务".into()),
        }
    }
}
fn ip_named_file_host(url: &Url) -> bool {
    url.scheme() == "https"
        && url.host_str() == Some("ai.wulusai.com")
        && url.path().starts_with("/workflow/files/")
        && url.username().is_empty()
        && url.password().is_none()
        && url.fragment().is_none()
}
fn certificate_matches_ip(der: &[u8], ip: std::net::IpAddr) -> bool {
    let der = rustls_pki_types::CertificateDer::from(der.to_vec());
    webpki::EndEntityCert::try_from(&der)
        .and_then(|cert| {
            cert.verify_is_valid_for_subject_name(&rustls_pki_types::ServerName::from(ip))
        })
        .is_ok()
}
fn html_response(response: &reqwest::Response) -> bool {
    response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.contains("text/html"))
}
async fn pinned_file_get(
    url: &Url,
    ip: std::net::IpAddr,
    ip_certificate: bool,
) -> AppResult<Option<reqwest::Response>> {
    let mut builder = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(180))
        .resolve("ai.wulusai.com", std::net::SocketAddr::new(ip, 443));
    if ip_certificate {
        // Only used after normal hostname verification fails for this exact file
        // host. The certificate chain is still required, and the caller checks
        // that the certificate names this connected address.
        builder = builder.danger_accept_invalid_hostnames(true).tls_info(true);
    }
    match builder
        .build()
        .map_err(|_| "无法初始化视频下载连接")?
        .get(url.clone())
        .send()
        .await
    {
        Ok(response) => Ok(Some(response)),
        Err(_) => Ok(None),
    }
}
async fn open_ip_named_file(url: Url) -> AppResult<reqwest::Response> {
    let host = url.host_str().unwrap_or("").to_owned();
    let ips = tokio::task::spawn_blocking(move || -> AppResult<Vec<std::net::IpAddr>> {
        let mut ips = Vec::new();
        for address in (host.as_str(), 443)
            .to_socket_addrs()
            .map_err(|_| "视频文件域名解析失败")?
        {
            if !ips.contains(&address.ip()) {
                ips.push(address.ip());
            }
        }
        Ok(ips)
    })
    .await
    .map_err(|_| "视频文件域名解析失败")??;
    if ips.is_empty() {
        return Err("视频文件域名没有可用地址；可继续查询原任务".into());
    }
    let mut saw_html = false;
    for ip in ips {
        for ip_certificate in [false, true] {
            let Some(response) = pinned_file_get(&url, ip, ip_certificate).await? else {
                continue;
            };
            if ip_certificate {
                let peer = response
                    .extensions()
                    .get::<reqwest::tls::TlsInfo>()
                    .and_then(|info| info.peer_certificate())
                    .ok_or("视频文件证书不可用")?;
                if !certificate_matches_ip(peer, ip) {
                    continue;
                }
            }
            if !response.status().is_success() || html_response(&response) {
                saw_html |= html_response(&response);
                continue;
            }
            return Ok(response);
        }
    }
    Err(if saw_html {
        "视频文件地址没有返回视频；可继续查询原任务".into()
    } else {
        "视频下载中断；可继续查询原任务".into()
    })
}
fn valid_download_url(value: &str, request: &VideoRequest) -> AppResult<Url> {
    let url = Url::parse(value).map_err(|_| "视频下载地址无效")?;
    let trusted = if let Some(settings) = &request.wulusai {
        wulusai::trusted_download(&url, settings)?
    } else {
        url.scheme() == "https"
            && url
                .host_str()
                .is_some_and(|host| host.ends_with(".aliyuncs.com"))
    };
    let fixture = cfg!(debug_assertions)
        && std::env::var_os("FRAME_STUDIO_TEST_DATA_DIR").is_some()
        && url.scheme() == "http"
        && matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"));
    if !(trusted || fixture)
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
    {
        return Err("视频下载地址不属于可信服务域名".into());
    }
    Ok(url)
}
async fn download(
    state: &WorkflowState,
    client: &Client,
    job: &VideoJob,
    value: &str,
) -> AppResult<VideoAsset> {
    let version_id = format!("{}-0", job.id);
    if let Ok(entry) = load_asset(state, &version_id) {
        if state
            .directory
            .join("assets")
            .join(&entry.file_name)
            .is_file()
        {
            return Ok(entry);
        }
    }
    let url = valid_download_url(value, &job.request)?;
    let response = match client.get(url.clone()).send().await {
        Ok(response) => response,
        Err(_) if ip_named_file_host(&url) => open_ip_named_file(url).await?,
        Err(_) => return Err("视频下载中断；可继续查询原任务".into()),
    };
    if !response.status().is_success() {
        return Err(format!(
            "下载视频返回 HTTP {}；可继续查询原任务",
            response.status().as_u16()
        ));
    }
    if response
        .content_length()
        .is_some_and(|size| size > MAX_VIDEO_BYTES)
    {
        return Err("视频超过 256 MB 上限".into());
    }
    let directory = state.directory.join("assets");
    tokio::fs::create_dir_all(&directory)
        .await
        .map_err(|_| "无法创建素材目录")?;
    let file_name = format!("{version_id}.mp4");
    let temporary = directory.join(format!("{version_id}.partial"));
    let mut file = tokio::fs::File::create(&temporary)
        .await
        .map_err(|_| "无法创建视频临时文件")?;
    let mut response = response;
    let mut length = 0u64;
    let mut prefix = Vec::new();
    let result: AppResult<()> = async {
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| "视频下载中断；可继续查询原任务")?
        {
            length += chunk.len() as u64;
            if length > MAX_VIDEO_BYTES {
                return Err("视频超过 256 MB 上限".into());
            }
            if prefix.len() < 12 {
                prefix.extend_from_slice(&chunk[..chunk.len().min(12 - prefix.len())]);
            }
            file.write_all(&chunk).await.map_err(|_| "视频写入失败")?;
        }
        file.flush().await.map_err(|_| "视频写入失败")?;
        if length < 12 || &prefix[4..8] != b"ftyp" {
            return Err("服务未返回有效 MP4 视频".into());
        }
        Ok(())
    }
    .await;
    drop(file);
    if let Err(error) = result {
        let _ = tokio::fs::remove_file(&temporary).await;
        return Err(error);
    }
    let metadata = match video_metadata::probe(&temporary).await {
        Ok(metadata) => metadata,
        Err(error) => {
            let _ = tokio::fs::remove_file(&temporary).await;
            return Err(error);
        }
    };
    tokio::fs::rename(&temporary, directory.join(&file_name))
        .await
        .map_err(|_| "无法保存视频原件")?;
    let entry = VideoAsset {
        sequence: job.request.sequence.clone(),
        asset_id: format!(
            "{}:{}:{}",
            job.request.context.workflow_id,
            job.request.context.node_id,
            job.request.context.shot_id
        ),
        version_id,
        context: job.request.context.clone(),
        first_frame_version_id: job.request.first_frame_version_id.clone(),
        job_id: job.id.clone(),
        duration: job.request.duration,
        resolution: job.request.resolution.clone(),
        bytes: length,
        created_at: now(),
        file_name,
        metadata: Some(metadata),
        source: if let Some(settings) = &job.request.wulusai {
            if settings.mode == wulusai::Mode::Frame {
                "wulusai-frame"
            } else {
                "wulusai-text"
            }
        } else {
            "wan"
        }
        .into(),
        name: None,
    };
    save_asset(state, &entry)?;
    Ok(entry)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ip_named_file_host_is_limited_to_the_known_file_path() {
        let allowed = Url::parse("https://ai.wulusai.com/workflow/files/clip.mp4").unwrap();
        assert!(ip_named_file_host(&allowed));
        assert!(!ip_named_file_host(
            &Url::parse("https://api.wulusai.com/workflow/files/clip.mp4").unwrap()
        ));
        assert!(!ip_named_file_host(
            &Url::parse("https://ai.wulusai.com.example/workflow/files/clip.mp4").unwrap()
        ));
        assert!(!ip_named_file_host(
            &Url::parse("http://ai.wulusai.com/workflow/files/clip.mp4").unwrap()
        ));
        assert!(!ip_named_file_host(
            &Url::parse("https://ai.wulusai.com/other/clip.mp4").unwrap()
        ));
        assert!(!ip_named_file_host(
            &Url::parse("https://user:secret@ai.wulusai.com/workflow/files/clip.mp4").unwrap()
        ));
        assert!(!certificate_matches_ip(
            b"not-a-certificate",
            "203.0.113.8".parse().unwrap()
        ));
    }

    #[test]
    fn fixed_size_reference_keeps_the_full_portrait_instead_of_cropping() {
        let mut image = image::RgbImage::from_pixel(300, 600, image::Rgb([0, 200, 0]));
        for x in 0..300 {
            image.put_pixel(x, 0, image::Rgb([255, 0, 0]));
            image.put_pixel(x, 599, image::Rgb([0, 0, 255]));
        }
        let fitted =
            fit_reference_frame(&image::DynamicImage::ImageRgb8(image), 854, 480).to_rgb8();
        assert_eq!(fitted.dimensions(), (854, 480));
        assert!(fitted.get_pixel(427, 0)[0] > 150);
        assert!(fitted.get_pixel(427, 479)[2] > 150);
        assert_eq!(*fitted.get_pixel(0, 240), image::Rgb([16, 18, 20]));
    }

    #[test]
    fn restart_only_resumes_jobs_with_remote_ids() {
        let directory = std::env::temp_dir().join(format!("frame-video-test-{}", uid()));
        std::fs::create_dir(&directory).unwrap();
        let state = WorkflowState {
            store: crate::workflow::storage::Store::open(&directory.join("test.sqlite")).unwrap(),
            active: std::sync::Mutex::new(None),
            media_active: std::sync::Mutex::new(None),
            video_active: std::sync::Mutex::new(std::collections::HashMap::new()),
            export_active: std::sync::Mutex::new(None),
            speech_active: std::sync::Mutex::new(None),
            transcription_active: std::sync::Mutex::new(None),
            model_pull: std::sync::Mutex::new(None),
            comfy_download: std::sync::Mutex::new(None),
            directory: directory.clone(),
        };
        let request = VideoRequest {
            sequence: None,
            wulusai: None,
            context: ShotContext {
                workflow_id: "w".into(),
                node_id: "n".into(),
                artifact_id: "v".into(),
                shot_id: "s".into(),
            },
            first_frame_version_id: "frame".into(),
            region: "singapore".into(),
            prompt: "cat moves".into(),
            negative_prompt: String::new(),
            duration: 5,
            resolution: "720P".into(),
        };
        let known = VideoJob {
            id: "known".into(),
            request: request.clone(),
            task_id: Some("remote-id".into()),
            status: "running".into(),
            message: String::new(),
            created_at: now(),
            updated_at: now(),
            asset_id: None,
            estimated_cost_micro_usd: 0,
        };
        let uncertain = VideoJob {
            id: "uncertain".into(),
            request,
            task_id: None,
            status: "submitting".into(),
            message: String::new(),
            created_at: now(),
            updated_at: now(),
            asset_id: None,
            estimated_cost_micro_usd: 0,
        };
        // Reservation must exclude the same shot even before its row is saved.
        reserve(&state, &known).unwrap();
        assert!(reserve(&state, &uncertain).is_err());
        state.video_active.lock().unwrap().clear();
        save_job(&state, &known).unwrap();
        save_job(&state, &uncertain).unwrap();
        recover(&state).unwrap();
        assert_eq!(load_job(&state, "known").unwrap().status, "paused");
        assert_eq!(load_job(&state, "uncertain").unwrap().status, "unknown");
        drop(state);
        std::fs::remove_dir_all(directory).unwrap();
    }
}

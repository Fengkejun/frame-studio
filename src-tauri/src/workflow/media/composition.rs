//! Local timeline and MP4 export. Inputs are immutable asset versions; no
//! arbitrary command fragments or filesystem paths are accepted from a draft.
use super::*;
use crate::workflow::{ActiveRun, WorkflowState};
use serde_json::{json, Value};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{atomic::Ordering, Arc},
    time::Duration,
};
use tauri::Manager;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
pub mod presentation;

pub(super) const MAX_AUDIO_BYTES: usize = 20 * 1024 * 1024;

#[derive(Clone, Copy, Default, Serialize, Deserialize, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum ExportQuality {
    Compact,
    #[default]
    Balanced,
    High,
}

impl ExportQuality {
    fn encoding(self) -> (&'static str, &'static str) {
        match self {
            Self::Compact => ("fast", "26"),
            Self::Balanced => ("medium", "20"),
            Self::High => ("slow", "18"),
        }
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TimelineClip {
    pub version_id: String,
    pub trim_start_ms: u32,
    pub trim_end_ms: u32,
    pub caption: String,
    #[serde(default)]
    pub crop: presentation::FrameCrop,
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Composition {
    pub workflow_id: String,
    pub clips: Vec<TimelineClip>,
    pub aspect: String,
    pub resolution: u16,
    #[serde(default)]
    pub quality: ExportQuality,
    #[serde(default)]
    pub fit: presentation::FrameFit,
    #[serde(default)]
    pub voice_cues: Vec<presentation::VoiceCue>,
    pub music_version_id: Option<String>,
    pub voice_version_id: Option<String>,
    #[serde(default)]
    pub voice_start_ms: u32,
    #[serde(default)]
    pub effects: editing::TimelineEffects,
    pub music_volume: u8,
    #[serde(default)]
    pub subtitle_version_id: Option<String>,
    pub subtitle_format: String,
    pub subtitle_text: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioAsset {
    pub version_id: String,
    pub workflow_id: String,
    pub name: String,
    pub file_name: String,
    pub bytes: usize,
    pub duration_ms: u32,
    pub created_at: u64,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportJob {
    pub id: String,
    pub workflow_id: String,
    pub draft: Composition,
    pub output_path: String,
    pub cover_path: Option<String>,
    pub status: String,
    pub progress: u8,
    pub message: String,
    pub created_at: u64,
    pub updated_at: u64,
}

pub(super) fn binary(name: &str) -> PathBuf {
    let filename = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_owned()
    };
    let prepared = if cfg!(debug_assertions) {
        Some(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("binaries")
                .join(format!(
                    "{name}-{}{}",
                    env!("FRAME_STUDIO_BUILD_TARGET"),
                    if cfg!(windows) { ".exe" } else { "" }
                )),
        )
    } else {
        None
    };
    resolve_binary(
        &filename,
        std::env::current_exe().ok().as_deref(),
        prepared.as_deref(),
    )
}

fn resolve_binary(filename: &str, executable: Option<&Path>, prepared: Option<&Path>) -> PathBuf {
    if let Some(exe) = executable {
        let sibling = exe.with_file_name(filename);
        if sibling.is_file() {
            return sibling;
        }
    }
    if let Some(path) = prepared.filter(|path| path.is_file()) {
        return path.to_owned();
    }
    PathBuf::from(filename)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportToolsStatus {
    ffmpeg: bool,
    ffprobe: bool,
    h264: bool,
    aac: bool,
    subtitles: bool,
    transitions: bool,
    audio_fades: bool,
    ready: bool,
    message: String,
}

async fn tool_output(name: &str, arguments: &[&str]) -> Option<String> {
    let mut command = tokio::process::Command::new(binary(name));
    command.args(arguments).kill_on_drop(true);
    let output = tokio::time::timeout(Duration::from_secs(8), command.output())
        .await
        .ok()?
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

fn has_capability(list: &str, name: &str) -> bool {
    list.lines()
        .any(|line| line.split_whitespace().nth(1) == Some(name))
}

#[tauri::command]
pub async fn check_export_tools() -> ExportToolsStatus {
    let (ffmpeg_version, ffprobe_version) = tokio::join!(
        tool_output("ffmpeg", &["-version"]),
        tool_output("ffprobe", &["-version"])
    );
    let ffmpeg = ffmpeg_version.is_some();
    let ffprobe = ffprobe_version.is_some();
    let (encoders, filters) = if ffmpeg {
        tokio::join!(
            tool_output("ffmpeg", &["-hide_banner", "-encoders"]),
            tool_output("ffmpeg", &["-hide_banner", "-filters"])
        )
    } else {
        (None, None)
    };
    let h264 = encoders
        .as_deref()
        .is_some_and(|list| has_capability(list, "libx264"));
    let aac = encoders
        .as_deref()
        .is_some_and(|list| has_capability(list, "aac"));
    let subtitles = filters
        .as_deref()
        .is_some_and(|list| has_capability(list, "subtitles"));
    let transitions = filters
        .as_deref()
        .is_some_and(|list| has_capability(list, "xfade"));
    let audio_fades = filters
        .as_deref()
        .is_some_and(|list| has_capability(list, "afade"));
    let ready = ffmpeg && ffprobe && h264 && aac && subtitles && transitions && audio_fades;
    let message = if !ffmpeg || !ffprobe {
        "未找到 FFmpeg 或 FFprobe；请安装工具或使用包含它们的安装包"
    } else if !ready {
        "FFmpeg 缺少 H.264、AAC 编码器、字幕、转场或音频淡化滤镜"
    } else {
        "本机合成工具可用，支持 H.264、AAC、字幕、转场与音频淡化"
    };
    ExportToolsStatus {
        ffmpeg,
        ffprobe,
        h264,
        aac,
        subtitles,
        transitions,
        audio_fades,
        ready,
        message: message.into(),
    }
}

fn workflow_exists(state: &WorkflowState, id: &str) -> AppResult<()> {
    let exists: bool = state
        .store
        .db()?
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM workflows WHERE id=?1)",
            [id],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    if exists {
        Ok(())
    } else {
        Err("项目不存在，请先保存工作流".into())
    }
}

fn validate_draft(draft: &Composition) -> AppResult<()> {
    editing::validate_effects(&draft.effects)?;
    presentation::validate_voice_cues(draft, None)?;
    if draft
        .clips
        .iter()
        .any(|clip| !presentation::crop_is_valid(clip.crop))
    {
        return Err("画面取景须留在原画面内，宽高至少为 5%".into());
    }
    if draft.workflow_id.is_empty()
        || draft.workflow_id.len() > 128
        || draft.clips.len() > 24
        || !["9:16", "16:9", "1:1"].contains(&draft.aspect.as_str())
        || ![720, 1080].contains(&draft.resolution)
        || draft.music_volume > 100
        || draft.voice_start_ms > 1_440_000
        || !["none", "srt", "vtt"].contains(&draft.subtitle_format.as_str())
        || draft.subtitle_text.len() > 100_000
        || draft.clips.iter().any(|clip| {
            clip.version_id.len() > 128
                || clip.version_id.is_empty()
                || clip.trim_end_ms <= clip.trim_start_ms
                || clip.trim_end_ms - clip.trim_start_ms > 60_000
                || clip.caption.chars().count() > 500
        })
    {
        return Err("时间线参数无效或超过限制".into());
    }
    if draft
        .clips
        .iter()
        .map(|clip| &clip.version_id)
        .collect::<HashSet<_>>()
        .len()
        != draft.clips.len()
    {
        return Err("时间线中不能重复使用同一视频版本".into());
    }
    if (draft.subtitle_format == "none" && !draft.subtitle_text.is_empty())
        || (draft.subtitle_format != "none" && draft.subtitle_text.trim().is_empty())
    {
        return Err("字幕格式与导入内容不一致".into());
    }
    Ok(())
}

fn save_draft(state: &WorkflowState, draft: &Composition) -> AppResult<()> {
    let duration = draft
        .voice_version_id
        .as_ref()
        .map(|id| audio(state, id).map(|a| a.duration_ms))
        .transpose()?;
    presentation::validate_voice_cues(draft, duration)?;
    let db = state.store.db()?;
    for clip in &draft.clips {
        super::cleanup::require_version(&db, "video_assets", &clip.version_id)?;
    }
    for id in [&draft.voice_version_id, &draft.music_version_id]
        .into_iter()
        .flatten()
    {
        super::cleanup::require_version(&db, "audio_assets", id)?;
    }
    db.execute(
        "INSERT INTO compositions VALUES (?1,?2,?3) ON CONFLICT(workflow_id) DO UPDATE SET json=excluded.json,updated_at=excluded.updated_at",
        params![draft.workflow_id, serde_json::to_string(draft).map_err(|e|e.to_string())?, now()],
    ).map_err(|e|e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn get_composition(
    state: tauri::State<WorkflowState>,
    workflow_id: String,
) -> AppResult<Option<Composition>> {
    let json: Option<String> = state
        .store
        .db()?
        .query_row(
            "SELECT json FROM compositions WHERE workflow_id=?1",
            [&workflow_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    json.map(|data| serde_json::from_str(&data).map_err(|e| e.to_string()))
        .transpose()
}

#[tauri::command]
pub fn save_composition(state: tauri::State<WorkflowState>, draft: Composition) -> AppResult<()> {
    validate_draft(&draft)?;
    workflow_exists(&state, &draft.workflow_id)?;
    save_draft(&state, &draft)
}

pub(super) fn audio(state: &WorkflowState, id: &str) -> AppResult<AudioAsset> {
    let json: String = state
        .store
        .db()?
        .query_row("SELECT json FROM audio_assets WHERE id=?1", [id], |row| {
            row.get(0)
        })
        .map_err(|_| "音频素材不存在")?;
    serde_json::from_str(&json).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_audio_assets(
    state: tauri::State<WorkflowState>,
    workflow_id: String,
) -> AppResult<Vec<AudioAsset>> {
    let db = state.store.db()?;
    let mut query = db
        .prepare(
            "SELECT json FROM audio_assets WHERE workflow_id=?1 ORDER BY created_at DESC, rowid DESC LIMIT 100",
        )
        .map_err(|e| e.to_string())?;
    let result = query
        .query_map([workflow_id], |row| row.get::<_, String>(0))
        .map_err(|e| e.to_string())?
        .map(|row| {
            serde_json::from_str(&row.map_err(|e| e.to_string())?).map_err(|e| e.to_string())
        })
        .collect();
    result
}

fn probe_duration(path: &Path) -> AppResult<u32> {
    let output = std::process::Command::new(binary("ffprobe"))
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "default=nw=1:nk=1",
        ])
        .arg(path)
        .output()
        .map_err(|_| "未找到 FFprobe，请安装 FFmpeg 或使用包含工具的应用包")?;
    let seconds: f64 = String::from_utf8_lossy(&output.stdout)
        .trim()
        .parse()
        .map_err(|_| "媒体文件无法读取时长")?;
    if !output.status.success() || !seconds.is_finite() || !(0.1..=3600.0).contains(&seconds) {
        return Err("媒体文件时长无效".into());
    }
    Ok((seconds * 1000.0).round() as u32)
}

fn probe_audio_duration(path: &Path) -> AppResult<u32> {
    let output = std::process::Command::new(binary("ffprobe"))
        .args([
            "-v",
            "error",
            "-select_streams",
            "a:0",
            "-show_entries",
            "stream=codec_type",
            "-of",
            "csv=p=0",
        ])
        .arg(path)
        .output()
        .map_err(|_| "未找到 FFprobe")?;
    if !output.status.success() || String::from_utf8_lossy(&output.stdout).trim() != "audio" {
        return Err("文件没有可解码的音频流".into());
    }
    probe_duration(path)
}

#[tauri::command]
pub async fn import_audio(
    app: tauri::AppHandle,
    workflow_id: String,
    name: String,
    bytes: Vec<u8>,
) -> AppResult<AudioAsset> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<WorkflowState>();
        store_audio(&state, workflow_id, name, bytes, uid())
    })
    .await
    .map_err(|_| "音频导入中断")?
}

pub(super) fn store_audio(
    state: &WorkflowState,
    workflow_id: String,
    name: String,
    bytes: Vec<u8>,
    version_id: String,
) -> AppResult<AudioAsset> {
    workflow_exists(state, &workflow_id)?;
    let ext = Path::new(&name)
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !["mp3", "wav", "m4a", "aac", "flac", "ogg"].contains(&ext.as_str())
        || name.len() > 255
        || bytes.is_empty()
        || bytes.len() > MAX_AUDIO_BYTES
    {
        return Err("音频需为 MP3、WAV、M4A、AAC、FLAC 或 OGG，且不超过 20 MB".into());
    }
    if uuid::Uuid::parse_str(&version_id).is_err() {
        return Err("音频版本 ID 无效".into());
    }
    let file_name = format!("{version_id}.{ext}");
    let path = state.directory.join("assets").join(&file_name);
    std::fs::create_dir_all(path.parent().ok_or("素材目录无效")?).map_err(|e| e.to_string())?;
    if path.exists() {
        return Err("音频版本已存在".into());
    }
    let temporary = path.with_extension(format!("{ext}.part"));
    std::fs::write(&temporary, &bytes).map_err(|_| "保存音频文件失败")?;
    let duration_ms = match probe_audio_duration(&temporary) {
        Ok(value) => value,
        Err(error) => {
            let _ = std::fs::remove_file(&temporary);
            return Err(error);
        }
    };
    std::fs::rename(&temporary, &path).map_err(|_| "保存音频版本失败")?;
    let entry = AudioAsset {
        version_id: version_id.clone(),
        workflow_id: workflow_id.clone(),
        name,
        file_name,
        bytes: bytes.len(),
        duration_ms,
        created_at: now(),
    };
    if let Err(error) = state.store.db()?.execute(
        "INSERT INTO audio_assets VALUES (?1,?2,?3,?4)",
        params![
            version_id,
            workflow_id,
            serde_json::to_string(&entry).map_err(|e| e.to_string())?,
            entry.created_at
        ],
    ) {
        let _ = std::fs::remove_file(&path);
        return Err(error.to_string());
    }
    Ok(entry)
}

#[tauri::command]
pub async fn audio_preview(app: tauri::AppHandle, version_id: String) -> AppResult<String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<WorkflowState>();
        let entry = audio(&state, &version_id)?;
        let path = state.directory.join("assets").join(&entry.file_name);
        let metadata = std::fs::metadata(&path).map_err(|_| "音频原文件已丢失")?;
        if metadata.len() > MAX_AUDIO_BYTES as u64 {
            return Err("音频文件超过试听限制".into());
        }
        let mime = match path.extension().and_then(|ext| ext.to_str()) {
            Some("wav") => "audio/wav",
            Some("mp3") => "audio/mpeg",
            Some("m4a") => "audio/mp4",
            Some("aac") => "audio/aac",
            Some("flac") => "audio/flac",
            Some("ogg") => "audio/ogg",
            _ => return Err("音频格式无效".into()),
        };
        let bytes = std::fs::read(path).map_err(|_| "读取音频失败")?;
        if bytes.len() > MAX_AUDIO_BYTES {
            return Err("音频文件超过试听限制".into());
        }
        Ok(format!("data:{mime};base64,{}", STANDARD.encode(bytes)))
    })
    .await
    .map_err(|_| "音频试听中断")?
}

fn save_job(state: &WorkflowState, job: &ExportJob) -> AppResult<()> {
    state.store.db()?.execute(
        "INSERT INTO export_jobs VALUES (?1,?2,?3,?4) ON CONFLICT(id) DO UPDATE SET json=excluded.json",
        params![job.id, job.workflow_id, serde_json::to_string(job).map_err(|e|e.to_string())?, job.created_at]
    ).map_err(|e|e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn list_export_jobs(
    state: tauri::State<WorkflowState>,
    workflow_id: String,
) -> AppResult<Vec<ExportJob>> {
    let db = state.store.db()?;
    let mut query = db
        .prepare(
            "SELECT json FROM export_jobs WHERE workflow_id=?1 ORDER BY created_at DESC, rowid DESC LIMIT 50",
        )
        .map_err(|e| e.to_string())?;
    let result = query
        .query_map([workflow_id], |row| row.get::<_, String>(0))
        .map_err(|e| e.to_string())?
        .map(|row| {
            serde_json::from_str(&row.map_err(|e| e.to_string())?).map_err(|e| e.to_string())
        })
        .collect();
    result
}

fn export_preview_path(job: &ExportJob) -> AppResult<PathBuf> {
    use std::io::Read;
    if job.status != "succeeded" {
        return Err("成片尚未完成导出".into());
    }
    let path = Path::new(&job.output_path)
        .canonicalize()
        .map_err(|_| "成片文件已移动或删除，请重新导出")?;
    if !path.is_file()
        || !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("mp4"))
    {
        return Err("成片文件格式无效".into());
    }
    // Only expose the exact completed MP4, never its parent directory.
    let mut header = [0u8; 12];
    std::fs::File::open(&path)
        .and_then(|mut file| file.read_exact(&mut header))
        .map_err(|_| "成片文件读取失败")?;
    if &header[4..8] != b"ftyp" {
        return Err("成片文件格式无效".into());
    }
    Ok(path)
}

#[tauri::command]
pub async fn export_preview(app: tauri::AppHandle, id: String) -> AppResult<String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<WorkflowState>();
        let saved: Option<String> = state
            .store
            .db()?
            .query_row("SELECT json FROM export_jobs WHERE id=?1", [&id], |row| {
                row.get(0)
            })
            .optional()
            .map_err(|e| e.to_string())?;
        let job: ExportJob =
            serde_json::from_str(&saved.ok_or("导出记录不存在")?).map_err(|e| e.to_string())?;
        let path = export_preview_path(&job)?;
        app.asset_protocol_scope()
            .allow_file(&path)
            .map_err(|e| e.to_string())?;
        Ok(path.to_string_lossy().into_owned())
    })
    .await
    .map_err(|_| "成片预览任务异常".to_string())?
}

pub fn collect_export(
    state: &WorkflowState,
    workflow_id: &str,
    video_artifact: &Artifact,
) -> AppResult<Option<Value>> {
    if video_artifact.kind != NodeKind::Video {
        return Err("成片节点需要视频节点结果".into());
    }
    validate_output(&NodeKind::Video, &video_artifact.value)?;
    let approved: HashSet<&str> = video_artifact.value["clips"]
        .as_array()
        .ok_or("视频片段列表无效")?
        .iter()
        .filter_map(|clip| clip["versionId"].as_str())
        .collect();
    let saved: Option<String> = state
        .store
        .db()?
        .query_row(
            "SELECT json FROM compositions WHERE workflow_id=?1",
            [workflow_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let Some(saved) = saved else {
        return Ok(None);
    };
    let current: Composition = serde_json::from_str(&saved).map_err(|e| e.to_string())?;
    let db = state.store.db()?;
    let mut query = db
        .prepare(
            "SELECT json FROM export_jobs WHERE workflow_id=?1 ORDER BY created_at DESC, rowid DESC LIMIT 50",
        )
        .map_err(|e| e.to_string())?;
    let rows = query
        .query_map([workflow_id], |row| row.get::<_, String>(0))
        .map_err(|e| e.to_string())?;
    for row in rows {
        let job: ExportJob =
            serde_json::from_str(&row.map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        if job.status == "succeeded"
            && job.draft == current
            && job
                .draft
                .clips
                .iter()
                .all(|clip| approved.contains(clip.version_id.as_str()))
            && Path::new(&job.output_path).is_file()
        {
            let duration_ms = editing::layout(&job.draft)?.total_ms;
            return Ok(Some(
                json!({"exportId":job.id,"outputPath":job.output_path,"durationMs":duration_ms,
                "aspect":job.draft.aspect,"resolution":job.draft.resolution,
                "clipVersionIds":job.draft.clips.iter().map(|clip|&clip.version_id).collect::<Vec<_>>()}),
            ));
        }
    }
    Ok(None)
}

pub fn recover(state: &WorkflowState) -> AppResult<()> {
    let jobs: Vec<ExportJob> = {
        let db = state.store.db()?;
        let mut query = db
            .prepare("SELECT json FROM export_jobs")
            .map_err(|e| e.to_string())?;
        let result = query
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(|e| e.to_string())?
            .map(|row| {
                serde_json::from_str(&row.map_err(|e| e.to_string())?).map_err(|e| e.to_string())
            })
            .collect::<AppResult<_>>()?;
        result
    };
    for mut job in jobs {
        if job.status == "running" {
            job.status = "interrupted".into();
            job.message = "应用退出，导出已中断；可重新导出".into();
            job.updated_at = now();
            let _ = std::fs::remove_file(temporary_output(&job));
            save_job(state, &job)?;
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn choose_export_path(app: tauri::AppHandle) -> AppResult<Option<String>> {
    if cfg!(debug_assertions) && std::env::var_os("FRAME_STUDIO_TEST_DATA_DIR").is_some() {
        if let Some(path) = std::env::var_os("FRAME_STUDIO_TEST_EXPORT_PATH") {
            let base = PathBuf::from(path);
            if !base.exists() {
                return Ok(Some(base.to_string_lossy().into_owned()));
            }
            let stem = base
                .file_stem()
                .and_then(|value| value.to_str())
                .unwrap_or("export");
            for number in 2..=100 {
                let candidate = base.with_file_name(format!("{stem}-{number}.mp4"));
                if !candidate.exists() {
                    return Ok(Some(candidate.to_string_lossy().into_owned()));
                }
            }
            return Err("测试目录中的导出文件过多".into());
        }
    }
    let window = app.get_webview_window("main").ok_or("窗口不可用")?;
    tauri::async_runtime::spawn_blocking(move || {
        rfd::FileDialog::new()
            .set_parent(&window)
            .add_filter("MP4 视频", &["mp4"])
            .set_file_name("frame-studio.mp4")
            .save_file()
            .map(|path| path.to_string_lossy().into_owned())
    })
    .await
    .map_err(|_| "保存对话框中断".into())
}

struct ResolvedClip {
    path: PathBuf,
    start_ms: u32,
    end_ms: u32,
    caption: String,
}

fn resolve_inputs(
    state: &WorkflowState,
    draft: &Composition,
) -> AppResult<(Vec<ResolvedClip>, Vec<PathBuf>)> {
    let mut clips = Vec::new();
    for clip in &draft.clips {
        let json: String = state
            .store
            .db()?
            .query_row(
                "SELECT json FROM video_assets WHERE id=?1",
                [&clip.version_id],
                |row| row.get(0),
            )
            .map_err(|_| "视频版本不存在")?;
        let entry: video::VideoAsset = serde_json::from_str(&json).map_err(|e| e.to_string())?;
        if entry.context.workflow_id != draft.workflow_id {
            return Err("视频版本不属于当前项目".into());
        }
        validate_context(state, &entry.context)?;
        let frame: Option<String> = state.store.db()?.query_row(
            "SELECT version_id FROM first_frames WHERE workflow_id=?1 AND node_id=?2 AND artifact_id=?3 AND shot_id=?4",
            params![draft.workflow_id, entry.context.node_id, entry.context.artifact_id, entry.context.shot_id], |row|row.get(0)
        ).optional().map_err(|e|e.to_string())?;
        if let Some(plan) = &entry.sequence {
            video::sequence::validate(state, &entry.context, plan, entry.duration)?;
        }
        if !(entry.sequence.is_some() && entry.first_frame_version_id.is_empty())
            && frame.as_deref() != Some(&entry.first_frame_version_id)
        {
            return Err("源首帧已变化，请重新生成镜头视频".into());
        }
        let selected: Option<String> = state.store.db()?.query_row(
            "SELECT version_id FROM selected_videos WHERE workflow_id=?1 AND node_id=?2 AND artifact_id=?3 AND shot_id=?4",
            params![draft.workflow_id, entry.context.node_id, entry.context.artifact_id, entry.context.shot_id], |row|row.get(0)
        ).optional().map_err(|e|e.to_string())?;
        if selected.as_deref() != Some(&clip.version_id) {
            return Err("时间线含有已更换的视频版本，请重新选择".into());
        }
        let path = state.directory.join("assets").join(entry.file_name);
        if !path.is_file() {
            return Err("视频原文件已丢失".into());
        }
        let actual = probe_duration(&path)?;
        if clip.trim_end_ms > actual + 50 {
            return Err(format!("片段实际时长不足：最多 {} 毫秒", actual));
        }
        clips.push(ResolvedClip {
            path,
            start_ms: clip.trim_start_ms,
            end_ms: clip.trim_end_ms,
            caption: clip.caption.clone(),
        });
    }
    let mut audio_paths = Vec::new();
    for id in [&draft.music_version_id, &draft.voice_version_id]
        .into_iter()
        .flatten()
    {
        let entry = audio(state, id)?;
        if entry.workflow_id != draft.workflow_id {
            return Err("音频版本不属于当前项目".into());
        }
        let path = state.directory.join("assets").join(entry.file_name);
        if !path.is_file() {
            return Err("音频原文件已丢失".into());
        }
        audio_paths.push(path);
    }
    Ok((clips, audio_paths))
}

fn dimensions(aspect: &str, resolution: u16) -> (u16, u16) {
    match aspect {
        "9:16" => (resolution, resolution * 16 / 9),
        "1:1" => (resolution, resolution),
        _ => (resolution * 16 / 9, resolution),
    }
}

fn srt_time(ms: u64) -> String {
    format!(
        "{:02}:{:02}:{:02},{:03}",
        ms / 3_600_000,
        (ms / 60_000) % 60,
        (ms / 1000) % 60,
        ms % 1000
    )
}

fn subtitles(draft: &Composition, clips: &[ResolvedClip]) -> Option<(String, String)> {
    if draft.subtitle_format != "none" {
        return Some((
            format!("captions.{}", draft.subtitle_format),
            draft.subtitle_text.clone(),
        ));
    }
    let mut content = String::new();
    let layout = editing::layout(draft).ok()?;
    let mut count = 0;
    for (index, clip) in clips.iter().enumerate() {
        let cue = draft
            .voice_cues
            .iter()
            .find(|cue| cue.clip_version_id == draft.clips[index].version_id);
        let position = u64::from(layout.starts_ms[index])
            + if index > 0 {
                u64::from(layout.overlap_ms / 2)
            } else {
                0
            };
        let end = if let Some(cue) = cue {
            position + u64::from(cue.source_end_ms - cue.source_start_ms)
        } else if index + 1 < clips.len() {
            u64::from(layout.starts_ms[index + 1] + layout.overlap_ms / 2)
        } else {
            u64::from(layout.total_ms)
        };
        if !clip.caption.trim().is_empty() {
            count += 1;
            content.push_str(&format!(
                "{count}\n{} --> {}\n{}\n\n",
                srt_time(position),
                srt_time(end),
                clip.caption.trim().replace(['\r', '\n'], " ")
            ));
        }
    }
    if count == 0 {
        None
    } else {
        Some(("captions.srt".into(), content))
    }
}

fn temporary_output(job: &ExportJob) -> PathBuf {
    let final_path = Path::new(&job.output_path);
    final_path.with_file_name(format!(".frame-studio-{}.partial.mp4", job.id))
}

fn voice_filter(input: usize, total_ms: u64, offset_ms: u32, fades: &str, output: &str) -> String {
    format!("[{input}:a]asetpts=PTS-STARTPTS,adelay={offset_ms}:all=1,apad,atrim=duration={:.3}{fades}[{output}]", total_ms as f64 / 1000.0)
}

fn audio_asset_duration(state: &WorkflowState, id: &str) -> AppResult<u32> {
    Ok(audio(state, id)?.duration_ms)
}

async fn render(
    state: &WorkflowState,
    job: &mut ExportJob,
    cancel: Arc<std::sync::atomic::AtomicBool>,
) -> AppResult<()> {
    let (clips, audio) = resolve_inputs(state, &job.draft)?;
    let layout = editing::layout(&job.draft)?;
    let total_ms = u64::from(layout.total_ms);
    let voice_duration = job
        .draft
        .voice_version_id
        .as_ref()
        .map(|id| audio_asset_duration(state, id))
        .transpose()?;
    presentation::validate_voice_cues(&job.draft, voice_duration)?;
    let music_fades = if job.draft.music_version_id.is_some() {
        editing::fades(
            0,
            layout.total_ms,
            job.draft.effects.music_fade_in_ms,
            job.draft.effects.music_fade_out_ms,
        )
    } else {
        String::new()
    };
    let voice_fades = voice_duration
        .map(|duration| {
            editing::fades(
                job.draft.voice_start_ms,
                duration.min(layout.total_ms - job.draft.voice_start_ms),
                job.draft.effects.voice_fade_in_ms,
                job.draft.effects.voice_fade_out_ms,
            )
        })
        .unwrap_or_default();
    let (width, height) = dimensions(&job.draft.aspect, job.draft.resolution);
    let work = state.directory.join(format!("export-{}", job.id));
    tokio::fs::create_dir_all(&work)
        .await
        .map_err(|_| "无法创建导出工作目录")?;
    let result = async {
        let mut command = tokio::process::Command::new(binary("ffmpeg"));
        command.args(["-hide_banner","-nostdin","-n","-loglevel","error","-filter_complex_threads","1","-progress","pipe:1"]);
        for clip in &clips { command.arg("-i").arg(&clip.path); }
        for (index,path) in audio.iter().enumerate() {
            if index == 0 && job.draft.music_version_id.is_some() { command.args(["-stream_loop","-1"]); }
            command.arg("-i").arg(path);
        }
        let mut filters = Vec::new();
        for (index,clip) in clips.iter().enumerate() {
            filters.push(format!("[{index}:v]trim=start={:.3}:end={:.3},setpts=PTS-STARTPTS,fps=30,tpad=stop_mode=clone:stop_duration=0.1,trim=end_frame={},setsar=1,settb=AVTB[s{index}]", f64::from(clip.start_ms)/1000.0, f64::from(clip.end_ms)/1000.0, layout.duration_frames[index]));
            let crop = job
                .draft
                .clips
                .get(index)
                .map(|item| item.crop)
                .unwrap_or_default();
            filters.push(presentation::video_filter(index, width, height, job.draft.fit, crop));
        }
        filters.extend(editing::video_join(&job.draft, &layout));
        let captions = if let Some(id) = &job.draft.subtitle_version_id {
            let source = super::subtitles::asset(state, id)?;
            let aligned = super::subtitles::align_cues(&source.cues, job.draft.voice_start_ms, total_ms as u32)?;
            (!aligned.is_empty()).then(|| ("captions.srt".into(), super::subtitles::to_srt(&aligned)))
        } else { subtitles(&job.draft, &clips) };
        if let Some((name, content)) = captions {
            tokio::fs::write(work.join(&name), content).await.map_err(|_|"无法写入字幕")?;
            filters.push(format!("[joined]subtitles={name}[video]"));
        } else { filters.push("[joined]null[video]".into()); }
        let base = clips.len();
        match (job.draft.music_version_id.is_some(),job.draft.voice_version_id.is_some()) {
            (true,true) => {
                filters.push(format!("[{base}:a]atrim=duration={:.3},asetpts=PTS-STARTPTS,volume={:.2}{music_fades}[music]", total_ms as f64/1000.0, f64::from(job.draft.music_volume)/100.0));
                filters.extend(presentation::voice_filters(&job.draft, &layout, base+1, &voice_fades, "voice"));
                filters.push("[music][voice]amix=inputs=2:duration=first:normalize=0[audio]".into());
            }
            (true,false) => filters.push(format!("[{base}:a]atrim=duration={:.3},asetpts=PTS-STARTPTS,volume={:.2}{music_fades}[audio]", total_ms as f64/1000.0, f64::from(job.draft.music_volume)/100.0)),
            (false,true) => filters.extend(presentation::voice_filters(&job.draft, &layout, base, &voice_fades, "audio")),
            (false,false) => {},
        }
        command.arg("-filter_complex").arg(filters.join(";"))
            .args(["-map","[video]"]);
        if !audio.is_empty() { command.args(["-map","[audio]","-c:a","aac","-b:a","192k"]); }
        let (preset, crf) = job.draft.quality.encoding();
        command.args(["-c:v","libx264","-preset",preset,"-crf",crf,"-pix_fmt","yuv420p","-movflags","+faststart","-f","mp4"])
            .arg(temporary_output(job)).current_dir(&work)
            .stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
        let mut child = command.spawn().map_err(|_|"未找到 FFmpeg 或无法启动导出进程")?;
        let stdout = child.stdout.take().ok_or("无法读取导出进度")?;
        let mut lines = BufReader::new(stdout).lines();
        let status = loop {
            tokio::select! {
                line = lines.next_line() => {
                    if let Some(line) = line.map_err(|_|"导出进度中断")? {
                        if let Some(value) = line.strip_prefix("out_time=") {
                            let parts: Vec<f64> = value.split(':').filter_map(|part|part.parse().ok()).collect();
                            if parts.len() == 3 {
                                let ms = ((parts[0]*3600.0+parts[1]*60.0+parts[2])*1000.0) as u64;
                                let progress = ((ms.saturating_mul(99))/total_ms.max(1)).min(99) as u8;
                                if progress > job.progress { job.progress = progress; job.updated_at = now(); save_job(state,job)?; }
                            }
                        }
                    }
                }
                result = child.wait() => break result.map_err(|_|"导出进程中断")?,
                _ = tokio::time::sleep(Duration::from_millis(200)) => {
                    if cancel.load(Ordering::SeqCst) { child.kill().await.map_err(|_|"停止导出失败")?; return Err("已停止导出".into()); }
                }
            }
        };
        let mut errors = Vec::new();
        if let Some(stderr) = child.stderr.take() { stderr.take(8192).read_to_end(&mut errors).await.map_err(|_|"读取导出错误失败")?; }
        if !status.success() { return Err(format!("FFmpeg 导出失败：{}",String::from_utf8_lossy(&errors).chars().take(400).collect::<String>())); }
        let output = temporary_output(job);
        if tokio::fs::metadata(&output).await.map_err(|_|"MP4 导出文件未生成")?.len() < 12 { return Err("MP4 导出文件为空".into()); }
        if Path::new(&job.output_path).exists() { return Err("目标文件已存在，请选择其他名称".into()); }
        tokio::fs::rename(output, &job.output_path).await.map_err(|_|"无法保存最终 MP4")?;
        let destination = Path::new(&job.output_path);
        let stem = destination.file_stem().and_then(|value|value.to_str()).unwrap_or("frame-studio");
        let cover = destination.with_file_name(format!("{stem}.cover.jpg"));
        if !cover.exists() {
            let rendered = tokio::process::Command::new(binary("ffmpeg"))
                .args(["-hide_banner","-nostdin","-n","-loglevel","error","-ss","0.1","-i"])
                .arg(destination).args(["-frames:v","1","-q:v","2"])
                .arg(&cover).output().await;
            if rendered.is_ok_and(|result|result.status.success() && cover.is_file()) {
                job.cover_path = Some(cover.to_string_lossy().into_owned());
            }
        }
        Ok(())
    }.await;
    let _ = tokio::fs::remove_file(temporary_output(job)).await;
    let _ = tokio::fs::remove_dir_all(work).await;
    result
}

#[tauri::command]
pub fn start_export(
    app: tauri::AppHandle,
    state: tauri::State<WorkflowState>,
    draft: Composition,
    output_path: String,
) -> AppResult<ExportJob> {
    validate_draft(&draft)?;
    if draft.clips.is_empty() {
        return Err("时间线至少需要一个视频片段".into());
    }
    let layout = editing::layout(&draft)?;
    let voice_duration = draft
        .voice_version_id
        .as_ref()
        .map(|id| audio_asset_duration(&state, id))
        .transpose()?;
    editing::validate_audio(&draft, layout.total_ms, voice_duration)?;
    workflow_exists(&state, &draft.workflow_id)?;
    let path = Path::new(&output_path);
    if !path.is_absolute()
        || path
            .extension()
            .and_then(|value| value.to_str())
            .is_none_or(|value| !value.eq_ignore_ascii_case("mp4"))
        || path.exists()
        || !path.parent().is_some_and(Path::is_dir)
    {
        return Err("请选择尚未存在的 MP4 输出文件".into());
    }
    let mut active = state.export_active.lock().map_err(|_| "导出任务锁不可用")?;
    if active.is_some() {
        return Err("已有成片导出正在执行".into());
    }
    let job = ExportJob {
        id: uid(),
        workflow_id: draft.workflow_id.clone(),
        draft: draft.clone(),
        output_path,
        cover_path: None,
        status: "running".into(),
        progress: 0,
        message: "正在准备本地合成".into(),
        created_at: now(),
        updated_at: now(),
    };
    // Resolve every version before reserving or writing the destination.
    subtitles::validate_binding(&state, &draft)?;
    resolve_inputs(&state, &draft)?;
    save_draft(&state, &draft)?;
    save_job(&state, &job)?;
    let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
    *active = Some(ActiveRun {
        id: job.id.clone(),
        cancel: cancel.clone(),
    });
    let response = job.clone();
    tauri::async_runtime::spawn(async move {
        let state = app.state::<WorkflowState>();
        let mut job = job;
        match render(&state, &mut job, cancel).await {
            Ok(()) => {
                job.status = "succeeded".into();
                job.progress = 100;
                job.message = if job.cover_path.is_some() {
                    "MP4 和封面已保存到所选位置"
                } else {
                    "MP4 已保存；封面未生成"
                }
                .into();
            }
            Err(error) => {
                job.status = "failed".into();
                job.message = error;
            }
        }
        job.updated_at = now();
        if let Err(error) = save_job(&state, &job) {
            eprintln!("Could not persist export job: {error}");
        }
        if let Ok(mut active) = state.export_active.lock() {
            *active = None;
        };
    });
    Ok(response)
}

#[tauri::command]
pub fn cancel_export(state: tauri::State<WorkflowState>, id: String) -> AppResult<()> {
    let active = state.export_active.lock().map_err(|_| "导出任务锁不可用")?;
    let run = active.as_ref().ok_or("当前没有正在执行的导出")?;
    if run.id != id {
        return Err("导出任务 ID 不匹配".into());
    }
    run.cancel.store(true, Ordering::SeqCst);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tool_resolution_prefers_packaged_then_prepared_then_path() {
        let directory = std::env::temp_dir().join(format!("frame-tools-{}", uid()));
        std::fs::create_dir_all(&directory).unwrap();
        let executable = directory.join("studio");
        let sibling = directory.join("ffmpeg");
        let prepared = directory.join("prepared-ffmpeg");
        assert_eq!(
            resolve_binary("ffmpeg", Some(&executable), Some(&prepared)),
            PathBuf::from("ffmpeg")
        );
        std::fs::write(&prepared, b"fixture").unwrap();
        assert_eq!(
            resolve_binary("ffmpeg", Some(&executable), Some(&prepared)),
            prepared
        );
        std::fs::write(&sibling, b"fixture").unwrap();
        assert_eq!(
            resolve_binary("ffmpeg", Some(&executable), Some(&prepared)),
            sibling
        );
        // Release builds pass no source-tree fallback.
        assert_eq!(
            resolve_binary("ffprobe", None, None),
            PathBuf::from("ffprobe")
        );
        std::fs::remove_dir_all(directory).unwrap();
    }
    #[test]
    fn clip_captions_switch_at_transition_midpoint() {
        let draft: Composition = serde_json::from_value(json!({"workflowId":"w", "clips":[{"versionId":"a","trimStartMs":0,"trimEndMs":1000,"caption":"One"},{"versionId":"b","trimStartMs":0,"trimEndMs":1000,"caption":"Two"}], "aspect":"1:1", "resolution":720, "musicVersionId":null, "voiceVersionId":null, "musicVolume":35, "subtitleFormat":"none", "subtitleText":"", "effects":{"transition":"fade","transitionDurationMs":300,"musicFadeInMs":0,"musicFadeOutMs":0,"voiceFadeInMs":0,"voiceFadeOutMs":0}})).unwrap();
        let clips: Vec<ResolvedClip> = draft
            .clips
            .iter()
            .map(|c| ResolvedClip {
                path: PathBuf::new(),
                start_ms: c.trim_start_ms,
                end_ms: c.trim_end_ms,
                caption: c.caption.clone(),
            })
            .collect();
        let (_, srt) = subtitles(&draft, &clips).unwrap();
        assert_eq!(
            srt,
            "1\n00:00:00,000 --> 00:00:00,850\nOne\n\n2\n00:00:00,850 --> 00:00:01,700\nTwo\n\n"
        );
    }

    #[test]
    fn legacy_drafts_default_voice_start_and_round_trip_alignment() {
        let legacy = json!({"workflowId":"w", "clips":[], "aspect":"9:16", "resolution":720, "musicVersionId":null, "voiceVersionId":null, "musicVolume":35, "subtitleFormat":"none", "subtitleText":""});
        let mut draft: Composition = serde_json::from_value(legacy).unwrap();
        assert_eq!(draft.voice_start_ms, 0);
        assert_eq!(draft.quality, ExportQuality::Balanced);
        draft.quality = ExportQuality::High;
        draft.voice_start_ms = 200;
        assert!(validate_draft(&draft).is_ok());
        let restored: Composition =
            serde_json::from_str(&serde_json::to_string(&draft).unwrap()).unwrap();
        assert_eq!(restored.voice_start_ms, 200);
        assert_eq!(restored.quality, ExportQuality::High);
        draft.voice_start_ms = 1_440_001;
        assert!(validate_draft(&draft).is_err());
        assert_eq!(
            voice_filter(2, 700, 200, "", "audio"),
            "[2:a]asetpts=PTS-STARTPTS,adelay=200:all=1,apad,atrim=duration=0.700[audio]"
        );
    }

    #[test]
    fn interrupted_export_cleans_temporary_output() {
        let directory = std::env::temp_dir().join(format!("frame-export-test-{}", uid()));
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
        let job = ExportJob {
            id: uid(),
            workflow_id: "workflow".into(),
            draft: Composition {
                workflow_id: "workflow".into(),
                clips: vec![],
                aspect: "9:16".into(),
                resolution: 720,
                quality: ExportQuality::Balanced,
                fit: Default::default(),
                voice_cues: vec![],
                music_version_id: None,
                voice_version_id: None,
                voice_start_ms: 0,
                effects: Default::default(),
                music_volume: 35,
                subtitle_version_id: None,
                subtitle_format: "none".into(),
                subtitle_text: String::new(),
            },
            output_path: directory.join("final.mp4").to_string_lossy().into_owned(),
            cover_path: None,
            status: "running".into(),
            progress: 33,
            message: String::new(),
            created_at: now(),
            updated_at: now(),
        };
        std::fs::write(temporary_output(&job), b"partial").unwrap();
        save_job(&state, &job).unwrap();
        recover(&state).unwrap();
        assert!(!temporary_output(&job).exists());
        let saved: String = state
            .store
            .db()
            .unwrap()
            .query_row(
                "SELECT json FROM export_jobs WHERE id=?1",
                [&job.id],
                |row| row.get(0),
            )
            .unwrap();
        let recovered: ExportJob = serde_json::from_str(&saved).unwrap();
        assert_eq!(recovered.status, "interrupted");
        assert!(!Path::new(&job.output_path).exists());
        drop(state);
        std::fs::remove_dir_all(directory).unwrap();
    }
}

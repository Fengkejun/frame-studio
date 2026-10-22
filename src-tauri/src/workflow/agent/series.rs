//! Gated series production. Each step stops for an explicit user decision.
//! Unknown media submissions are never posted again.
use super::super::media::{self, cloud, video, ShotContext};
use super::super::providers;
use super::super::*;
use super::preflight::Report;
use super::{
    align_storyboard, artifact, current_workflow, event, job_json, save, sequence_prompt,
    submit_video, validate_config, wait_image, wait_video, ACTIVE,
};
use super::*;
use serde_json::{json, Value};
use std::sync::{atomic::Ordering, Arc};
use tauri::Manager;

pub const STAGES: [&str; 6] = [
    "series_script",
    "episode_scripts",
    "character_lock",
    "storyboard",
    "keyframes",
    "video",
];
const MAX_CAST: usize = 6;
const MAX_EPISODES: u32 = 8;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CharacterLock {
    pub name: String,
    pub role: String,
    pub appearance: String,
    pub prompt: String,
    pub version_id: Option<String>,
    pub image_job_id: Option<String>,
    pub locked: bool,
    /// Episodes whose generated script actually includes this character.
    #[serde(default)]
    pub appears_in: Vec<u32>,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    pub focus: String,
    pub completed: Vec<String>,
    pub episode_index: u32,
    pub episode_count: u32,
    pub segment: u32,
    pub covers_ending: bool,
    pub note: String,
    pub intent: String,
    pub series: Option<Value>,
    pub episodes: Vec<Value>,
    pub characters: Vec<CharacterLock>,
    pub storyboard: Option<Value>,
    pub keyframe_version_id: Option<String>,
    #[serde(default)]
    pub keyframe_job_id: Option<String>,
}
impl State {
    pub fn fresh() -> Self {
        Self {
            focus: "series_script".into(),
            completed: vec![],
            episode_index: 0,
            episode_count: 0,
            segment: 1,
            covers_ending: false,
            note: String::new(),
            intent: "run".into(),
            series: None,
            episodes: vec![],
            characters: vec![],
            storyboard: None,
            keyframe_version_id: None,
            keyframe_job_id: None,
        }
    }
}
pub fn label(id: &str) -> &str {
    match id {
        "series_script" => "整体剧本",
        "episode_scripts" => "分集剧本",
        "character_lock" => "角色三视图锁定",
        "storyboard" => "当前集分镜",
        "keyframes" => "关键画面",
        "video" => "视频片段",
        _ => "未知步骤",
    }
}
fn stage_index(id: &str) -> Option<usize> {
    STAGES.iter().position(|item| *item == id)
}
pub(super) fn draft_plan(goal: &str) -> Plan {
    let title: String = goal.chars().take(24).collect();
    Plan {
        title: if title.trim().is_empty() {
            "分集创作".into()
        } else {
            title
        },
        summary: "先写整部剧本。完成后会停下来，由你决定继续写分集剧本，或修改这一版。".into(),
        story_duration: 12,
        duration: 12,
        shot_count: 3,
        production: Production {
            style: "待整体剧本确定".into(),
            characters: "待整体剧本确定".into(),
            scene: "待整体剧本确定".into(),
            rules: "角色三视图锁定前，不生成会把形象定死的画面。".into(),
        },
        steps: vec!["write_story".into(), "write_storyboard".into()],
        skill_ids: vec![],
        skill_search_query: String::new(),
        generation_mode: "frame".into(),
    }
}
pub(super) fn image_budget(count: usize, each: u64, cap: u64) -> AppResult<u64> {
    if !(1..=MAX_CAST).contains(&count) {
        return Err("需要锁定的主角和配角须为 1–6 个。请先修改剧本收窄角色；尚未提交图片。".into());
    }
    if each < 10_000 {
        return Err("图片预算预留无效，尚未提交图片".into());
    }
    let total = each
        .checked_mul(count as u64)
        .ok_or("角色三视图预算溢出，尚未提交图片")?;
    if total > cap {
        return Err(format!(
            "锁定 {count} 个角色三视图需要预留 {total} 微美元，超过本次媒体预算上限。请提高上限或减少角色；尚未提交图片。"
        ));
    }
    Ok(total)
}
pub(super) fn continue_target(state: &State, action: &str) -> AppResult<String> {
    if !state.completed.iter().any(|item| item == &state.focus) {
        return Err("当前步骤还没有完成，不能进入下一步".into());
    }
    if action == "next_segment" {
        if state.focus != "video" || state.covers_ending {
            return Err("只有本集视频已完成、且这一段还没写到结尾时，才能继续本集下一段".into());
        }
        return Ok("storyboard".into());
    }
    if action != "continue" {
        return Err("未知的下一步决定".into());
    }
    match state.focus.as_str() {
        "series_script" => Ok("episode_scripts".into()),
        "episode_scripts" => Ok("character_lock".into()),
        "character_lock" => Ok("storyboard".into()),
        "storyboard" => Ok("keyframes".into()),
        "keyframes" => Ok("video".into()),
        "video" if state.episode_index + 1 < state.episode_count => Ok("storyboard".into()),
        "video" => Err("已是最后一集。可以修改已完成内容，或另起一条创作需求。".into()),
        _ => Err("当前步骤无效".into()),
    }
}
pub(super) fn apply_continue(state: &mut State, action: &str) -> AppResult<String> {
    let next = continue_target(state, action)?;
    if next == "storyboard" && state.focus == "video" {
        if action == "continue" {
            state.episode_index += 1;
            state.segment = 1;
        } else {
            state.segment += 1;
        }
        state.covers_ending = false;
        state.storyboard = None;
        state.keyframe_version_id = None;
        state.keyframe_job_id = None;
        state
            .completed
            .retain(|id| !matches!(id.as_str(), "storyboard" | "keyframes" | "video"));
    }
    state.focus = next.clone();
    state.note.clear();
    state.intent = "run".into();
    Ok(next)
}
pub(super) fn prepare_revise(state: &mut State, stage: &str, note: &str) -> AppResult<()> {
    let note = note.trim();
    if note.is_empty() || note.chars().count() > 2000 {
        return Err("请用 1–2000 字说明要怎么修改".into());
    }
    let index = stage_index(stage).ok_or("没有这一制作步骤")?;
    if !state.completed.iter().any(|item| item == stage) && state.focus != stage {
        return Err("只能修改已经完成，或当前失败的步骤".into());
    }
    if index <= stage_index("character_lock").unwrap_or(2)
        && state
            .characters
            .iter()
            .any(|character| character.image_job_id.is_some() && !character.locked)
    {
        return Err("有角色三视图的提交结果待核实。请先查询原任务，不要在未知结果上修改剧本后重发。".into());
    }
    if state.keyframe_job_id.is_some() && index <= stage_index("keyframes").unwrap_or(4) {
        return Err("关键画面提交结果待核实。请先查询原任务，不要在未知结果上修改已完成内容。".into());
    }
    state
        .completed
        .retain(|id| stage_index(id).unwrap_or(9) < index);
    if index <= stage_index("character_lock").unwrap_or(2) {
        state.episode_index = 0;
        state.segment = 1;
        state.covers_ending = false;
        state.storyboard = None;
        state.keyframe_version_id = None;
        state.keyframe_job_id = None;
    }
    if stage == "series_script" {
        state.series = None;
        state.episodes.clear();
        state.episode_count = 0;
        state.characters.clear();
    } else if stage == "episode_scripts" {
        state.episodes.clear();
        for character in &mut state.characters {
            character.locked = false;
            character.prompt.clear();
        }
    } else if stage == "character_lock" {
        for character in &mut state.characters {
            character.locked = false;
        }
    } else if stage == "storyboard" {
        state.storyboard = None;
        state.keyframe_version_id = None;
        state.keyframe_job_id = None;
    } else if stage == "keyframes" {
        state.keyframe_version_id = None;
    }
    state.focus = stage.into();
    state.note = note.into();
    state.intent = "revise".into();
    Ok(())
}
pub(super) fn readiness(state: &WorkflowState, config: &Config, reference: Option<&str>) -> Report {
    let mut report = Report {
        ready: true,
        checks: vec![],
    };
    report.add("文本模型", text_ready(state, config));
    report.add(
        "预算设置",
        validate_config(config).map(|_| "媒体预算上限已设置。分集创作的图片和视频到对应步骤才提交。".into()),
    );
    if let Some(id) = reference {
        report.add("参考图", media::asset(state, id).map(|_| "参考图已登记".into()));
    }
    if config.image.is_none() {
        report.warning(
            "角色三视图",
            "还没有图片模型。可以先写剧本；锁定角色形象前需要配置图片服务，否则不会提交三视图。",
        );
    }
    if config.video.is_none() {
        report.warning(
            "视频",
            "还没有视频模型。剧本、分镜和角色锁定仍可进行；进入视频步骤时会停下来，不会自动提交。",
        );
    }
    report
}
pub(super) fn check_start(
    state: &WorkflowState,
    config: &Config,
    reference: Option<&str>,
) -> AppResult<()> {
    readiness(state, config, reference).ensure_ready()
}
fn text_ready(state: &WorkflowState, config: &Config) -> AppResult<String> {
    let provider = state.store.provider(&config.provider_id)?;
    providers::validate_provider(&provider)?;
    providers::check_saved_key(&provider)?;
    Ok(format!(
        "{} · {}；实际服务权限请在模型连接中检测",
        provider.name, provider.model
    ))
}

#[tauri::command]
pub fn decide_agent(
    app: tauri::AppHandle,
    state: tauri::State<WorkflowState>,
    id: String,
    action: String,
    stage: Option<String>,
    note: Option<String>,
) -> AppResult<Session> {
    let mut active = ACTIVE.lock().map_err(|_| "Agent 任务锁不可用")?;
    if active.is_some() {
        return Err("已有 Agent 正在制作，请先停止或等待完成".into());
    }
    let mut session = get_agent_session(state.clone(), id)?;
    history::ensure_open(&session)?;
    if session.request.mode != "series" {
        return Err("这条创作不是分步确认的分集流程".into());
    }
    let series = session
        .series
        .clone()
        .ok_or("分集进度丢失，不能继续或修改")?;
    match action.as_str() {
        "continue" | "next_segment" => {
            if session.status != "awaiting" {
                return Err("请等当前步骤完成后再决定下一步。失败或中断的步骤不会自动重做。".into());
            }
            apply_continue(&mut session.series.as_mut().unwrap(), &action)?;
        }
        "revise" => {
            if !matches!(
                session.status.as_str(),
                "awaiting" | "paused" | "interrupted" | "stopped"
            ) {
                return Err("制作进行中，请先停止再修改".into());
            }
            if session.video_job_id.is_some() && session.video_version_id.is_none() {
                return Err("有视频任务结果待核实。请先查询原任务，不要在未知结果上修改已完成内容。".into());
            }
            prepare_revise(
                &mut session.series.as_mut().unwrap(),
                stage.as_deref().unwrap_or(""),
                note.as_deref().unwrap_or(""),
            )?;
        }
        "finish_lock" => {
            if series.focus != "character_lock" {
                return Err("当前不是角色锁定步骤".into());
            }
            if series
                .characters
                .iter()
                .any(|character| character.image_job_id.is_some() && !character.locked)
            {
                return Err("有角色图片的提交结果待核实。请查询原任务，不要重新生成。".into());
            }
            if series.characters.iter().all(|character| character.locked) {
                return Err("角色已经全部锁定。可以继续下一步，或说明要修改的形象。".into());
            }
            session.series.as_mut().unwrap().intent = "finish".into();
        }
        "resume_media" => {
            let pending = session.video_job_id.is_some()
                || series.keyframe_job_id.is_some()
                || series
                    .characters
                    .iter()
                    .any(|character| character.image_job_id.is_some() && !character.locked);
            if !pending {
                return Err("没有可查询的已提交图片或视频任务".into());
            }
            session.series.as_mut().unwrap().intent = "resume".into();
        }
        _ => return Err("未知决定".into()),
    }
    let next = session.series.as_ref().unwrap().focus.clone();
    session.status = "running".into();
    session.message = format!("正在处理{}", label(&next));
    save(&state, &mut session)?;
    let cancel = Arc::new(AtomicBool::new(false));
    *active = Some((session.id.clone(), cancel.clone()));
    launch(app, session.clone(), cancel);
    Ok(session)
}

pub(super) fn launch(app: tauri::AppHandle, mut session: Session, cancel: Arc<AtomicBool>) {
    tauri::async_runtime::spawn(async move {
        let result = tokio::select! {
            result = execute(&app, &mut session) => result,
            () = super::super::cancelled(cancel.clone()) => Err("已停止本地自动执行；已提交的云端任务可能继续，不会自动重新提交。".into()),
        };
        let state = app.state::<WorkflowState>();
        if let Err(error) = result {
            session.status = if cancel.load(Ordering::SeqCst) {
                "stopped"
            } else {
                "paused"
            }
            .into();
            if cancel.load(Ordering::SeqCst) {
                if let Some(id) = &session.video_job_id {
                    let _ = video::pause_video_job(state.clone(), id.clone());
                }
            }
            let _ = event(&state, &mut session, "attention", "paused", error);
        }
        if let Ok(mut active) = ACTIVE.lock() {
            *active = None;
        }
    });
}

async fn execute(app: &tauri::AppHandle, session: &mut Session) -> AppResult<()> {
    let focus = session
        .series
        .as_ref()
        .ok_or("分集进度丢失")?
        .focus
        .clone();
    match focus.as_str() {
        "series_script" => write_series(app, session).await?,
        "episode_scripts" => write_episodes(app, session).await?,
        "character_lock" => lock_characters(app, session).await?,
        "storyboard" => write_storyboard(app, session).await?,
        "keyframes" => make_keyframes(app, session).await?,
        "video" => make_video(app, session).await?,
        _ => return Err("未知制作步骤，未提交生成".into()),
    }
    let state = app.state::<WorkflowState>();
    let focus = session.series.as_ref().unwrap().focus.clone();
    if let Some(series) = session.series.as_mut() {
        if !series.completed.iter().any(|item| item == &focus) {
            series.completed.push(focus.clone());
        }
        series.intent = "run".into();
        series.note.clear();
    }
    session.status = "awaiting".into();
    event(
        &state,
        session,
        "decision",
        "succeeded",
        format!(
            "{}已完成。请根据目前的故事走向和已完成内容，决定继续下一步，或修改已经完成的部分。未确认前不会提交后续生成。",
            label(&focus)
        ),
    )?;
    Ok(())
}

async fn write_series(app: &tauri::AppHandle, session: &mut Session) -> AppResult<()> {
    let state = app.state::<WorkflowState>();
    event(&state, session, "series_script", "running", "正在撰写整部剧本")?;
    let note = session.series.as_ref().unwrap().note.clone();
    let value = providers::generate_json_image(
        &session.provider,
        "你是动漫系列编剧。只输出一个 JSON 对象，不要 Markdown。使用中文。先写完整的整部故事，再拆成 1–8 集大纲。每集大纲要能独立拍成一段，但必须属于同一故事。主角和配角合计不超过 6 个，角色身份只能是“主角”或“配角”，且至少有一名主角。外观描述要具体到脸型、发色、服装和标志物，这是后续锁定三视图的唯一外观来源，不要写会在中途改设定的外观。用户修改说明优先于旧稿，未要求改变的设定必须保留。",
        &json!({
            "goal": session.request.goal,
            "revision": note,
            "previous": session.series.as_ref().and_then(|item| item.series.clone()),
            "skills": skill_text(&state)?,
        }),
        json!({"type":"object","properties":{"title":{"type":"string"},"logline":{"type":"string"},"content":{"type":"string"},"style":{"type":"string"},"scene":{"type":"string"},"rules":{"type":"string"},"episodeCount":{"type":"integer"},"episodes":{"type":"array","items":{"type":"object","properties":{"index":{"type":"integer"},"title":{"type":"string"},"outline":{"type":"string"}},"required":["index","title","outline"]}},"characters":{"type":"array","items":{"type":"object","properties":{"name":{"type":"string"},"role":{"type":"string"},"appearance":{"type":"string"}},"required":["name","role","appearance"]}}},"required":["title","logline","content","style","scene","rules","episodeCount","episodes","characters"]}),
        0.4,
        reference_image(&state, session.reference_version_id.as_deref())?.as_deref(),
    )
    .await?;
    let series = normalize_series(value)?;
    let count = series["episodeCount"].as_u64().unwrap_or(0) as u32;
    let mut workflow = current_workflow(&state, &session.workflow_id)?;
    workflow.name = text(&series, "title")?.to_string();
    workflow.production = Some(production_from(&series, "角色外观将在三视图步骤锁定"));
    workflow.nodes[1].output = Some(artifact(
        NodeKind::Story,
        json!({
            "title": text(&series, "title")?,
            "logline": text(&series, "logline")?,
            "content": text(&series, "content")?,
            "characters": series["characters"].as_array().unwrap().iter().map(|item| item["name"].as_str().unwrap_or("")).collect::<Vec<_>>()
        }),
    ));
    workflow.updated_at = now();
    state.store.save_workflow(&workflow)?;
    if let Some(plan) = session.plan.as_mut() {
        plan.title = text(&series, "title")?.to_string();
        plan.summary = format!("整部剧本已完成，共 {count} 集。请确认后再写每集详细剧本。");
        plan.story_duration = (u32::from(count) * 12).clamp(12, 600);
        plan.production = workflow.production.clone().unwrap();
    }
    let characters = series["characters"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| CharacterLock {
            name: item["name"].as_str().unwrap_or("").into(),
            role: item["role"].as_str().unwrap_or("").into(),
            appearance: item["appearance"].as_str().unwrap_or("").into(),
            prompt: String::new(),
            version_id: None,
            image_job_id: None,
            locked: false,
            appears_in: vec![],
        })
        .collect();
    let book = session.series.as_mut().unwrap();
    book.series = Some(series);
    book.episode_count = count;
    book.episodes.clear();
    book.characters = characters;
    book.episode_index = 0;
    book.segment = 1;
    save(&state, session)?;
    Ok(())
}

fn normalize_series(value: Value) -> AppResult<Value> {
    let title = required(&value, "title", 80)?;
    let logline = required(&value, "logline", 200)?;
    let content = required(&value, "content", 20_000)?;
    let style = required(&value, "style", 300)?;
    let scene = required(&value, "scene", 500)?;
    let rules = required(&value, "rules", 800)?;
    let count = value["episodeCount"].as_u64().ok_or("集数无效")? as u32;
    if !(1..=MAX_EPISODES).contains(&count) {
        return Err("整部剧本的集数须为 1–8。请修改需求后重试，尚未进入分集剧本。".into());
    }
    let episodes = value["episodes"].as_array().ok_or("分集大纲无效")?;
    if episodes.len() != count as usize {
        return Err("分集大纲数量与集数不一致，尚未进入下一步".into());
    }
    let mut seen = std::collections::HashSet::new();
    for (offset, episode) in episodes.iter().enumerate() {
        let index = episode["index"].as_u64().ok_or("分集序号无效")? as u32;
        if index != offset as u32 + 1 || !seen.insert(index) {
            return Err("分集序号必须从 1 连续编号".into());
        }
        required(episode, "title", 80)?;
        required(episode, "outline", 1_000)?;
    }
    let characters = value["characters"].as_array().ok_or("角色表无效")?;
    if !(1..=MAX_CAST).contains(&characters.len()) {
        return Err("主角和配角合计须为 1–6 个，便于后续锁定三视图。请修改整部剧本；尚未提交图片。".into());
    }
    let mut names = std::collections::HashSet::new();
    for character in characters {
        let name = required(character, "name", 40)?;
        if !names.insert(name.to_string()) {
            return Err(format!("角色「{name}」重复，请修改整部剧本"));
        }
        let role = required(character, "role", 8)?;
        if role != "主角" && role != "配角" {
            return Err(format!("角色「{name}」的身份必须是主角或配角"));
        }
        required(character, "appearance", 800)?;
    }
    if !characters
        .iter()
        .any(|character| character["role"].as_str() == Some("主角"))
    {
        return Err("整部剧本至少要有一名主角，后续才能锁定不会走样的形象。请修改整体剧本。".into());
    }
    Ok(json!({
        "title": title, "logline": logline, "content": content, "style": style,
        "scene": scene, "rules": rules, "episodeCount": count, "episodes": episodes, "characters": characters
    }))
}

async fn write_episodes(app: &tauri::AppHandle, session: &mut Session) -> AppResult<()> {
    let state = app.state::<WorkflowState>();
    let series = session
        .series
        .as_ref()
        .and_then(|item| item.series.clone())
        .ok_or("请先完成并确认整部剧本")?;
    let count = session.series.as_ref().unwrap().episode_count;
    event(
        &state,
        session,
        "episode_scripts",
        "running",
        format!("正在撰写 {count} 集详细剧本"),
    )?;
    let value = providers::generate_json(
        &session.provider,
        "你是动漫分集编剧。只输出一个 JSON 对象。先依据整部剧本，为每一集写可拍摄的详细剧本，包含场景、动作、对白和结尾。characters 只填写这一集正文里实际出场的主角和配角，名字必须来自整部剧本，不得新增角色，不得改发色、服装、体型或标志物。用户修改说明只改变被点名的部分。",
        &json!({
            "series": series,
            "revision": session.series.as_ref().unwrap().note,
            "skills": skill_text(&state)?,
        }),
        json!({"type":"object","properties":{"episodes":{"type":"array","items":{"type":"object","properties":{"index":{"type":"integer"},"title":{"type":"string"},"content":{"type":"string"},"characters":{"type":"array","items":{"type":"string"}}},"required":["index","title","content","characters"]}}},"required":["episodes"]}),
        0.4,
    )
    .await?;
    let episodes = value["episodes"].as_array().cloned().ok_or("分集剧本无效")?;
    if episodes.len() != count as usize {
        return Err("详细剧本的集数与整部剧本不一致，尚未锁定角色".into());
    }
    for (offset, episode) in episodes.iter().enumerate() {
        let index = episode["index"].as_u64().ok_or("分集序号无效")? as usize;
        if index != offset + 1 {
            return Err("详细剧本的集数顺序不正确".into());
        }
        required(episode, "title", 80)?;
        required(episode, "content", 8_000)?;
    }
    let bible = series.clone();
    let fresh = appearing_cast(&bible, &episodes)?;
    let previous = session.series.as_ref().unwrap().characters.clone();
    let book = session.series.as_mut().unwrap();
    book.episodes = episodes;
    book.characters = merge_cast(&previous, fresh)?;
    save(&state, session)?;
    Ok(())
}

async fn lock_characters(app: &tauri::AppHandle, session: &mut Session) -> AppResult<()> {
    let state = app.state::<WorkflowState>();
    let intent = session.series.as_ref().unwrap().intent.clone();
    if session.series.as_ref().unwrap().episodes.is_empty() {
        return Err("请先完成分集剧本，再锁定角色".into());
    }
    if intent != "resume" {
        let bible = session
            .series
            .as_ref()
            .unwrap()
            .series
            .clone()
            .ok_or("整部剧本丢失，不能锁定角色")?;
        let episodes = session.series.as_ref().unwrap().episodes.clone();
        let fresh = appearing_cast(&bible, &episodes)?;
        let previous = session.series.as_ref().unwrap().characters.clone();
        session.series.as_mut().unwrap().characters = merge_cast(&previous, fresh)?;
        save(&state, session)?;
    }
    event(
        &state,
        session,
        "character_lock",
        "running",
        "正在根据每集剧情里实际出场的主角和配角锁定三视图",
    )?;
    if intent != "resume" {
        ensure_sheet_prompts(app, session).await?;
    }
    let image = session
        .request
        .config
        .image
        .clone()
        .ok_or("角色三视图需要图片模型。请先配置图片服务；剧本已保留，尚未提交图片。")?;
    let pending = session
        .series
        .as_ref()
        .unwrap()
        .characters
        .iter()
        .filter(|character| !character.locked && character.image_job_id.is_none())
        .count();
    if pending > 0 && intent != "resume" {
        image_budget(
            pending,
            image.budget_reservation_micro_usd,
            session.request.config.budget_micro_usd,
        )?;
    }
    sync_character_board(&state, session)?;
    let total = session.series.as_ref().unwrap().characters.len();
    for index in 0..total {
        settle_character(app, session, index, &image, &intent).await?;
    }
    if session
        .series
        .as_ref()
        .unwrap()
        .characters
        .iter()
        .any(|character| !character.locked)
    {
        return Err("还有角色没有锁定。未锁定的角色不会进入后续画面。".into());
    }
    let cast = locked_cast(session.series.as_ref().unwrap());
    if let Some(plan) = session.plan.as_mut() {
        plan.production.characters = cast.clone();
        plan.production.rules = format!(
            "{} 角色三视图已锁定，后续分镜、关键画面和视频不得改变这些外观。",
            plan.production.rules
        );
        plan.generation_mode = "frame".into();
    }
    let mut workflow = current_workflow(&state, &session.workflow_id)?;
    if let Some(production) = workflow.production.as_mut() {
        production.characters = cast;
    }
    workflow.updated_at = now();
    state.store.save_workflow(&workflow)?;
    if let Some(lead) = session
        .series
        .as_ref()
        .unwrap()
        .characters
        .iter()
        .find(|character| character.role == "主角")
        .and_then(|character| character.version_id.clone())
    {
        session.reference_version_id = Some(lead);
    }
    save(&state, session)?;
    Ok(())
}

async fn ensure_sheet_prompts(app: &tauri::AppHandle, session: &mut Session) -> AppResult<()> {
    let intent = session.series.as_ref().unwrap().intent.clone();
    let ready = session
        .series
        .as_ref()
        .unwrap()
        .characters
        .iter()
        .all(|character| !character.prompt.trim().is_empty());
    if ready && intent != "revise" {
        return Ok(());
    }
    let state = app.state::<WorkflowState>();
    let names: Vec<_> = session
        .series
        .as_ref()
        .unwrap()
        .characters
        .iter()
        .map(|character| character.name.clone())
        .collect();
    let value = providers::generate_json(
        &session.provider,
        "你是角色设定监督。只输出 JSON。只为分集剧本里实际出场的主角和配角各写一段三视图提示词，必须包含正面、侧面、背面、全身、纯色背景、无文字。外观以整体剧本登记的描述为准，并结合该角色出场集的剧情理解身份，不得改名、改身份、改发色、改服装或新增角色。提示词重复脸型、发色、服装和标志物。",
        &json!({
            "characters": session.series.as_ref().unwrap().characters,
            "characterEpisodes": episode_context(session.series.as_ref().unwrap()),
            "revision": session.series.as_ref().unwrap().note,
            "requiredNames": names,
        }),
        json!({"type":"object","properties":{"characters":{"type":"array","items":{"type":"object","properties":{"name":{"type":"string"},"prompt":{"type":"string"}},"required":["name","prompt"]}}},"required":["characters"]}),
        0.2,
    )
    .await?;
    let prompts = value["characters"].as_array().cloned().ok_or("三视图提示词无效")?;
    if prompts.len() != names.len() {
        return Err("三视图提示词没有覆盖全部角色，尚未提交图片".into());
    }
    for prompt in prompts {
        let name = required(&prompt, "name", 40)?;
        let text = required(&prompt, "prompt", 1_500)?;
        let character = session
            .series
            .as_mut()
            .unwrap()
            .characters
            .iter_mut()
            .find(|character| character.name == name)
            .ok_or_else(|| format!("提示词包含未登记角色「{name}」，尚未提交图片"))?;
        character.prompt = text.into();
    }
    if session
        .series
        .as_ref()
        .unwrap()
        .characters
        .iter()
        .any(|character| character.prompt.trim().is_empty())
    {
        return Err("有角色缺少三视图提示词，尚未提交图片".into());
    }
    save(&state, session)?;
    Ok(())
}

fn sync_character_board(state: &tauri::State<WorkflowState>, session: &Session) -> AppResult<()> {
    let series = session.series.as_ref().unwrap();
    let style = series
        .series
        .as_ref()
        .and_then(|item| item["style"].as_str())
        .unwrap_or("");
    let shots: Vec<_> = series
        .characters
        .iter()
        .enumerate()
        .map(|(index, character)| {
            json!({
                "id": format!("role-{:02}", index + 1),
                "title": character.name,
                "description": character.appearance,
                "duration": 4,
                "characters": [character.name],
                "dialogue": "",
                "camera": "正面、侧面、背面三视图",
                "imagePrompt": sheet_prompt(style, character),
                "videoPrompt": "静止展示同一角色的三视图"
            })
        })
        .collect();
    let mut workflow = current_workflow(state, &session.workflow_id)?;
    workflow.nodes[2].output = Some(artifact(NodeKind::Storyboard, json!({"shots": shots})));
    workflow.nodes[2].stale = false;
    workflow.updated_at = now();
    state.store.save_workflow(&workflow)
}

async fn settle_character(
    app: &tauri::AppHandle,
    session: &mut Session,
    index: usize,
    image: &ImageSettings,
    intent: &str,
) -> AppResult<()> {
    let state = app.state::<WorkflowState>();
    let character = session.series.as_ref().unwrap().characters[index].clone();
    if character.locked && intent != "revise" {
        return Ok(());
    }
    if let Some(job_id) = character.image_job_id.clone() {
        let job: cloud::CloudImageJob = job_json(&state, "cloud_image_jobs", &job_id)?;
        match job.status.as_str() {
            "succeeded" if intent != "revise" => {
                bind_character(&state, session, index, job.asset_ids.first().cloned())?;
                return Ok(());
            }
            "succeeded" => {
                session.series.as_mut().unwrap().characters[index].image_job_id = None;
                save(&state, session)?;
            }
            "unknown" => {
                return Err(format!(
                    "角色「{}」的三视图提交结果待核实，已保留任务号，未重新生成。",
                    character.name
                ));
            }
            "failed" | "cancelled" if matches!(intent, "revise" | "finish") => {
                session.series.as_mut().unwrap().characters[index].image_job_id = None;
                save(&state, session)?;
            }
            "failed" | "cancelled" => {
                return Err(format!(
                    "角色「{}」的三视图未成功。确认要重新生成时，请在修改说明中提交；不会自动重试。",
                    character.name
                ));
            }
            _ => {
                let version = wait_image(app, &job_id).await?;
                bind_character(&state, session, index, Some(version))?;
                return Ok(());
            }
        }
    }
    if intent == "resume" {
        return Err(format!(
            "角色「{}」还没有可查询的图片任务，未提交新的三视图。",
            character.name
        ));
    }
    let style = session
        .series
        .as_ref()
        .unwrap()
        .series
        .as_ref()
        .and_then(|item| item["style"].as_str())
        .unwrap_or("")
        .to_string();
    let character = session.series.as_ref().unwrap().characters[index].clone();
    let workflow = current_workflow(&state, &session.workflow_id)?;
    let board = workflow.nodes[2]
        .output
        .as_ref()
        .ok_or("角色三视图分镜尚未保存")?;
    let request = cloud::CloudImageRequest {
        context: ShotContext {
            workflow_id: workflow.id.clone(),
            node_id: workflow.nodes[2].id.clone(),
            artifact_id: board.id.clone(),
            shot_id: format!("role-{:02}", index + 1),
        },
        base_url: image.base_url.clone(),
        model: image.model.clone(),
        positive: sheet_prompt(&style, &character),
        negative: "文字，水印，多个不同人物，复杂背景，改服装，改发色".into(),
        size: image.size.clone(),
        quality: image.quality.clone(),
        budget_reservation_micro_usd: image.budget_reservation_micro_usd,
        reference_version_id: None,
    };
    let id = uid();
    session.series.as_mut().unwrap().characters[index].image_job_id = Some(id.clone());
    save(&state, session)?;
    if let Err(error) = cloud::start_with_id(app.clone(), state.clone(), request, id.clone()) {
        let exists: bool = state
            .store
            .db()?
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM cloud_image_jobs WHERE id=?1)",
                [id],
                |row| row.get(0),
            )
            .unwrap_or(false);
        if !exists {
            session.series.as_mut().unwrap().characters[index].image_job_id = None;
            save(&state, session)?;
            return Err(format!(
                "角色「{}」的三视图尚未提交：{error}。已完成的剧本和已锁定角色保留。",
                character.name
            ));
        }
        return Err(error);
    }
    let version = wait_image(app, &id).await?;
    bind_character(&state, session, index, Some(version))
}

fn bind_character(
    state: &tauri::State<WorkflowState>,
    session: &mut Session,
    index: usize,
    version_id: Option<String>,
) -> AppResult<()> {
    let version_id = version_id.ok_or("三视图结果为空")?;
    let name = session.series.as_ref().unwrap().characters[index].name.clone();
    media::set_role_reference(
        state.clone(),
        session.workflow_id.clone(),
        name,
        version_id.clone(),
    )?;
    let character = &mut session.series.as_mut().unwrap().characters[index];
    character.version_id = Some(version_id);
    character.locked = true;
    save(state, session)
}

fn sheet_prompt(style: &str, character: &CharacterLock) -> String {
    let episodes = if character.appears_in.is_empty() {
        "出场集尚未确定".into()
    } else {
        character
            .appears_in
            .iter()
            .map(|index| format!("第{index}集"))
            .collect::<Vec<_>>()
            .join("、")
    };
    format!(
        "角色设定三视图，同一人物，正面、侧面、背面并排，全身，纯色背景，无文字，无场景。画风：{style}。身份：{}。出场：{episodes}。外观锁定：{}。{}",
        character.role, character.appearance, character.prompt
    )
}

async fn write_storyboard(app: &tauri::AppHandle, session: &mut Session) -> AppResult<()> {
    let state = app.state::<WorkflowState>();
    let series = session.series.as_ref().unwrap();
    if series.characters.iter().any(|character| !character.locked) {
        return Err("角色三视图尚未全部锁定，不能编排会生成画面的分镜".into());
    }
    let episode_index = series.episode_index + 1;
    let segment = series.segment;
    let episode = series
        .episodes
        .get(series.episode_index as usize)
        .cloned()
        .ok_or("当前集剧本不存在")?;
    let note = series.note.clone();
    let characters = series.characters.clone();
    let seconds = segment_seconds(session);
    event(
        &state,
        session,
        "storyboard",
        "running",
        format!("正在编排第 {episode_index} 集第 {segment} 段分镜"),
    )?;
    let cast = locked_cast(session.series.as_ref().unwrap());
    let value = providers::generate_json(
        &session.provider,
        "你是连续分镜导演。只输出 JSON。分镜必须使用已锁定的角色外观，每个镜头的 imagePrompt 和 videoPrompt 重复对应角色的脸型、发色、服装和标志物，不得重新设计人物。恰好 3 个镜头，时长合计等于给定秒数。coversEnding 表示这一段是否已经拍到该集结尾。",
        &json!({
            "episode": episode,
            "episodeIndex": episode_index,
            "segment": segment,
            "seconds": seconds,
            "lockedCharacters": characters,
            "revision": note,
            "skills": skill_text(&state)?,
        }),
        json!({"type":"object","properties":{"coversEnding":{"type":"boolean"},"summary":{"type":"string"},"shots":{"type":"array","items":{"type":"object","properties":{"id":{"type":"string"},"title":{"type":"string"},"description":{"type":"string"},"duration":{"type":"number"},"characters":{"type":"array","items":{"type":"string"}},"dialogue":{"type":"string"},"camera":{"type":"string"},"imagePrompt":{"type":"string"},"videoPrompt":{"type":"string"}},"required":["id","title","description","duration","characters","dialogue","camera","imagePrompt","videoPrompt"]}}},"required":["coversEnding","summary","shots"]}),
        0.3,
    )
    .await?;
    let covers_ending = value["coversEnding"].as_bool().unwrap_or(false);
    let summary = required(&value, "summary", 300)?.to_string();
    let mut board = json!({"shots": value["shots"]});
    align_storyboard(&mut board, seconds)?;
    for shot in board["shots"].as_array().unwrap() {
        let names = shot["characters"].as_array().cloned().unwrap_or_default();
        for name in names {
            let name = name.as_str().unwrap_or("");
            if !name.is_empty()
                && !session
                    .series
                    .as_ref()
                    .unwrap()
                    .characters
                    .iter()
                    .any(|character| character.name == name && character.locked)
            {
                return Err(format!(
                    "分镜使用了未锁定角色「{name}」。请修改分镜或先锁定该角色；尚未提交画面。"
                ));
            }
        }
    }
    let mut workflow = current_workflow(&state, &session.workflow_id)?;
    workflow.nodes[2].config.duration = u32::from(seconds);
    workflow.nodes[2].config.shot_count = 3;
    workflow.nodes[2].output = Some(artifact(NodeKind::Storyboard, board.clone()));
    workflow.nodes[2].stale = false;
    if let Some(production) = workflow.production.as_mut() {
        production.characters = cast;
    }
    workflow.updated_at = now();
    state.store.save_workflow(&workflow)?;
    if let Some(plan) = session.plan.as_mut() {
        plan.duration = seconds;
        plan.shot_count = 3;
        plan.summary = summary;
        plan.generation_mode = "frame".into();
    }
    let book = session.series.as_mut().unwrap();
    book.storyboard = Some(board);
    book.covers_ending = covers_ending;
    book.keyframe_version_id = None;
    save(&state, session)?;
    Ok(())
}

async fn make_keyframes(app: &tauri::AppHandle, session: &mut Session) -> AppResult<()> {
    let state = app.state::<WorkflowState>();
    let board = session
        .series
        .as_ref()
        .and_then(|item| item.storyboard.clone())
        .ok_or("请先确认当前集分镜")?;
    event(
        &state,
        session,
        "keyframes",
        "running",
        "正在按锁定的角色形象生成关键画面",
    )?;
    let lead = session
        .series
        .as_ref()
        .unwrap()
        .characters
        .iter()
        .find(|character| character.locked)
        .and_then(|character| character.version_id.clone())
        .ok_or("没有已锁定的角色三视图，不能生成关键画面")?;
    let Some(image) = session.request.config.image.clone() else {
        session.series.as_mut().unwrap().keyframe_version_id = Some(lead);
        save(&state, session)?;
        event(
            &state,
            session,
            "keyframes",
            "succeeded",
            "未配置额外关键画面模型，本段将直接使用已锁定的角色三视图，没有提交新的图片。",
        )?;
        return Ok(());
    };
    let video_cost = video_cost(session).unwrap_or(0);
    let total = image
        .budget_reservation_micro_usd
        .saturating_add(video_cost);
    if total > session.request.config.budget_micro_usd {
        return Err(
            "关键画面和后续视频的预算预留超过本次上限，尚未提交图片或视频。请提高上限后再继续。"
                .into(),
        );
    }
    let workflow = current_workflow(&state, &session.workflow_id)?;
    let artifact_id = workflow.nodes[2]
        .output
        .as_ref()
        .ok_or("分镜尚未保存")?
        .id
        .clone();
    let shot_id = board["shots"][0]["id"]
        .as_str()
        .unwrap_or("shot-01")
        .to_string();
    let positive = format!(
        "{}\n必须保持已锁定角色的脸型、发色、服装和标志物，不得重新设计人物。\n{}",
        locked_cast(session.series.as_ref().unwrap()),
        board["shots"][0]["imagePrompt"].as_str().unwrap_or("")
    );
    let request = cloud::CloudImageRequest {
        context: ShotContext {
            workflow_id: workflow.id,
            node_id: workflow.nodes[2].id.clone(),
            artifact_id,
            shot_id,
        },
        base_url: image.base_url,
        model: image.model,
        positive,
        negative: "改变脸型，改变发色，改变服装，文字，水印".into(),
        size: image.size,
        quality: image.quality,
        budget_reservation_micro_usd: image.budget_reservation_micro_usd,
        reference_version_id: Some(lead),
    };
    let intent = session.series.as_ref().unwrap().intent.clone();
    if let Some(id) = session.series.as_ref().unwrap().keyframe_job_id.clone() {
        let job: cloud::CloudImageJob = job_json(&state, "cloud_image_jobs", &id)?;
        match job.status.as_str() {
            "unknown" => {
                return Err("关键画面提交结果待核实，已保留任务号，未重新生成。".into());
            }
            "succeeded" if intent != "revise" => {
                let version = job
                    .asset_ids
                    .first()
                    .cloned()
                    .ok_or("关键画面结果为空")?;
                session.series.as_mut().unwrap().keyframe_version_id = Some(version);
                save(&state, session)?;
                return Ok(());
            }
            "failed" | "cancelled" | "succeeded" if intent != "resume" => {
                session.series.as_mut().unwrap().keyframe_job_id = None;
                save(&state, session)?;
            }
            "failed" | "cancelled" => {
                return Err("关键画面未成功。请写明修改后再重新生成；不会自动重试。".into());
            }
            _ => {
                let version = wait_image(app, &id).await?;
                session.series.as_mut().unwrap().keyframe_version_id = Some(version);
                save(&state, session)?;
                return Ok(());
            }
        }
    }
    if intent == "resume" {
        return Err("没有可查询的关键画面任务，未提交新图片。".into());
    }
    let id = uid();
    session.series.as_mut().unwrap().keyframe_job_id = Some(id.clone());
    save(&state, session)?;
    if let Err(error) = cloud::start_with_id(app.clone(), state.clone(), request, id.clone()) {
        let exists: bool = state
            .store
            .db()?
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM cloud_image_jobs WHERE id=?1)",
                [id],
                |row| row.get(0),
            )
            .unwrap_or(false);
        if !exists {
            session.series.as_mut().unwrap().keyframe_job_id = None;
            save(&state, session)?;
            return Err(format!("关键画面尚未提交：{error}。分镜和角色锁定保留。"));
        }
        return Err(error);
    }
    let version = wait_image(app, &id).await?;
    let workflow = current_workflow(&state, &session.workflow_id)?;
    let context = context_for(&workflow, &board)?;
    media::select_first_frame(state.clone(), context, version.clone())?;
    session.series.as_mut().unwrap().keyframe_version_id = Some(version);
    save(&state, session)?;
    Ok(())
}

async fn make_video(app: &tauri::AppHandle, session: &mut Session) -> AppResult<()> {
    let state = app.state::<WorkflowState>();
    let keyframe = session
        .series
        .as_ref()
        .and_then(|item| item.keyframe_version_id.clone())
        .ok_or("请先确认关键画面，再生成视频")?;
    if session.request.config.video.is_none() {
        return Err("生成视频前请先配置视频模型。剧本、分镜和角色锁定已保留，尚未提交视频。".into());
    }
    let seconds = session.plan.as_ref().map(|plan| plan.duration).unwrap_or(12);
    let cost = video_cost(session)?;
    if cost > session.request.config.budget_micro_usd {
        return Err("视频预算预留超过本次上限，尚未提交视频。".into());
    }
    event(
        &state,
        session,
        "video",
        "running",
        format!(
            "正在生成第 {} 集第 {} 段视频",
            session.series.as_ref().unwrap().episode_index + 1,
            session.series.as_ref().unwrap().segment
        ),
    )?;
    let intent = session.series.as_ref().unwrap().intent.clone();
    if session.video_job_id.is_some() && session.video_version_id.is_none() {
        let version = wait_video(app, session.video_job_id.as_deref().unwrap()).await?;
        session.video_version_id = Some(version);
        save(&state, session)?;
        return Ok(());
    }
    if session.video_version_id.is_some() && intent == "revise" {
        return Err("这一段视频已有结果。请先审看；未知或已完成的视频任务不会因为修改说明而重新提交。".into());
    }
    if session.video_version_id.is_some() && intent == "run" {
        session.video_job_id = None;
        session.output_path = None;
    }
    let workflow = current_workflow(&state, &session.workflow_id)?;
    let ctx = context_for(
        &workflow,
        session.series.as_ref().unwrap().storyboard.as_ref().unwrap(),
    )?;
    media::select_first_frame(state.clone(), ctx.clone(), keyframe.clone())?;
    let settings = session.request.config.video.clone().unwrap();
    let mut relay = settings.wulusai.clone();
    if let Some(item) = relay.as_mut() {
        item.mode = video::models::Mode::Frame;
    }
    let mut plan = session.plan.clone().unwrap();
    plan.duration = seconds;
    plan.generation_mode = "frame".into();
    plan.production.characters = locked_cast(session.series.as_ref().unwrap());
    let prompt = format!(
        "角色形象已锁定，不得改变脸型、发色、服装、体型或标志物。\n{}",
        sequence_prompt(&workflow, &plan)?
    );
    if prompt.chars().count() > 5000 {
        return Err("视频提示词超过 5000 字。请修改分镜，缩短已锁定外观的重复描述；尚未提交视频。".into());
    }
    let request = video::VideoRequest {
        context: ctx.clone(),
        sequence: Some(video::sequence::Sequence {
            shot_ids: workflow.nodes[2].output.as_ref().unwrap().value["shots"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|shot| shot["id"].as_str().map(str::to_string))
                .collect(),
        }),
        first_frame_version_id: keyframe,
        region: settings.region,
        resolution: settings.resolution,
        wulusai: relay,
        prompt,
        negative_prompt: "改变角色外观，分镜板，九宫格，字幕".into(),
        duration: seconds,
    };
    let id = uid();
    submit_video(&state, session, &id, || {
        video::start_with_id(app.clone(), state.clone(), request, id.clone()).map(|_| ())
    })?;
    let version = wait_video(app, &id).await?;
    video::select_video(state.clone(), ctx, version.clone())?;
    session.video_version_id = Some(version);
    save(&state, session)?;
    Ok(())
}

fn context_for(workflow: &Workflow, board: &Value) -> AppResult<ShotContext> {
    let output = workflow.nodes[2].output.as_ref().ok_or("分镜不可用")?;
    Ok(ShotContext {
        workflow_id: workflow.id.clone(),
        node_id: workflow.nodes[2].id.clone(),
        artifact_id: output.id.clone(),
        shot_id: board["shots"][0]["id"]
            .as_str()
            .or_else(|| output.value["shots"][0]["id"].as_str())
            .unwrap_or("shot-01")
            .into(),
    })
}
fn segment_seconds(session: &Session) -> u8 {
    session
        .request
        .config
        .video
        .as_ref()
        .and_then(|settings| {
            let model = if let Some(relay) = &settings.wulusai {
                video::models::find(&relay.model).ok()
            } else {
                video::models::wan().ok()
            };
            model.map(|item| item.duration.max.min(12))
        })
        .unwrap_or(12)
}
fn video_cost(session: &Session) -> AppResult<u64> {
    let settings = session
        .request
        .config
        .video
        .as_ref()
        .ok_or("视频模型未配置")?;
    if let Some(relay) = &settings.wulusai {
        Ok(relay.budget_reservation_micro_usd)
    } else {
        media::budget::video_estimate_micro_usd(
            &settings.region,
            segment_seconds(session),
            &settings.resolution,
        )
    }
}
fn locked_cast(state: &State) -> String {
    state
        .characters
        .iter()
        .filter(|character| character.locked)
        .map(|character| {
            format!(
                "{}（{}）：{}",
                character.name, character.role, character.appearance
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}
/// Characters locked later are exactly those named in the finished episode scripts.
pub(super) fn appearing_cast(bible: &Value, episodes: &[Value]) -> AppResult<Vec<CharacterLock>> {
    let listed = bible["characters"]
        .as_array()
        .ok_or("角色表无效，不能从分集内容锁定形象")?;
    let mut known = std::collections::HashMap::<String, &Value>::new();
    for character in listed {
        known.insert(required(character, "name", 40)?.to_string(), character);
    }
    let mut appears: std::collections::HashMap<String, Vec<u32>> = std::collections::HashMap::new();
    for episode in episodes {
        let index = episode["index"].as_u64().ok_or("分集序号无效")? as u32;
        let content = episode["content"].as_str().unwrap_or("");
        let mut seen = std::collections::HashSet::new();
        if let Some(names) = episode.get("characters").and_then(Value::as_array) {
            for name in names {
                let name = name.as_str().unwrap_or("").trim();
                if name.is_empty() {
                    return Err(format!("第 {index} 集包含空角色名，尚未锁定三视图"));
                }
                if !known.contains_key(name) {
                    return Err(format!(
                        "第 {index} 集出现了整体剧本未登记的角色「{name}」。请先修改整体剧本补充该角色的身份和外观；尚未锁定三视图。"
                    ));
                }
                if seen.insert(name.to_string()) {
                    appears.entry(name.to_string()).or_default().push(index);
                }
            }
        }
        for name in known.keys() {
            if name.chars().count() >= 2 && content.contains(name) && seen.insert(name.clone()) {
                appears.entry(name.clone()).or_default().push(index);
            }
        }
    }
    let mut cast = Vec::new();
    for character in listed {
        let name = character["name"].as_str().unwrap_or("");
        let Some(episodes_for) = appears.get(name) else {
            continue;
        };
        cast.push(CharacterLock {
            name: name.into(),
            role: character["role"].as_str().unwrap_or("").into(),
            appearance: character["appearance"].as_str().unwrap_or("").into(),
            prompt: String::new(),
            version_id: None,
            image_job_id: None,
            locked: false,
            appears_in: episodes_for.clone(),
        });
    }
    if cast.is_empty() {
        return Err("分集剧本没有写出需要锁定的主角或配角。请修改分集剧本；尚未提交图片。".into());
    }
    if cast.len() > MAX_CAST {
        return Err("分集内容里的出场角色超过 6 个。请修改剧本收窄角色；尚未提交图片。".into());
    }
    if !cast.iter().any(|character| character.role == "主角") {
        return Err("分集内容里没有主角。请修改剧本，让主角至少出现在一集；尚未锁定形象。".into());
    }
    Ok(cast)
}
fn merge_cast(previous: &[CharacterLock], next: Vec<CharacterLock>) -> AppResult<Vec<CharacterLock>> {
    for old in previous {
        let pending = old.image_job_id.is_some() && !old.locked;
        let kept = next.iter().find(|item| item.name == old.name);
        if pending && kept.is_none() {
            return Err(format!(
                "角色「{}」的三视图任务尚未核实，不能从出场名单中移除。请先查询原任务。",
                old.name
            ));
        }
        if pending && kept.is_some_and(|item| item.appearance != old.appearance) {
            return Err(format!(
                "角色「{}」的三视图提交结果待核实，不能改外观后重新生成。请先查询原任务。",
                old.name
            ));
        }
    }
    Ok(next
        .into_iter()
        .map(|mut character| {
            if let Some(old) = previous.iter().find(|item| item.name == character.name) {
                if old.appearance == character.appearance {
                    character.prompt = old.prompt.clone();
                    character.version_id = old.version_id.clone();
                    character.image_job_id = old.image_job_id.clone();
                    character.locked = old.locked;
                }
            }
            character
        })
        .collect())
}
fn episode_context(state: &State) -> Value {
    state
        .characters
        .iter()
        .map(|character| {
            let scenes: Vec<_> = state
                .episodes
                .iter()
                .filter(|episode| {
                    let index = episode["index"].as_u64().unwrap_or(0) as u32;
                    character.appears_in.contains(&index)
                })
                .map(|episode| {
                    json!({
                        "index": episode["index"],
                        "title": episode["title"],
                        "content": episode["content"].as_str().unwrap_or("").chars().take(1200).collect::<String>(),
                    })
                })
                .collect();
            json!({
                "name": character.name,
                "role": character.role,
                "appearance": character.appearance,
                "episodes": scenes,
            })
        })
        .collect()
}
fn production_from(series: &Value, characters: &str) -> Production {
    Production {
        style: series["style"].as_str().unwrap_or("").into(),
        characters: characters.into(),
        scene: series["scene"].as_str().unwrap_or("").into(),
        rules: series["rules"].as_str().unwrap_or("").into(),
    }
}
fn skill_text(state: &WorkflowState) -> AppResult<String> {
    let available = skills::catalog(state)?;
    let ids = ["anime-story", "character-continuity", "cinematic-storyboard"]
        .into_iter()
        .filter(|id| available.iter().any(|skill| skill.id == *id && skill.enabled))
        .map(str::to_string)
        .collect::<Vec<_>>();
    skills::instructions(state, &ids)
}
fn reference_image(state: &WorkflowState, id: Option<&str>) -> AppResult<Option<String>> {
    let Some(id) = id else {
        return Ok(None);
    };
    use base64::Engine;
    let bytes = std::fs::read(
        state
            .directory
            .join("assets")
            .join(format!("{id}.thumb.png")),
    )
    .map_err(|_| "参考图片预览已丢失，请重新导入图片")?;
    Ok(Some(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    )))
}
fn required<'a>(value: &'a Value, key: &str, max_chars: usize) -> AppResult<&'a str> {
    let text = value[key].as_str().unwrap_or("").trim();
    if text.is_empty() || text.chars().count() > max_chars {
        return Err(format!("「{key}」为空或超过 {max_chars} 字，请调整需求后重试"));
    }
    Ok(text)
}
fn text<'a>(value: &'a Value, key: &str) -> AppResult<&'a str> {
    value[key].as_str().ok_or_else(|| format!("缺少{key}"))
}

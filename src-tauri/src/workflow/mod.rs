pub mod comfyui;
mod device;
mod providers;
mod types;
use crate::assets::AssetStore;
use crate::db::Store;
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};
use tauri::Manager;
pub use types::*;

pub struct ActiveRun {
    id: String,
    cancel: Arc<AtomicBool>,
}
pub struct WorkflowState {
    pub store: Store,
    pub assets: AssetStore,
    active: Mutex<Option<ActiveRun>>,
}

pub fn init(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let mut directory = app.path().app_data_dir()?;
    // Native smoke tests use a separate DB, never the user's projects.
    if cfg!(debug_assertions) {
        if let Some(path) = std::env::var_os("FRAME_STUDIO_TEST_DATA_DIR") {
            directory = path.into();
        }
    }
    std::fs::create_dir_all(&directory)?;
    app.manage(WorkflowState {
        store: Store::open(&directory.join("studio.sqlite"))?,
        assets: AssetStore::open(directory.join("assets"))?,
        active: Mutex::new(None),
    });
    Ok(())
}
fn idle(state: &WorkflowState) -> AppResult<()> {
    if state.active.lock().map_err(|_| "任务锁不可用")?.is_some() {
        Err("有任务正在执行，请先停止或等待完成".into())
    } else {
        Ok(())
    }
}
#[tauri::command]
pub fn list_workflows(state: tauri::State<WorkflowState>) -> AppResult<Vec<Workflow>> {
    state.store.workflows()
}
#[tauri::command]
pub fn save_workflow(state: tauri::State<WorkflowState>, workflow: Workflow) -> AppResult<()> {
    state.store.save_workflow(&workflow)
}
#[tauri::command]
pub fn list_providers(state: tauri::State<WorkflowState>) -> AppResult<Vec<Provider>> {
    state.store.providers()
}
#[tauri::command]
pub fn save_provider(
    state: tauri::State<WorkflowState>,
    mut provider: Provider,
    api_key: Option<String>,
    clear_key: bool,
) -> AppResult<Provider> {
    idle(&state)?;
    providers::validate_provider(&provider)?;
    let previous = state
        .store
        .providers()?
        .into_iter()
        .find(|p| p.id == provider.id);
    // A saved key must never silently move to a different endpoint.
    if let Some(old) = &previous {
        if old.has_key
            && old.base_url.trim_end_matches('/') != provider.base_url.trim_end_matches('/')
            && api_key.is_none()
            && !clear_key
        {
            return Err("修改服务地址时请重新输入密钥，或勾选移除旧密钥".into());
        }
    }
    provider.has_key = previous.is_some_and(|p| p.has_key);
    if clear_key {
        providers::delete_key(&provider, &state.store)?;
        provider.has_key = false;
    }
    if let Some(key) = api_key {
        providers::save_key(&provider, &key, &state.store)?;
        provider.has_key = true;
    }
    state.store.save_provider(&provider)?;
    Ok(provider)
}
#[tauri::command]
pub fn save_providers(
    state: tauri::State<WorkflowState>,
    mut providers_to_save: Vec<Provider>,
    api_key: Option<String>,
    source_provider_id: Option<String>,
) -> AppResult<Vec<Provider>> {
    idle(&state)?;
    if providers_to_save.is_empty() || providers_to_save.len() > 100 {
        return Err("请选择 1–100 个模型后再保存".into());
    }
    let first = providers_to_save.first().ok_or("没有选择模型")?;
    let kind = first.kind.clone();
    let base_url = first.base_url.trim_end_matches('/').to_owned();
    let mut models = std::collections::HashSet::new();
    for provider in &providers_to_save {
        providers::validate_provider(provider)?;
        if provider.kind != kind
            || provider.base_url.trim_end_matches('/') != base_url
            || !models.insert(provider.model.clone())
        {
            return Err("批量保存的模型必须来自同一服务，且模型 ID 不能重复".into());
        }
    }
    let saved = state.store.providers()?;
    let source = source_provider_id
        .as_deref()
        .map(|id| {
            saved
                .iter()
                .find(|provider| provider.id == id)
                .ok_or("原模型连接不存在")
        })
        .transpose()?;
    if let Some(source) = source {
        if source.kind != kind || source.base_url.trim_end_matches('/') != base_url {
            return Err("原模型连接与当前服务地址不一致，请重新输入 API Key".into());
        }
    }
    let inherited_key = match api_key.as_deref().filter(|key| !key.trim().is_empty()) {
        Some(key) => Some(key.trim().to_owned()),
        None => source
            .map(|provider| providers::key_for(provider, &state.store))
            .transpose()?
            .flatten(),
    };
    if inherited_key
        .as_ref()
        .is_some_and(|key| key.len() > 4096 || key.contains(['\r', '\n']))
    {
        return Err("API Key 无效".into());
    }

    for provider in &mut providers_to_save {
        let previous = saved.iter().find(|item| item.id == provider.id);
        if let Some(old) = previous {
            if old.has_key
                && old.base_url.trim_end_matches('/') != provider.base_url.trim_end_matches('/')
                && inherited_key.is_none()
            {
                return Err("修改服务地址时请重新输入密钥".into());
            }
        }
        provider.has_key = previous.is_some_and(|item| item.has_key);
        if let Some(key) = &inherited_key {
            providers::save_key(provider, key, &state.store)?;
            provider.has_key = true;
        }
        state.store.save_provider(provider)?;
    }
    Ok(providers_to_save)
}
#[tauri::command]
pub async fn list_provider_models(
    state: tauri::State<'_, WorkflowState>,
    kind: String,
    base_url: String,
    api_key: Option<String>,
    provider_id: Option<String>,
) -> AppResult<Vec<String>> {
    let api_key = match api_key.filter(|key| !key.trim().is_empty()) {
        Some(key) => Some(key),
        None => match provider_id {
            Some(id) => {
                let provider = state.store.provider(&id)?;
                if provider.kind != kind
                    || provider.base_url.trim_end_matches('/') != base_url.trim_end_matches('/')
                {
                    return Err("当前服务地址已变化，请重新输入 API Key".into());
                }
                providers::key_for(&provider, &state.store)?
            }
            None => None,
        },
    };
    providers::list_models(&kind, &base_url, api_key).await
}
#[tauri::command]
pub fn remove_provider(state: tauri::State<WorkflowState>, id: String) -> AppResult<()> {
    idle(&state)?;
    let p = state.store.provider(&id)?;
    if p.has_key {
        providers::delete_key(&p, &state.store)?;
    }
    state
        .store
        .db()?
        .execute("DELETE FROM providers WHERE id=?1", [id])
        .map_err(|e| e.to_string())?;
    Ok(())
}
#[tauri::command]
pub async fn test_provider(
    state: tauri::State<'_, WorkflowState>,
    id: String,
) -> AppResult<String> {
    providers::test(&state.store.provider(&id)?, &state.store).await
}
#[tauri::command]
pub fn scan_device() -> AppResult<device::DeviceInfo> {
    device::scan()
}
#[tauri::command]
pub fn get_comfyui_config(state: tauri::State<WorkflowState>) -> AppResult<comfyui::ComfyUiConfig> {
    comfyui::load(&state.store)
}
#[tauri::command]
pub fn save_comfyui_config(
    state: tauri::State<WorkflowState>,
    config: comfyui::ComfyUiConfig,
) -> AppResult<()> {
    idle(&state)?;
    comfyui::save(&state.store, &config)
}
#[tauri::command]
pub async fn test_comfyui_connection(state: tauri::State<'_, WorkflowState>) -> AppResult<String> {
    comfyui::test(&comfyui::load(&state.store)?).await
}
#[tauri::command]
pub async fn queue_comfyui_job(
    state: tauri::State<'_, WorkflowState>,
    workflow_json: String,
    prompt: String,
    negative_prompt: String,
    workflow_id: String,
    shot_id: String,
) -> AppResult<comfyui::ComfyJob> {
    let workflow = state
        .store
        .workflows()?
        .into_iter()
        .find(|workflow| workflow.id == workflow_id)
        .ok_or("工作流不存在，请先保存工作流")?;
    let shot_exists = workflow.nodes.iter().any(|node| {
        node.kind == NodeKind::Storyboard
            && node.output.as_ref().is_some_and(|output| {
                output
                    .value
                    .get("shots")
                    .and_then(serde_json::Value::as_array)
                    .is_some_and(|shots| {
                        shots.iter().any(|shot| {
                            shot.get("id").and_then(serde_json::Value::as_str)
                                == Some(shot_id.as_str())
                        })
                    })
            })
    });
    if !shot_exists {
        return Err("镜头不属于当前已保存的工作流分镜".into());
    }
    let config = comfyui::load(&state.store)?;
    comfyui::queue(
        &state.store,
        &config,
        &workflow_json,
        &prompt,
        &negative_prompt,
        &workflow_id,
        &shot_id,
    )
    .await
}
#[tauri::command]
pub fn list_comfyui_jobs(
    state: tauri::State<WorkflowState>,
    workflow_id: String,
) -> AppResult<Vec<comfyui::ComfyJobRecord>> {
    state.store.comfy_jobs(&workflow_id)
}
#[tauri::command]
pub async fn get_comfyui_job(
    state: tauri::State<'_, WorkflowState>,
    prompt_id: String,
) -> AppResult<comfyui::ComfyJob> {
    let config = comfyui::load(&state.store)?;
    comfyui::get_job(&state.store, &config, &prompt_id).await
}
#[tauri::command]
pub fn list_runs(
    state: tauri::State<WorkflowState>,
    workflow_id: String,
) -> AppResult<Vec<RunRecord>> {
    state
        .store
        .runs(Some(&workflow_id))
        .map(|r| r.into_iter().take(30).collect())
}
#[tauri::command]
pub fn get_run(state: tauri::State<WorkflowState>, id: String) -> AppResult<RunRecord> {
    state.store.run(&id)
}
#[tauri::command]
pub fn cancel_run(state: tauri::State<WorkflowState>, id: String) -> AppResult<()> {
    let active = state.active.lock().map_err(|_| "任务锁不可用")?;
    if let Some(a) = active.as_ref().filter(|a| a.id == id) {
        a.cancel.store(true, Ordering::SeqCst);
        Ok(())
    } else {
        Err("任务已经结束".into())
    }
}
#[tauri::command]
pub fn validate_artifact(kind: NodeKind, value: serde_json::Value) -> AppResult<Artifact> {
    validate_output(&kind, &value)?;
    Ok(Artifact {
        id: uid(),
        kind,
        value,
        created_at: now(),
        source: "manual".into(),
    })
}

#[tauri::command]
pub fn start_run(
    app: tauri::AppHandle,
    state: tauri::State<WorkflowState>,
    workflow: Workflow,
    target: Option<String>,
) -> AppResult<RunRecord> {
    let order = validate_graph(&workflow, target.is_none())?;
    let selected = if let Some(id) = &target {
        if !order.contains(id) {
            return Err("节点不存在".into());
        }
        let selected = workflow
            .nodes
            .iter()
            .find(|n| &n.id == id)
            .ok_or("节点不存在")?;
        if selected.kind == NodeKind::Brief && selected.config.text.trim().is_empty() {
            return Err("请填写创作需求".into());
        }
        let requires_text_provider = matches!(
            selected.kind,
            NodeKind::Story | NodeKind::Storyboard | NodeKind::Prompt
        );
        if requires_text_provider && !workflow.edges.iter().any(|e| &e.target == id) {
            return Err("请连接节点输入".into());
        }
        for edge in workflow.edges.iter().filter(|e| &e.target == id) {
            let parent = workflow
                .nodes
                .iter()
                .find(|n| n.id == edge.source)
                .ok_or("上游不存在")?;
            let is_static_source = matches!(
                parent.kind,
                NodeKind::Brief | NodeKind::Character | NodeKind::Style | NodeKind::Group
            );
            if !is_static_source && (parent.stale || parent.output.is_none()) {
                return Err("请先运行或确认上游节点的最新结果".into());
            }
        }
        vec![id.clone()]
    } else {
        order
    };
    let all_providers = state.store.providers()?;
    let mut used = vec![];
    for n in workflow.nodes.iter().filter(|n| {
        selected.contains(&n.id)
            && matches!(
                n.kind,
                NodeKind::Story | NodeKind::Storyboard | NodeKind::Prompt
            )
    }) {
        let provider = all_providers
            .iter()
            .find(|p| p.id == n.config.provider_id)
            .ok_or_else(|| format!("请为「{}」选择可用的模型连接", n.label))?;
        if !used.iter().any(|p: &Provider| p.id == provider.id) {
            used.push(provider.clone());
        }
    }
    let mut active = state.active.lock().map_err(|_| "任务锁不可用")?;
    if active.is_some() {
        return Err("已有工作流正在执行".into());
    }
    let run = RunRecord {
        id: uid(),
        workflow_id: workflow.id.clone(),
        started_at: now(),
        finished_at: None,
        status: "running".into(),
        snapshot: workflow,
        providers: used,
        nodes: selected
            .iter()
            .map(|id| NodeRun {
                node_id: id.clone(),
                status: "pending".into(),
                message: String::new(),
                output: None,
            })
            .collect(),
    };
    state.store.save_workflow(&run.snapshot)?;
    state.store.save_run(&run)?;
    let cancel = Arc::new(AtomicBool::new(false));
    *active = Some(ActiveRun {
        id: run.id.clone(),
        cancel: cancel.clone(),
    });
    let execution = run.clone();
    tauri::async_runtime::spawn(async move {
        let state = app.state::<WorkflowState>();
        let mut execution = execution;
        if let Err(error) = execute(&state, &mut execution, cancel).await {
            execution.status = "failed".into();
            if let Some(n) = execution.nodes.iter_mut().find(|n| n.status == "running") {
                n.status = "failed".into();
                n.message = error;
            }
        }
        for n in &mut execution.nodes {
            if n.status == "pending" {
                n.status = "skipped".into();
            }
        }
        execution.finished_at = Some(now());
        if state.store.save_run(&execution).is_err() {
            eprintln!("Could not persist final workflow state");
        }
        if let Ok(mut a) = state.active.lock() {
            *a = None;
        };
    });
    Ok(run)
}

async fn cancelled(cancel: Arc<AtomicBool>) {
    while !cancel.load(Ordering::SeqCst) {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}
async fn execute(
    state: &WorkflowState,
    run: &mut RunRecord,
    cancel: Arc<AtomicBool>,
) -> AppResult<()> {
    let mut values: HashMap<String, serde_json::Value> = run
        .snapshot
        .nodes
        .iter()
        .filter_map(|n| {
            if n.kind == NodeKind::Brief {
                Some((n.id.clone(), serde_json::json!({"text":n.config.text})))
            } else if !n.stale {
                n.output.as_ref().map(|a| (n.id.clone(), a.value.clone()))
            } else {
                None
            }
        })
        .collect();
    for index in 0..run.nodes.len() {
        if cancel.load(Ordering::SeqCst) {
            run.status = "cancelled".into();
            return Ok(());
        }
        let node = run
            .snapshot
            .nodes
            .iter()
            .find(|n| n.id == run.nodes[index].node_id)
            .ok_or("节点不存在")?
            .clone();
        run.nodes[index].status = "running".into();
        state.store.save_run(run)?;
        let value = match node.kind {
            NodeKind::Brief => serde_json::json!({"text": node.config.text}),
            NodeKind::Character => serde_json::json!({
                "characterId": node.config.character_id.clone().unwrap_or_default(),
                "characterStateId": node.config.character_state_id.clone(),
                "label": node.label,
                "text": node.config.text
            }),
            NodeKind::Style => serde_json::json!({
                "skillIds": node.config.skill_ids,
                "extra": node.config.extra,
                "label": node.label
            }),
            NodeKind::Group => serde_json::json!({}),
            NodeKind::ImageGen | NodeKind::VideoGen | NodeKind::AudioGen | NodeKind::Director3d => {
                if let Some(existing) = node.output.as_ref() {
                    existing.value.clone()
                } else {
                    serde_json::json!({"assetIds": []})
                }
            }
            NodeKind::Story | NodeKind::Storyboard | NodeKind::Prompt => {
                let incoming: Vec<_> = run
                    .snapshot
                    .edges
                    .iter()
                    .filter(|e| e.target == node.id)
                    .collect();
                if incoming.is_empty() {
                    return Err("缺少输入".into());
                }
                let bundled_input = if incoming.len() == 1 {
                    values
                        .get(&incoming[0].source)
                        .ok_or("上游结果不可用")?
                        .clone()
                } else {
                    let mut map = serde_json::Map::new();
                    let mut extra_inputs = Vec::new();
                    for edge in &incoming {
                        let upstream = values.get(&edge.source).ok_or("上游结果不可用")?.clone();
                        let key = edge
                            .target_handle
                            .clone()
                            .unwrap_or_else(|| "input".to_string());
                        if key == "char_refs" || key == "style_in" {
                            extra_inputs.push(serde_json::json!({
                                "port": key,
                                "value": upstream
                            }));
                        } else {
                            map.insert(key, upstream);
                        }
                    }
                    if !extra_inputs.is_empty() {
                        map.insert("contextRefs".into(), serde_json::Value::Array(extra_inputs));
                    }
                    serde_json::Value::Object(map)
                };
                let provider = run
                    .providers
                    .iter()
                    .find(|p| p.id == node.config.provider_id)
                    .ok_or("模型配置不存在")?;
                tokio::select! {
                    result=providers::generate(provider,&node,&bundled_input,&state.store)=>result?,
                    ()=cancelled(cancel.clone())=> {
                        run.nodes[index].status="cancelled".into();
                        run.nodes[index].message="已停止等待与后续调度；服务端可能仍在生成或计费".into();
                        run.status="cancelled".into();return Ok(());
                    }
                }
            }
        };
        values.insert(node.id.clone(), value.clone());
        run.nodes[index].output = Some(Artifact {
            id: uid(),
            kind: node.kind,
            value,
            created_at: now(),
            source: "model".into(),
        });
        run.nodes[index].status = "succeeded".into();
        state.store.save_run(run)?;
    }
    run.status = "succeeded".into();
    Ok(())
}

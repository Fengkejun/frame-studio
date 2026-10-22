//! Opt-in native engine integration tests for platforms without WebView2 CDP.
//! No IPC command, real endpoint, user key, or arbitrary output path is accepted.
use super::*;
use media::{composition, speech};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Input {
    phase: String,
    provider: Provider,
    request: Request,
    speech_base: String,
    session_id: Option<String>,
}

fn local_endpoint(value: &str) -> AppResult<()> {
    let url = reqwest::Url::parse(value).map_err(|e| e.to_string())?;
    if url.scheme() != "http"
        || url.host_str() != Some("127.0.0.1")
        || url.port().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err("Native smoke endpoints must be explicit IPv4 loopback HTTP ports".into());
    }
    Ok(())
}

pub(crate) fn start(app: &tauri::AppHandle) -> AppResult<()> {
    if std::env::var("FRAME_STUDIO_NATIVE_SMOKE").as_deref() != Ok("1") {
        return Ok(());
    }
    let directory = std::env::var_os("FRAME_STUDIO_TEST_DATA_DIR")
        .map(std::path::PathBuf::from)
        .ok_or("Native smoke requires an isolated data directory")?;
    if !directory.is_absolute() {
        return Err("Native smoke data directory must be absolute".into());
    }
    let input: Input = serde_json::from_slice(
        &std::fs::read(directory.join("native-agent-test.json")).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    if ![
        "full",
        "modify",
        "low-budget",
        "lost",
        "short",
        "hold",
        "resume",
        "history",
        "history-check",
        "missing-key",
    ]
    .contains(&input.phase.as_str())
    {
        return Err("Unknown native smoke stage".into());
    }
    local_endpoint(&input.provider.base_url)?;
    local_endpoint(&input.speech_base)?;
    let video = input
        .request
        .config
        .video
        .as_ref()
        .and_then(|v| v.wulusai.as_ref())
        .ok_or("Native smoke requires a loopback video relay")?;
    local_endpoint(&video.base_url)?;
    if let Some(image) = &input.request.config.image {
        local_endpoint(&image.base_url)?;
    }
    if input.request.config.auto_search_skills || input.provider.has_key {
        return Err("Native smoke must not use external skill search or user credentials".into());
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let outcome = tokio::time::timeout(Duration::from_secs(70), run(&app, &input)).await;
        let report = match outcome {
            Ok(Ok(result)) => json!({"ok":true,"result":result}),
            Ok(Err(error)) => json!({"ok":false,"error":error}),
            Err(_) => json!({"ok":false,"error":"Native smoke timed out"}),
        };
        // Only the hold stage intentionally leaves fake credentials for restart recovery.
        if input.phase != "hold" {
            let relay = &input
                .request
                .config
                .video
                .as_ref()
                .unwrap()
                .wulusai
                .as_ref()
                .unwrap()
                .base_url;
            let _ = video::wulusai::clear_wulusai_video_key(relay.clone());
            let _ = speech::clear_speech_key(input.speech_base.clone());
            if let Some(image) = &input.request.config.image {
                let _ = cloud::clear_cloud_image_key(Some(image.base_url.clone()));
            }
        }
        let report_path = directory.join("native-agent-report.json");
        let temporary = directory.join("native-agent-report.pending");
        if let Ok(bytes) = serde_json::to_vec_pretty(&report) {
            if std::fs::write(&temporary, bytes).is_ok() {
                let _ = std::fs::rename(temporary, report_path);
            }
        }
        if input.phase != "hold" {
            app.exit(if report["ok"] == true { 0 } else { 1 });
        }
    });
    Ok(())
}

async fn settled(app: &tauri::AppHandle, id: &str) -> AppResult<Session> {
    loop {
        let session = get_agent_session(app.state(), id.into())?;
        if !matches!(session.status.as_str(), "running" | "planning") {
            return Ok(session);
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

async fn run(app: &tauri::AppHandle, input: &Input) -> AppResult<Value> {
    let state = app.state::<WorkflowState>();
    let directory = state.directory.clone();
    if input.phase == "history-check" {
        let session = get_agent_session(
            app.state(),
            input.session_id.clone().ok_or("Missing history session")?,
        )?;
        let purged: String =
            read(&state, "native-history-purged")?.ok_or("Missing purge evidence")?;
        if get_agent_session(app.state(), purged.clone()).is_ok()
            || read::<history::Metadata>(&state, &format!("agent-history:{purged}"))?.is_some()
        {
            return Err("Purged history reappeared after restart".into());
        }
        current_workflow(&state, &session.workflow_id)?;
        video::video_preview(
            app.clone(),
            session
                .video_version_id
                .clone()
                .ok_or("Missing retained video")?,
        )
        .await?;
        return Ok(json!({"session":session,"purgedAfterRestart":true}));
    }
    if input.phase == "history" {
        use history::{update_agent_history, Action};
        let id = input.session_id.clone().ok_or("Missing history session")?;
        let original = get_agent_session(app.state(), id.clone())?;
        let workflow = serde_json::to_value(current_workflow(&state, &original.workflow_id)?)
            .map_err(|e| e.to_string())?;
        update_agent_history(
            app.state(),
            id.clone(),
            Action::Rename,
            Some("原生历史管理验证".into()),
        )?;
        update_agent_history(app.state(), id.clone(), Action::Pin, None)?;
        update_agent_history(app.state(), id.clone(), Action::Archive, None)?;
        if !resume_agent(app.clone(), app.state(), id.clone())
            .err()
            .is_some_and(|e| e.contains("请先恢复"))
        {
            return Err("Archived session was allowed to resume".into());
        }
        let mut follow_up = original.request.clone();
        follow_up.parent_id = Some(id.clone());
        if !start_agent(app.clone(), app.state(), follow_up)
            .err()
            .is_some_and(|e| e.contains("请先恢复"))
        {
            return Err("Archived parent was allowed to submit new work".into());
        }
        update_agent_history(app.state(), id.clone(), Action::Trash, None)?;
        let restored = update_agent_history(app.state(), id.clone(), Action::Restore, None)?;
        if restored.history.archived_at.is_none() || !restored.history.pinned {
            return Err("Restore lost archive or pin state".into());
        }
        update_agent_history(app.state(), id.clone(), Action::Unarchive, None)?;
        let session = update_agent_history(app.state(), id, Action::Unpin, None)?;
        let mut before = serde_json::to_value(&original).map_err(|e| e.to_string())?;
        let mut after = serde_json::to_value(&session).map_err(|e| e.to_string())?;
        before.as_object_mut().unwrap().remove("history");
        after.as_object_mut().unwrap().remove("history");
        if before != after
            || workflow
                != serde_json::to_value(current_workflow(&state, &session.workflow_id)?)
                    .map_err(|e| e.to_string())?
        {
            return Err("History management mutated production state".into());
        }
        // Delete only a disposable session in this isolated test profile.
        // Its project and media are shared with the original to exercise retention.
        let mut disposable = session.clone();
        disposable.id = uid();
        save(&state, &mut disposable)?;
        update_agent_history(app.state(), disposable.id.clone(), Action::Trash, None)?;
        if history::purge_agent_history(app.state(), disposable.id.clone(), false).is_ok() {
            return Err("Permanent delete accepted without confirmation".into());
        }
        let mut second = disposable.clone();
        second.id = uid();
        save(&state, &mut second)?;
        update_agent_history(app.state(), second.id.clone(), Action::Trash, None)?;
        let batch_ids = vec![disposable.id.clone(), second.id.clone()];
        history::batch_agent_history(
            app.state(),
            batch_ids.clone(),
            history::BatchAction::Restore,
            true,
        )?;
        for id in &batch_ids {
            if get_agent_session(app.state(), id.clone())?
                .history
                .deleted_at
                .is_some()
            {
                return Err("Batch restore did not restore all records".into());
            }
            update_agent_history(app.state(), id.clone(), Action::Trash, None)?;
        }
        history::batch_agent_history(app.state(), batch_ids, history::BatchAction::Purge, true)?;
        if get_agent_session(app.state(), second.id).is_ok() {
            return Err("Batch purge left a record".into());
        }
        if get_agent_session(app.state(), disposable.id.clone()).is_ok() {
            return Err("Deleted session remained readable".into());
        }
        put(&state, "native-history-purged", &disposable.id)?;
        if workflow
            != serde_json::to_value(current_workflow(&state, &session.workflow_id)?)
                .map_err(|e| e.to_string())?
        {
            return Err("Permanent history deletion altered the shared project".into());
        }
        return Ok(json!({"session":session}));
    }
    if input.phase == "resume" {
        let id = input.session_id.clone().ok_or("Missing recovery session")?;
        let previous = get_agent_session(app.state(), id.clone())?;
        if previous.status != "interrupted" {
            return Err(format!(
                "Expected interrupted after process restart, got {}",
                previous.status
            ));
        }
        let skills = directory.join("agent/skills");
        let backup = directory.join("agent/skills-during-recovery");
        std::fs::rename(&skills, &backup).map_err(|e| e.to_string())?;
        let result = async {
            resume_agent(app.clone(), app.state(), id.clone())?;
            settled(app, &id).await
        }
        .await;
        std::fs::rename(backup, skills).map_err(|e| e.to_string())?;
        return result.map(|session| json!({"session":session}));
    }
    save_provider(app.state(), input.provider.clone(), None, false)?;
    save_agent_config(app.state(), input.request.config.clone())?;
    let relay = &input
        .request
        .config
        .video
        .as_ref()
        .unwrap()
        .wulusai
        .as_ref()
        .unwrap()
        .base_url;
    if input.phase == "missing-key" {
        video::wulusai::clear_wulusai_video_key(relay.clone())?;
    } else {
        video::wulusai::save_wulusai_video_key(relay.clone(), "native-fixture-video-key".into())?;
    }
    if let Some(image) = &input.request.config.image {
        cloud::save_cloud_image_key(
            "native-fixture-image-key".into(),
            Some(image.base_url.clone()),
        )?;
    }
    if matches!(input.phase.as_str(), "missing-key" | "low-budget") {
        let before = sessions(&state)?.len();
        let readiness = preflight::check(
            &state,
            &input.request.config,
            input.request.script_only,
            input.request.reference_version_id.as_deref(),
        );
        if readiness.ready {
            return Err("Invalid setup passed preflight".into());
        }
        let error = start_agent(app.clone(), app.state(), input.request.clone())
            .err()
            .ok_or("Invalid setup started generation")?;
        if sessions(&state)?.len() != before {
            return Err("Preflight rejection persisted a generation task".into());
        }
        return Ok(json!({"readiness":readiness,"startError":error}));
    }
    let initial = start_agent(app.clone(), app.state(), input.request.clone())?;
    if input.phase == "hold" {
        loop {
            let session = get_agent_session(app.state(), initial.id.clone())?;
            if let Some(id) = &session.video_job_id {
                let jobs = video::list_video_jobs(app.state(), session.workflow_id.clone())?;
                if jobs.iter().any(|j| j.id == *id && j.task_id.is_some()) {
                    let duplicate =
                        start_agent(app.clone(), app.state(), input.request.clone()).err();
                    let workflow = current_workflow(&state, &session.workflow_id)?;
                    let edit = save_workflow(app.state(), workflow).err();
                    let provider_edit =
                        save_provider(app.state(), input.provider.clone(), None, false).err();
                    let provider_remove =
                        remove_provider(app.state(), input.provider.id.clone()).err();
                    return Ok(
                        json!({"session":session,"duplicateError":duplicate,"editError":edit,"providerEditError":provider_edit,"providerRemoveError":provider_remove}),
                    );
                }
            }
            if session.status == "failed" || session.status == "paused" {
                return Err(session.message);
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
    let mut session = settled(app, &initial.id).await?;
    if input.phase == "lost" {
        resume_agent(app.clone(), app.state(), session.id.clone())?;
        session = settled(app, &session.id).await?;
    }
    // Budget rejection can finish before the project is created.
    let workflow = state
        .store
        .workflows()?
        .into_iter()
        .find(|w| w.id == session.workflow_id);
    if input.phase != "full" || session.status != "succeeded" {
        return Ok(json!({"session":session,"workflow":workflow}));
    }
    let version = session
        .video_version_id
        .clone()
        .ok_or("No generated video")?;
    let tools =
        serde_json::to_value(composition::check_export_tools().await).map_err(|e| e.to_string())?;
    if tools["ready"] != true {
        return Err(format!("Export tools unavailable: {tools}"));
    }
    let video_preview = video::video_preview(app.clone(), version.clone()).await?;
    speech::save_speech_key(
        input.speech_base.clone(),
        "native-fixture-speech-key".into(),
    )?;
    let catalog = speech::voices::list_speech_voices(
        input.speech_base.clone(),
        "gemini-3.8-flash-lite-tts".into(),
    )
    .await?;
    let job = speech::start_speech_job(
        app.clone(),
        app.state(),
        speech::SpeechRequest {
            workflow_id: session.workflow_id.clone(),
            base_url: input.speech_base.clone(),
            model: "gemini-3.8-flash-lite-tts".into(),
            input: "你好，这是雨夜星光的回信。".into(),
            voice: "Sulafat".into(),
            speed: 1.0,
            response_format: "wav".into(),
            instructions: "温柔自然的中文旁白".into(),
            voice_catalog_id: Some(catalog.id),
            budget_reservation_micro_usd: 100_000,
        },
    )?;
    let speech = loop {
        let jobs = speech::list_speech_jobs(app.state(), session.workflow_id.clone())?;
        let current = jobs
            .into_iter()
            .find(|j| j.id == job.id)
            .ok_or("Speech job missing")?;
        if !matches!(current.status.as_str(), "submitting" | "saving") {
            break current;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    if speech.status != "succeeded" {
        return Err(format!("Speech: {}", speech.message));
    }
    let draft: composition::Composition = serde_json::from_value(json!({
        "workflowId":session.workflow_id,"clips":[{"versionId":version,"trimStartMs":0,"trimEndMs":12000,"caption":"星光来信"}],
        "aspect":"16:9","resolution":720,"musicVersionId":null,"voiceVersionId":speech.asset_id,
        "musicVolume":30,"subtitleFormat":"srt","subtitleText":"1\n00:00:00,000 --> 00:00:03,000\n星光来信\n"
    })).map_err(|e| e.to_string())?;
    let job = composition::start_export(
        app.clone(),
        app.state(),
        draft,
        directory.join("anime-final.mp4").to_string_lossy().into(),
    )?;
    let export = loop {
        let jobs = composition::list_export_jobs(app.state(), session.workflow_id.clone())?;
        let current = jobs
            .into_iter()
            .find(|j| j.id == job.id)
            .ok_or("Export job missing")?;
        if current.status != "running" {
            break current;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    if export.status != "succeeded" {
        return Err(format!("Export: {}", export.message));
    }
    let export_preview = composition::export_preview(app.clone(), export.id.clone()).await?;
    Ok(
        json!({"session":session,"workflow":workflow,"speech":speech,"export":export,"tools":tools,"videoPreview":video_preview,"exportPreview":export_preview}),
    )
}

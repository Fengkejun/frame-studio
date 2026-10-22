use super::*;
pub(super) fn fixture_state() -> WorkflowState {
    WorkflowState {
        store: Store::open(std::path::Path::new(":memory:")).unwrap(),
        active: Mutex::new(None),
        media_active: Mutex::new(None),
        video_active: Mutex::new(HashMap::new()),
        export_active: Mutex::new(None),
        speech_active: Mutex::new(None),
        transcription_active: Mutex::new(None),
        model_pull: Mutex::new(None),
        comfy_download: Mutex::new(None),
        directory: std::path::PathBuf::new(),
    }
}

#[test]
fn video_preflight_failure_clears_only_an_unsubmitted_job_id() {
    let state = fixture_state();
    let (_, mut session) = fixture();
    let error = submit_video(&state, &mut session, "not-submitted", || {
        Err("请先保存当前 Wulusai 服务的 API Key".into())
    })
    .unwrap_err();
    assert!(error.contains("视频尚未提交"));
    assert!(error.contains("API Key"));
    assert!(session.video_job_id.is_none());
    let saved: Session = read(&state, "agent-task:session").unwrap().unwrap();
    assert!(saved.video_job_id.is_none());

    // A persisted attempt must retain its identity even if submission fails.
    let error = submit_video(&state, &mut session, "uncertain", || {
        state
            .store
            .db()?
            .execute(
                "INSERT INTO video_jobs VALUES ('uncertain','workflow','{}',1)",
                [],
            )
            .unwrap();
        Err("提交结果未知".into())
    })
    .unwrap_err();
    assert_eq!(error, "提交结果未知");
    assert_eq!(session.video_job_id.as_deref(), Some("uncertain"));
    let saved: Session = read(&state, "agent-task:session").unwrap().unwrap();
    assert_eq!(saved.video_job_id.as_deref(), Some("uncertain"));

    submit_video(&state, &mut session, "success", || Ok(())).unwrap();
    assert_eq!(session.video_job_id.as_deref(), Some("success"));
}

pub(super) fn fixture() -> (Plan, Session) {
    let config:Config=serde_json::from_value(json!({"providerId":"p","video":{"region":"singapore","resolution":"480P","wulusai":{"baseUrl":"https://example.com","model":"grok-imagine-video-1.5-lite","mode":"text","ratio":null,"budgetReservationMicroUsd":500000}},"image":null,"budgetMicroUsd":1000000,"autoSearchSkills":false})).unwrap();
    let plan:Plan=serde_json::from_value(json!({"title":"短片","summary":"连续叙事","duration":12,"storyDuration":12,"shotCount":3,"production":{"style":"二维","characters":"同一小猫","scene":"屋顶","rules":"雨夜不变"},"steps":["write_story","write_storyboard","generate_video"],"skillIds":["anime-story"],"skillSearchQuery":"","generationMode":"text"})).unwrap();
    let s = Session {
        id: "session".into(),
        workflow_id: "workflow".into(),
        request: Request {
            goal: "创作短片".into(),
            config,
            reference_version_id: None,
            parent_id: None,
            script_only: false,
            mode: String::new(),
        },
        provider: Provider {
            id: "p".into(),
            name: "p".into(),
            kind: "openai".into(),
            base_url: "https://example.com/v1".into(),
            model: "chat".into(),
            has_key: false,
        },
        status: "running".into(),
        message: String::new(),
        plan: None,
        events: vec![],
        cursor: 0,
        image_job_id: None,
        video_job_id: None,
        video_version_id: None,
        reference_version_id: None,
        output_path: None,
        created_at: now(),
        updated_at: now(),
        history: history::Metadata::default(),
        series: None,
    };
    (plan, s)
}
#[test]
fn tool_plan_respects_dependencies_model_limits_and_budget_before_media() {
    let (p, mut s) = fixture();
    assert!(validate_plan(&p, &s).is_ok());
    let mut bad = p.clone();
    bad.steps.swap(0, 1);
    assert!(validate_plan(&bad, &s).is_err());
    bad = p.clone();
    bad.duration = 16;
    bad.story_duration = 16;
    assert!(validate_plan(&bad, &s).is_err());
    s.request.config.budget_micro_usd = 10000;
    assert!(validate_plan(&p, &s).unwrap_err().contains("预算"));
    let (mut p, mut s) = fixture();
    p.generation_mode = "frame".into();
    p.steps.insert(2, "generate_image".into());
    assert!(validate_plan(&p, &s).is_err());
    p.steps.remove(2);
    s.reference_version_id = Some("reference".into());
    assert!(validate_plan(&p, &s).is_ok());
}
#[test]
fn script_only_plans_do_not_request_media_and_keep_a_valid_advanced_graph() {
    let (mut p, mut s) = fixture();
    s.request.script_only = true;
    s.request.config.video = None;
    p.steps.pop();
    assert!(validate_plan(&p, &s).is_ok());
    let workflow = make_workflow(&s, &p);
    assert!(validate_graph(&workflow, true).is_ok());
    s.request.script_only = false;
    assert!(validate_plan(&p, &s).is_ok());
    s.request.script_only = true;
    p.steps.push("generate_video".into());
    assert!(validate_plan(&p, &s).is_err());
}
#[test]
fn rounding_drift_is_aligned_without_another_model_request() {
    let mut value = json!({"shots":[{"id":"1","title":"镜头","description":"动作","duration":4.1,"characters":[],"dialogue":"","camera":"推进","imagePrompt":"首帧","videoPrompt":"动作"},{"id":"2","title":"镜头","description":"动作","duration":4.1,"characters":[],"dialogue":"","camera":"推进","imagePrompt":"首帧","videoPrompt":"动作"},{"id":"3","title":"镜头","description":"动作","duration":4.1,"characters":[],"dialogue":"","camera":"推进","imagePrompt":"首帧","videoPrompt":"动作"}]});
    align_storyboard(&mut value, 12).unwrap();
    let total: f64 = value["shots"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["duration"].as_f64().unwrap())
        .sum();
    assert!((total - 12.0).abs() < 0.001);
    assert!(align_storyboard(&mut value, 15).is_err());
}

#[test]
fn follow_up_writers_receive_previous_work_and_board_uses_revised_story() {
    let (plan, mut session) = fixture();
    let mut original = make_workflow(&session, &plan);
    original.nodes[1].output = Some(artifact(
        NodeKind::Story,
        json!({"title":"星光来信","content":"邮差给小猫送信，小猫在屋顶收信。"}),
    ));
    original.nodes[2].output = Some(artifact(
        NodeKind::Storyboard,
        json!({"shots":[{"id":"original-shot","dialogue":"这封信是给你的。"}]}),
    ));
    let previous = json!({"goal":session.request.goal,"plan":plan,"workflow":original});
    session.request.goal = "只把结尾改成小猫主动回信，保留其他设定。".into();
    session.request.parent_id = Some("parent-session".into());
    let mut revised = make_workflow(&session, &plan);
    let story_input = text_input(&session, &plan, &revised, "连续性技能", Some(&previous));
    assert_eq!(story_input["goal"], session.request.goal);
    assert_eq!(story_input["previous"], previous);
    assert_eq!(
        story_input["previous"]["workflow"]["nodes"][1]["output"]["value"]["title"],
        "星光来信"
    );
    assert!(story_input["story"].is_null());

    revised.nodes[1].output = Some(artifact(
        NodeKind::Story,
        json!({"title":"星光回信","content":"邮差给小猫送信，小猫写下回信。"}),
    ));
    let board_input = text_input(&session, &plan, &revised, "连续性技能", Some(&previous));
    assert_eq!(board_input["previous"], previous);
    assert_eq!(board_input["story"]["value"]["title"], "星光回信");
    assert_eq!(
        board_input["previous"]["workflow"]["nodes"][2]["output"]["value"]["shots"][0]["id"],
        "original-shot"
    );
    assert_eq!(
        original.nodes[1].output.as_ref().unwrap().value["title"],
        "星光来信"
    );
    assert_eq!(
        original.nodes[2].output.as_ref().unwrap().value["shots"][0]["id"],
        "original-shot"
    );
}

#[test]
fn new_creation_has_no_previous_work_in_writer_input() {
    let (plan, session) = fixture();
    let workflow = make_workflow(&session, &plan);
    let input = text_input(&session, &plan, &workflow, "", None);
    assert!(input["previous"].is_null());
    assert_eq!(input["goal"], session.request.goal);
    assert_eq!(input["segmentDuration"], 12);
}

#[test]
fn video_recovery_does_not_read_or_replace_original_skills() {
    let (plan, mut session) = fixture();
    session.plan = Some(plan.clone());
    // No skill directory exists: only new text generation needs those documents.
    let state = WorkflowState {
        store: Store::open(std::path::Path::new(":memory:")).unwrap(),
        active: Mutex::new(None),
        media_active: Mutex::new(None),
        video_active: Mutex::new(HashMap::new()),
        export_active: Mutex::new(None),
        speech_active: Mutex::new(None),
        transcription_active: Mutex::new(None),
        model_pull: Mutex::new(None),
        comfy_download: Mutex::new(None),
        directory: std::env::temp_dir().join(format!("frame-agent-missing-{}", uid())),
    };
    assert!(load_instructions(&state, &mut session, true)
        .unwrap()
        .is_empty());
    assert_eq!(session.plan.as_ref().unwrap().skill_ids, plan.skill_ids);
    assert!(session.events.is_empty());
    assert!(load_instructions(&state, &mut session, false).is_err());
}

#[test]
fn series_gate_advances_in_order_and_revise_drops_later_results() {
    let mut state = series::State::fresh();
    assert!(series::continue_target(&state, "continue").is_err());
    state.focus = "series_script".into();
    state.completed.push("series_script".into());
    assert_eq!(
        series::apply_continue(&mut state, "continue").unwrap(),
        "episode_scripts"
    );
    state.completed.push("episode_scripts".into());
    state.episode_count = 2;
    state.focus = "video".into();
    state.completed.extend([
        "character_lock".into(),
        "storyboard".into(),
        "keyframes".into(),
        "video".into(),
    ]);
    state.covers_ending = false;
    assert_eq!(
        series::apply_continue(&mut state, "next_segment").unwrap(),
        "storyboard"
    );
    assert_eq!(state.episode_index, 0);
    assert_eq!(state.segment, 2);
    assert!(!state.completed.iter().any(|id| id == "video"));
    state.focus = "video".into();
    state.completed.push("video".into());
    state.covers_ending = true;
    assert!(series::continue_target(&state, "next_segment").is_err());
    series::apply_continue(&mut state, "continue").unwrap();
    assert_eq!(state.episode_index, 1);
    series::prepare_revise(&mut state, "series_script", "把结局改成和解").unwrap();
    assert!(state.completed.is_empty());
    assert!(state.characters.is_empty());
    assert_eq!(state.focus, "series_script");
    assert!(series::prepare_revise(&mut state, "video", "重做视频").is_err());
}

#[test]
fn character_sheet_budget_is_refused_before_submission() {
    assert!(series::image_budget(3, 400_000, 2_000_000).is_ok());
    assert!(series::image_budget(3, 400_000, 500_000)
        .unwrap_err()
        .contains("尚未提交图片"));
    assert!(series::image_budget(0, 100_000, 1_000_000).is_err());
    assert!(series::image_budget(7, 100_000, 10_000_000).is_err());
}

#[test]
fn cast_is_taken_from_characters_present_in_episode_scripts() {
    let bible = serde_json::json!({
        "characters": [
            {"name":"林夏","role":"主角","appearance":"黑发蓝眼，青色邮差制服"},
            {"name":"阿白","role":"配角","appearance":"橘白短毛猫，颈间红绳"},
            {"name":"路人","role":"配角","appearance":"灰衣店主"}
        ]
    });
    let episodes = vec![
        serde_json::json!({"index":1,"title":"雨夜","content":"林夏在屋顶遇见阿白。","characters":["林夏"]}),
        serde_json::json!({"index":2,"title":"回信","content":"林夏独自离开。","characters":["林夏","阿白"]}),
    ];
    let cast = series::appearing_cast(&bible, &episodes).unwrap();
    assert_eq!(cast.len(), 2);
    assert_eq!(cast[0].name, "林夏");
    assert_eq!(cast[0].role, "主角");
    assert_eq!(cast[0].appears_in, vec![1, 2]);
    assert_eq!(cast[1].name, "阿白");
    assert_eq!(cast[1].appears_in, vec![1, 2]);
    let unknown = vec![serde_json::json!({"index":1,"title":"意外","content":"新人登场","characters":["新人"]})];
    assert!(series::appearing_cast(&bible, &unknown)
        .unwrap_err()
        .contains("尚未锁定三视图"));
}

#[test]
fn old_session_without_series_fields_still_loads_as_short_film() {
    let (_, session) = fixture();
    let mut value = serde_json::to_value(&session).unwrap();
    value.as_object_mut().unwrap().remove("series");
    value["request"].as_object_mut().unwrap().remove("mode");
    let loaded: Session = serde_json::from_value(value).unwrap();
    assert!(loaded.series.is_none());
    assert_eq!(loaded.request.mode, "");
}


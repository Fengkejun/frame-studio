use super::*;

#[test]
fn partial_video_unknown_tools_and_output_type_mismatches_are_rejected() {
    let (p, s) = fixture();
    let mut bad = p.clone();
    bad.story_duration = 30;
    assert!(validate_plan(&bad, &s).unwrap_err().contains("第一段"));
    bad.steps = vec!["write_story".into(), "write_storyboard".into()];
    bad.output_type = Some(OutputType::ScriptOnly);
    validate_plan(&bad, &s).unwrap();
    let workflow = make_workflow(&s, &bad);
    assert_eq!(workflow.nodes[2].config.duration, 30);
    for output in [OutputType::ImageNarrative, OutputType::ScriptOnly] {
        bad = p.clone();
        bad.output_type = Some(output);
        assert!(validate_plan(&bad, &s).unwrap_err().contains("输出类型"));
    }
    bad = p.clone();
    bad.steps.insert(2, "unregistered_tool".into());
    assert!(validate_plan(&bad, &s).unwrap_err().contains("工具顺序"));
    bad = p.clone();
    bad.output_type = Some(OutputType::NativeVideo);
    validate_plan(&bad, &s).unwrap();
    bad.generation_mode = "image-narrative".into();
    assert!(validate_plan(&bad, &s).unwrap_err().contains("视频方式"));
}

#[test]
fn pre_media_guard_rechecks_saved_storyboard_count_time_and_staleness() {
    let (p, s) = fixture();
    let mut workflow = make_workflow(&s, &p);
    workflow.nodes[2].output = Some(artifact(
        NodeKind::Storyboard,
        json!({"shots":(1..=3).map(|i| json!({
        "id":format!("shot-{i}"),"title":"镜头","description":"动作","duration":4,
        "characters":[],"dialogue":"","camera":"推进","imagePrompt":"首帧","videoPrompt":"动作"
    })).collect::<Vec<_>>()}),
    ));
    validate_media_storyboard(&workflow, &p).unwrap();
    let original = workflow.clone();
    workflow.nodes[2].output.as_mut().unwrap().value["shots"]
        .as_array_mut()
        .unwrap()
        .pop();
    assert!(validate_media_storyboard(&workflow, &p)
        .unwrap_err()
        .contains("数量"));
    workflow = original.clone();
    workflow.nodes[2].output.as_mut().unwrap().value["shots"][0]["duration"] = json!(5);
    assert!(validate_media_storyboard(&workflow, &p)
        .unwrap_err()
        .contains("总时长"));
    workflow = original;
    workflow.nodes[2].stale = true;
    assert!(validate_media_storyboard(&workflow, &p)
        .unwrap_err()
        .contains("失效"));
}

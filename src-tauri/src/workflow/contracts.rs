//! Shared production bounds and deterministic storyboard validation. No network.
use super::types::{validate_output, AppResult, NodeKind};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::LazyLock;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Limits {
    pub schema_version: u8,
    pub max_shots: u32,
    pub max_duration_seconds: u32,
    pub duration_tolerance_seconds: f64,
    pub rounding_tolerance_seconds: f64,
    pub output_types: Vec<String>,
}

pub static LIMITS: LazyLock<Limits> = LazyLock::new(|| {
    let limits: Limits = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../src/shared/production-contract.json"
    )))
    .expect("embedded production contract must be valid");
    assert_eq!(limits.schema_version, 1, "unsupported production contract");
    assert_eq!(
        limits.output_types,
        ["native-video", "image-narrative", "script-only"]
    );
    limits
});

fn target(count: u32, duration: f64) -> AppResult<()> {
    if !(1..=LIMITS.max_shots).contains(&count)
        || !duration.is_finite()
        || !(1.0..=f64::from(LIMITS.max_duration_seconds)).contains(&duration)
    {
        return Err("计划镜头数或目标时长超出制作范围".into());
    }
    Ok(())
}

pub fn validate_storyboard(value: &Value, count: u32, duration: f64) -> AppResult<()> {
    target(count, duration)?;
    validate_output(&NodeKind::Storyboard, value)?;
    let shots = value["shots"].as_array().ok_or("分镜列表无效")?;
    if shots.len() != count as usize {
        return Err("分镜数量与制作计划不一致，尚未提交媒体生成".into());
    }
    let total: f64 = shots
        .iter()
        .filter_map(|shot| shot["duration"].as_f64())
        .sum();
    if !total.is_finite() || (total - duration).abs() > LIMITS.duration_tolerance_seconds {
        return Err("分镜总时长与制作计划不一致，尚未提交媒体生成".into());
    }
    Ok(())
}

// Only bounded rounding drift may be reconciled, on a copy. A failed validation
// must not mutate the saved storyboard or trigger a second model request.
pub fn align_storyboard(value: &mut Value, count: u32, duration: f64) -> AppResult<()> {
    target(count, duration)?;
    validate_output(&NodeKind::Storyboard, value)?;
    let shots = value["shots"].as_array().ok_or("分镜列表无效")?;
    if shots.len() != count as usize {
        return Err("分镜数量与制作计划不一致，尚未提交媒体生成".into());
    }
    let total: f64 = shots
        .iter()
        .filter_map(|shot| shot["duration"].as_f64())
        .sum();
    let delta = duration - total;
    if !delta.is_finite() || delta.abs() > LIMITS.rounding_tolerance_seconds {
        return Err("分镜总时长偏离计划，请调整需求后重试；未自动重试".into());
    }
    let mut aligned = value.clone();
    if delta.abs() > LIMITS.duration_tolerance_seconds {
        let last = aligned["shots"]
            .as_array_mut()
            .and_then(|shots| shots.last_mut())
            .ok_or("分镜为空")?;
        last["duration"] = json!(last["duration"].as_f64().ok_or("镜头时长无效")? + delta);
    }
    validate_storyboard(&aligned, count, duration)?;
    *value = aligned;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn board(durations: &[f64]) -> Value {
        json!({"shots": durations.iter().enumerate().map(|(i, duration)| json!({
            "id":format!("shot-{i}"),"title":"镜头","description":"动作",
            "duration":duration,"characters":[],"dialogue":"","camera":"推进",
            "imagePrompt":"首帧","videoPrompt":"动作"
        })).collect::<Vec<_>>()})
    }
    #[test]
    fn embedded_limits_are_versioned_and_shared_with_the_frontend() {
        assert_eq!(LIMITS.schema_version, 1);
        assert_eq!(LIMITS.max_shots, 24);
        assert_eq!(LIMITS.max_duration_seconds, 600);
        assert!(LIMITS.duration_tolerance_seconds > 0.0);
        assert!(LIMITS.rounding_tolerance_seconds > LIMITS.duration_tolerance_seconds);
        assert_eq!(
            LIMITS.output_types,
            ["native-video", "image-narrative", "script-only"]
        );
    }
    #[test]
    fn storyboard_count_duration_ids_and_boundaries_match_the_plan() {
        let value = board(&[4.0, 4.0, 4.0]);
        validate_storyboard(&value, 3, 12.0).unwrap();
        assert!(validate_storyboard(&value, 2, 12.0).is_err());
        assert!(validate_storyboard(&value, 3, 13.0).is_err());
        assert!(validate_storyboard(&value, 0, 12.0).is_err());
        assert!(validate_storyboard(&value, 25, 12.0).is_err());
        assert!(validate_storyboard(&value, 3, f64::NAN).is_err());
        validate_storyboard(&board(&[1.0]), 1, 1.0).unwrap();
        validate_storyboard(&board(&[25.0; 24]), 24, 600.0).unwrap();
        let mut duplicate = value.clone();
        duplicate["shots"][1]["id"] = duplicate["shots"][0]["id"].clone();
        assert!(validate_storyboard(&duplicate, 3, 12.0).is_err());
    }
    #[test]
    fn only_rounding_is_aligned_and_failed_validation_preserves_the_input() {
        let mut value = board(&[4.1, 4.1, 4.1]);
        align_storyboard(&mut value, 3, 12.0).unwrap();
        validate_storyboard(&value, 3, 12.0).unwrap();
        for (mut value, count, duration) in [
            (board(&[4.0, 4.0, 4.0]), 2, 12.0),
            (board(&[4.0, 4.0, 4.0]), 3, 13.0),
            (board(&[0.9, 0.1]), 2, 1.0),
        ] {
            if duration == 1.0 {
                value["shots"][0]["duration"] = json!(1.3);
            }
            let saved = value.clone();
            assert!(align_storyboard(&mut value, count, duration).is_err());
            assert_eq!(saved, value);
        }
    }
}

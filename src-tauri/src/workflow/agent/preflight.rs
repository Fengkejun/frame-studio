//! Local-only readiness checks. Never request generation or claim model permission.
use super::*;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    label: String,
    status: String,
    message: String,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub ready: bool,
    pub checks: Vec<Check>,
}
impl Report {
    pub(crate) fn add(&mut self, label: &str, result: AppResult<String>) {
        let (status, message) = match result {
            Ok(message) => ("ready", message),
            Err(error) => {
                self.ready = false;
                ("error", error)
            }
        };
        self.checks.push(Check {
            label: label.into(),
            status: status.into(),
            message,
        });
    }
    pub(crate) fn warning(&mut self, label: &str, message: &str) {
        self.checks.push(Check {
            label: label.into(),
            status: "warning".into(),
            message: message.into(),
        });
    }
    pub(crate) fn ensure_ready(self) -> AppResult<()> {
        if self.ready {
            return Ok(());
        }
        Err(format!(
            "开始前还需完成：{}。请打开模型设置处理，尚未调用生成服务。",
            self.checks
                .iter()
                .filter(|c| c.status == "error")
                .map(|c| format!("{}：{}", c.label, c.message))
                .collect::<Vec<_>>()
                .join("；")
        ))
    }
}

#[tauri::command]
pub fn check_agent_readiness(
    state: tauri::State<WorkflowState>,
    config: Config,
    script_only: bool,
    reference_version_id: Option<String>,
    mode: Option<String>,
) -> AppResult<Report> {
    if mode.as_deref() == Some("series") {
        return Ok(super::series::readiness(
            &state,
            &config,
            reference_version_id.as_deref(),
        ));
    }
    Ok(check(
        &state,
        &config,
        script_only,
        reference_version_id.as_deref(),
    ))
}

pub(super) fn check(
    state: &WorkflowState,
    config: &Config,
    script_only: bool,
    reference: Option<&str>,
) -> Report {
    let mut report = Report {
        ready: true,
        checks: vec![],
    };
    report.add(
        "文本模型",
        (|| {
            let p = state.store.provider(&config.provider_id)?;
            providers::validate_provider(&p)?;
            providers::check_saved_key(&p)?;
            Ok(format!(
                "{} · {}；实际服务权限请在模型连接中检测",
                p.name, p.model
            ))
        })(),
    );
    report.add(
        "预算设置",
        validate_config(config).map(|_| "媒体预算上限已设置，文本费用另计".into()),
    );
    if let Some(id) = reference {
        report.add(
            "参考图",
            media::asset(state, id).map(|_| "参考图已登记".into()),
        );
    }
    if script_only {
        report.warning("制作范围", "本次仅生成剧本与分镜，不调用图片或视频生成。");
        return report;
    }
    if let Some(v) = &config.video {
        report.add(
            "视频模型",
            (|| {
                let model = if let Some(relay) = &v.wulusai {
                    video::models::find(&relay.model)?
                } else {
                    video::models::wan()?
                };
                let mode =
                    if reference.is_some() && model.modes.contains(&video::models::Mode::Frame) {
                        video::models::Mode::Frame
                    } else if model.modes.contains(&video::models::Mode::Text) {
                        video::models::Mode::Text
                    } else {
                        video::models::Mode::Frame
                    };
                model.validate(
                    model.duration.min,
                    &v.resolution,
                    mode,
                    v.wulusai.as_ref().and_then(|r| r.ratio.as_deref()),
                )?;
                if let Some(r) = &v.wulusai {
                    if !(10_000..=1_000_000_000).contains(&r.budget_reservation_micro_usd) {
                        return Err("视频预算预留须在 0.01–1000 美元之间".into());
                    }
                    if r.budget_reservation_micro_usd > config.budget_micro_usd {
                        return Err("视频预算预留超过本次预算上限".into());
                    }
                }
                let saved = if let Some(r) = &v.wulusai {
                    video::wulusai::wulusai_video_key_status(r.base_url.clone())?
                } else {
                    video::video_key_status(v.region.clone())?
                };
                if !saved {
                    return Err("尚未保存当前视频服务的 API Key".into());
                }
                if mode == video::models::Mode::Frame
                    && reference.is_none()
                    && config.image.is_none()
                {
                    return Err("此模型需要首帧，请添加参考图或启用图片工具".into());
                }
                Ok(format!(
                    "{} · {}；单条支持 {}–{} 秒",
                    model.name, v.resolution, model.duration.min, model.duration.max
                ))
            })(),
        );
    } else {
        report.warning(
            "制作范围",
            "尚未配置视频模型，本次只会制作剧本与分镜。要生成短视频，请先打开模型设置。",
        );
    }
    if let Some(i) = &config.image {
        report.add(
            "图片工具",
            (|| {
                cloud::validate(&cloud::CloudImageRequest {
                    context: ShotContext {
                        workflow_id: String::new(),
                        node_id: String::new(),
                        artifact_id: String::new(),
                        shot_id: String::new(),
                    },
                    base_url: i.base_url.clone(),
                    model: i.model.clone(),
                    positive: "配置检查".into(),
                    negative: String::new(),
                    size: i.size.clone(),
                    quality: i.quality.clone(),
                    budget_reservation_micro_usd: i.budget_reservation_micro_usd,
                    reference_version_id: None,
                })?;
                if !cloud::cloud_image_key_status(Some(i.base_url.clone()))? {
                    return Err("尚未保存当前图片服务的 API Key；不用生图时可关闭图片工具".into());
                }
                Ok(format!("{} · {}", i.model, i.size))
            })(),
        );
    }
    report.warning("检查范围", "仅检查本机配置与密钥是否存在，不发送收费请求；服务可用性、模型权限和实际费用以服务商为准。");
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn script_only_skips_media_and_missing_provider_is_actionable() {
        let state = super::super::tests::fixture_state();
        let (_, session) = super::super::tests::fixture();
        let report = check(&state, &session.request.config, true, None);
        assert!(!report.ready);
        assert!(!report.checks.iter().any(|c| c.label == "视频模型"));
        state.store.save_provider(&session.provider).unwrap();
        assert!(check(&state, &session.request.config, true, None).ready);
    }
}

use reqwest::{redirect::Policy, Client, Url};
use serde::{Deserialize, Serialize};
use std::time::Duration;

use super::AppResult;
use crate::db::Store;

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ComfyUiConfig {
    pub base_url: String,
    #[serde(default)]
    pub workflow_json: String,
}

fn validated_url(config: &ComfyUiConfig) -> AppResult<Url> {
    let url = Url::parse(config.base_url.trim()).map_err(|_| "ComfyUI 地址无效")?;
    let is_loopback = matches!(
        url.host_str(),
        Some("localhost" | "127.0.0.1" | "[::1]" | "::1")
    );
    if !is_loopback
        || url.scheme() != "http"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || !matches!(url.path(), "" | "/")
    {
        return Err("ComfyUI 目前仅允许连接本机回环地址，例如 http://127.0.0.1:8188".into());
    }
    Ok(url)
}

pub fn save(store: &Store, config: &ComfyUiConfig) -> AppResult<()> {
    validated_url(config)?;
    if config.workflow_json.len() > 2_000_000 {
        return Err("ComfyUI 工作流模板不能超过 2 MB".into());
    }
    if !config.workflow_json.trim().is_empty() {
        let template: serde_json::Value =
            serde_json::from_str(&config.workflow_json).map_err(|_| "ComfyUI 模板不是有效 JSON")?;
        if !template.is_object() {
            return Err("ComfyUI API 工作流模板必须是 JSON 对象".into());
        }
    }
    store.save_setting(
        "comfyui.base_url",
        config.base_url.trim().trim_end_matches('/'),
    )?;
    store.save_setting("comfyui.workflow_json", config.workflow_json.trim())
}

pub fn load(store: &Store) -> AppResult<ComfyUiConfig> {
    let base_url = store
        .setting("comfyui.base_url")?
        .unwrap_or_else(|| "http://127.0.0.1:8188".into());
    let workflow_json = store.setting("comfyui.workflow_json")?.unwrap_or_default();
    Ok(ComfyUiConfig {
        base_url,
        workflow_json,
    })
}

pub async fn test(config: &ComfyUiConfig) -> AppResult<String> {
    let url = validated_url(config)?;
    let client = Client::builder()
        .redirect(Policy::none())
        .connect_timeout(Duration::from_secs(3))
        .timeout(Duration::from_secs(5))
        .build()
        .map_err(|_| "无法创建 ComfyUI 连接")?;
    let endpoint = url.join("system_stats").map_err(|_| "ComfyUI 地址无效")?;
    let response = client
        .get(endpoint)
        .send()
        .await
        .map_err(|_| "无法连接 ComfyUI，请检查服务是否启动以及端口是否正确")?;
    if !response.status().is_success() {
        return Err(format!(
            "ComfyUI 返回 HTTP {}，请检查服务地址",
            response.status().as_u16()
        ));
    }
    let mut body = Vec::new();
    let mut response = response;
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "读取 ComfyUI 响应失败")?
    {
        if body.len() + chunk.len() > 1_000_000 {
            return Err("ComfyUI 状态响应超过 1 MB 限制".into());
        }
        body.extend_from_slice(&chunk);
    }
    let value: serde_json::Value =
        serde_json::from_slice(&body).map_err(|_| "ComfyUI 返回了无效的状态 JSON")?;
    if !value.get("system").is_some() || !value.get("devices").is_some() {
        return Err("服务可访问，但响应不是有效的 ComfyUI system_stats 数据".into());
    }
    Ok("ComfyUI 本机服务连接正常。此测试仅读取运行状态，不提交生成任务。".into())
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComfyOutput {
    pub filename: String,
    pub subfolder: String,
    pub media_type: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComfyJob {
    pub prompt_id: String,
    pub status: String,
    pub outputs: Vec<ComfyOutput>,
    pub error: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComfyJobRecord {
    pub workflow_id: String,
    pub shot_id: String,
    pub job: ComfyJob,
}

fn replace_placeholders(
    value: &mut serde_json::Value,
    prompt: &str,
    negative: &str,
    found: &mut bool,
) {
    match value {
        serde_json::Value::String(text) => {
            if text.contains("{{prompt}}") {
                *found = true;
                *text = text.replace("{{prompt}}", prompt);
            }
            *text = text.replace("{{negative_prompt}}", negative);
        }
        serde_json::Value::Array(items) => {
            for item in items {
                replace_placeholders(item, prompt, negative, found);
            }
        }
        serde_json::Value::Object(items) => {
            for item in items.values_mut() {
                replace_placeholders(item, prompt, negative, found);
            }
        }
        _ => {}
    }
}

pub async fn queue(
    store: &Store,
    config: &ComfyUiConfig,
    workflow_json: &str,
    prompt: &str,
    negative_prompt: &str,
    workflow_id: &str,
    shot_id: &str,
) -> AppResult<ComfyJob> {
    let base = validated_url(config)?;
    if workflow_json.len() > 2_000_000
        || prompt.trim().is_empty()
        || prompt.len() > 32_000
        || negative_prompt.len() > 12_000
    {
        return Err("工作流模板或提示词无效，或超过大小限制".into());
    }
    let mut workflow: serde_json::Value =
        serde_json::from_str(workflow_json).map_err(|_| "ComfyUI 工作流模板不是有效 JSON")?;
    if !workflow.is_object() {
        return Err("ComfyUI API 工作流模板必须是 JSON 对象".into());
    }
    let mut found_prompt = false;
    replace_placeholders(&mut workflow, prompt, negative_prompt, &mut found_prompt);
    if !found_prompt {
        return Err("模板中必须包含 {{prompt}} 提示词占位符".into());
    }
    let client = Client::builder()
        .redirect(Policy::none())
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|_| "无法创建 ComfyUI 连接")?;
    let endpoint = base.join("prompt").map_err(|_| "ComfyUI 地址无效")?;
    let response = client
        .post(endpoint)
        .json(&serde_json::json!({ "prompt": workflow }))
        .send()
        .await
        .map_err(|_| "提交 ComfyUI 任务失败，请检查服务状态")?;
    if !response.status().is_success() {
        return Err(format!(
            "ComfyUI 拒绝工作流，HTTP {}，请检查模板节点配置",
            response.status().as_u16()
        ));
    }
    let mut body = Vec::new();
    let mut response = response;
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "读取 ComfyUI 提交结果失败")?
    {
        if body.len() + chunk.len() > 1_000_000 {
            return Err("ComfyUI 提交响应超过 1 MB 限制".into());
        }
        body.extend_from_slice(&chunk);
    }
    let value: serde_json::Value =
        serde_json::from_slice(&body).map_err(|_| "ComfyUI 提交结果不是有效 JSON")?;
    let prompt_id = value
        .get("prompt_id")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .ok_or("ComfyUI 未返回任务 ID")?
        .to_owned();
    if workflow_id.is_empty()
        || workflow_id.len() > 128
        || shot_id.is_empty()
        || shot_id.len() > 128
    {
        return Err("工作流或镜头关联无效".into());
    }
    let job = ComfyJob {
        prompt_id,
        status: "queued".into(),
        outputs: vec![],
        error: String::new(),
    };
    store.save_comfy_job(workflow_id, shot_id, &job)?;
    Ok(job)
}

pub async fn get_job(
    store: &Store,
    config: &ComfyUiConfig,
    prompt_id: &str,
) -> AppResult<ComfyJob> {
    if prompt_id.is_empty()
        || prompt_id.len() > 128
        || !prompt_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-')
    {
        return Err("ComfyUI 任务 ID 无效".into());
    }
    let (workflow_id, shot_id, mut job) = store.comfy_job(prompt_id)?;
    if job.status == "succeeded" || job.status == "failed" {
        return Ok(job);
    }
    let base = validated_url(config)?;
    let client = Client::builder()
        .redirect(Policy::none())
        .connect_timeout(Duration::from_secs(3))
        .timeout(Duration::from_secs(8))
        .build()
        .map_err(|_| "无法创建 ComfyUI 连接")?;
    let endpoint = base
        .join(&format!("history/{prompt_id}"))
        .map_err(|_| "ComfyUI 地址无效")?;
    let response = client
        .get(endpoint)
        .send()
        .await
        .map_err(|_| "查询 ComfyUI 任务失败")?;
    if !response.status().is_success() {
        return Err(format!(
            "查询 ComfyUI 任务失败，HTTP {}",
            response.status().as_u16()
        ));
    }
    let mut body = Vec::new();
    let mut response = response;
    while let Some(chunk) = response.chunk().await.map_err(|_| "读取任务状态失败")? {
        if body.len() + chunk.len() > 2_000_000 {
            return Err("ComfyUI 任务响应超过 2 MB 限制".into());
        }
        body.extend_from_slice(&chunk);
    }
    let history: serde_json::Value =
        serde_json::from_slice(&body).map_err(|_| "ComfyUI 任务状态不是有效 JSON")?;
    if let Some(item) = history.get(prompt_id) {
        let status = item
            .pointer("/status/status_str")
            .and_then(|v| v.as_str())
            .unwrap_or_default();
        let completed = item
            .pointer("/status/completed")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        job.status = if completed || status == "success" {
            "succeeded"
        } else if status == "error" {
            "failed"
        } else {
            "running"
        }
        .into();
        if job.status == "failed" {
            job.error = item
                .pointer("/status/messages")
                .map(|v| v.to_string())
                .unwrap_or_else(|| "ComfyUI 工作流执行失败".into());
        }
        if let Some(outputs) = item.get("outputs").and_then(|v| v.as_object()) {
            for node in outputs.values() {
                for key in ["images", "videos", "gifs"] {
                    if let Some(files) = node.get(key).and_then(|v| v.as_array()) {
                        for file in files {
                            if let Some(filename) = file.get("filename").and_then(|v| v.as_str()) {
                                job.outputs.push(ComfyOutput {
                                    filename: filename.chars().take(255).collect(),
                                    subfolder: file
                                        .get("subfolder")
                                        .and_then(|v| v.as_str())
                                        .unwrap_or_default()
                                        .chars()
                                        .filter(|c| {
                                            c.is_ascii_alphanumeric()
                                                || matches!(c, '-' | '_' | '/')
                                        })
                                        .take(255)
                                        .collect(),
                                    media_type: file
                                        .get("type")
                                        .and_then(|v| v.as_str())
                                        .unwrap_or("output")
                                        .chars()
                                        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
                                        .take(32)
                                        .collect(),
                                });
                            }
                        }
                    }
                }
            }
        }
    }
    store.save_comfy_job(&workflow_id, &shot_id, &job)?;
    Ok(job)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces_prompt_tokens_without_touching_other_template_values() {
        let mut template = serde_json::json!({
            "1": { "inputs": { "text": "{{prompt}}", "negative": "{{negative_prompt}}" } },
            "2": { "inputs": { "seed": 123 } }
        });
        let mut found = false;
        replace_placeholders(&mut template, "雨夜街道", "模糊", &mut found);
        assert!(found);
        assert_eq!(template["1"]["inputs"]["text"], "雨夜街道");
        assert_eq!(template["1"]["inputs"]["negative"], "模糊");
        assert_eq!(template["2"]["inputs"]["seed"], 123);
    }

    #[test]
    fn only_accepts_local_http_api_roots() {
        for base_url in ["http://127.0.0.1:8188", "http://localhost:8188/"] {
            assert!(validated_url(&ComfyUiConfig {
                base_url: base_url.into(),
                workflow_json: String::new(),
            })
            .is_ok());
        }
        for base_url in [
            "https://example.com",
            "http://192.168.1.2:8188",
            "http://127.0.0.1:8188/api",
            "http://user:pass@127.0.0.1:8188",
            "http://127.0.0.1:8188?token=secret",
        ] {
            assert!(validated_url(&ComfyUiConfig {
                base_url: base_url.into(),
                workflow_json: String::new(),
            })
            .is_err());
        }
    }
}

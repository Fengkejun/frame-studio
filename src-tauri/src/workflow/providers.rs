use super::types::*;
use crate::db::Store;
use reqwest::{Client, Url};
use serde_json::{json, Value};
use std::time::Duration;
use zeroize::Zeroize;

#[cfg(windows)]
mod windows_secret {
    use super::AppResult;
    use windows_sys::Win32::{
        Foundation::{GetLastError, LocalFree},
        Security::Cryptography::{
            CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
        },
    };
    use zeroize::Zeroize;

    const ENTROPY: &[u8] = b"FRAME-STUDIO-MODEL-CREDENTIALS-V1";

    fn transform(data: &[u8], protect: bool) -> AppResult<Vec<u8>> {
        let mut input = data.to_vec();
        let mut entropy = ENTROPY.to_vec();
        let input_blob = CRYPT_INTEGER_BLOB {
            cbData: input.len() as u32,
            pbData: input.as_mut_ptr(),
        };
        let entropy_blob = CRYPT_INTEGER_BLOB {
            cbData: entropy.len() as u32,
            pbData: entropy.as_mut_ptr(),
        };
        let mut output = CRYPT_INTEGER_BLOB::default();
        let success = unsafe {
            if protect {
                CryptProtectData(
                    &input_blob,
                    std::ptr::null(),
                    &entropy_blob,
                    std::ptr::null(),
                    std::ptr::null(),
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut output,
                )
            } else {
                CryptUnprotectData(
                    &input_blob,
                    std::ptr::null_mut(),
                    &entropy_blob,
                    std::ptr::null(),
                    std::ptr::null(),
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut output,
                )
            }
        };
        if success == 0 {
            let code = unsafe { GetLastError() };
            input.zeroize();
            entropy.zeroize();
            return Err(format!("Windows 用户加密服务失败（错误代码 {code}）"));
        }
        let result = if output.cbData == 0 {
            Vec::new()
        } else {
            unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec() }
        };
        unsafe {
            LocalFree(output.pbData.cast());
        }
        input.zeroize();
        entropy.zeroize();
        Ok(result)
    }

    pub fn protect(data: &[u8]) -> AppResult<Vec<u8>> {
        transform(data, true)
    }

    pub fn unprotect(data: &[u8]) -> AppResult<Vec<u8>> {
        transform(data, false)
    }
}

pub fn validate_base_url(kind: &str, base_url: &str) -> AppResult<Url> {
    if !["ollama", "openai"].contains(&kind) {
        return Err("服务类型无效".into());
    }
    let url = Url::parse(base_url).map_err(|_| "服务地址无效")?;
    let local = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    if !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || !(url.scheme() == "https" || (url.scheme() == "http" && local))
    {
        return Err(
            "云端地址必须使用 HTTPS；本机可使用 HTTP。地址不能包含密码、查询参数或片段".into(),
        );
    }
    Ok(url)
}

pub fn validate_provider(p: &Provider) -> AppResult<Url> {
    if p.id.is_empty()
        || p.id.len() > 128
        || p.name.trim().is_empty()
        || p.name.len() > 200
        || p.model.trim().is_empty()
        || p.model.len() > 200
    {
        return Err("请填写连接名称、服务类型和模型 ID".into());
    }
    validate_base_url(&p.kind, &p.base_url)
}

fn raw_entry(p: &Provider) -> keyring::Result<keyring::Entry> {
    keyring::Entry::new("com.frame-studio.desktop.models", &p.id)
}
fn entry(p: &Provider) -> AppResult<keyring::Entry> {
    raw_entry(p).map_err(|_| "无法访问系统凭据库".into())
}
pub fn save_key(p: &Provider, secret: &str, store: &Store) -> AppResult<()> {
    if secret.len() > 4096 || secret.trim().is_empty() || secret.contains(['\r', '\n']) {
        return Err("API Key 无效".into());
    }
    let keyring_result = raw_entry(p).and_then(|credential| credential.set_password(secret.trim()));
    #[cfg(windows)]
    {
        let protected_result = windows_secret::protect(secret.trim().as_bytes())
            .and_then(|ciphertext| store.save_protected_secret(&p.id, &ciphertext));
        match (keyring_result, protected_result) {
            (Ok(()), Ok(())) | (Err(_), Ok(())) => Ok(()),
            (Ok(()), Err(_)) => {
                store.remove_protected_secret(&p.id)?;
                Ok(())
            }
            (Err(keyring_error), Err(protected_error)) => Err(format!(
                "无法安全保存 API Key。Windows 凭据管理器：{keyring_error}；Windows 用户加密存储：{protected_error}"
            )),
        }
    }
    #[cfg(not(windows))]
    {
        let _ = store;
        keyring_result.map_err(|error| format!("系统凭据库保存失败：{error}"))
    }
}
pub fn delete_key(p: &Provider, store: &Store) -> AppResult<()> {
    let keyring_result = raw_entry(p).and_then(|credential| credential.delete_credential());
    store.remove_protected_secret(&p.id)?;
    match keyring_result {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(error) => Err(format!("系统凭据库删除失败：{error}")),
    }
}
fn get_key(p: &Provider, store: &Store) -> AppResult<Option<String>> {
    if !p.has_key {
        return Ok(None);
    }
    #[cfg(windows)]
    if let Some(ciphertext) = store.protected_secret(&p.id)? {
        let mut plaintext = windows_secret::unprotect(&ciphertext)?;
        let key = std::str::from_utf8(&plaintext)
            .map_err(|_| "本机加密的 API Key 数据无效，请重新保存密钥")?
            .to_owned();
        plaintext.zeroize();
        return Ok(Some(key));
    }
    let _ = store;
    entry(p)?
        .get_password()
        .map(Some)
        .map_err(|error| format!("无法读取 API Key，请重新保存密钥：{error}"))
}
fn client(timeout: u64) -> AppResult<Client> {
    Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(timeout))
        .build()
        .map_err(|_| "无法创建模型连接".into())
}
fn endpoint(p: &Provider, suffix: &str) -> String {
    format!("{}/{}", p.base_url.trim_end_matches('/'), suffix)
}
pub fn key_for(p: &Provider, store: &Store) -> AppResult<Option<String>> {
    get_key(p, store)
}

async fn response_json(mut response: reqwest::Response) -> AppResult<Value> {
    if !response.status().is_success() {
        let status = response.status().as_u16();
        return Err(match status {
            401 | 403 => "认证失败，请检查 API Key 与模型权限".into(),
            429 => "服务限流或额度不足，请稍后手动重试".into(),
            300..=399 => "服务发生重定向，请填写最终 API 地址".into(),
            _ => format!("模型服务返回 HTTP {status}，请检查服务地址与模型配置"),
        });
    }
    let mut data = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "响应中断，结果未知；请核实服务端后再重试")?
    {
        if data.len() + chunk.len() > 1_000_000 {
            return Err("模型服务响应超过 1 MB 限制".into());
        }
        data.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&data).map_err(|_| "服务返回的内容不是有效 JSON".into())
}
fn parse_models(kind: &str, data: &Value) -> AppResult<Vec<String>> {
    let models = if kind == "ollama" {
        data["models"].as_array().map(|items| {
            items
                .iter()
                .filter_map(|model| model["name"].as_str())
                .collect::<Vec<_>>()
        })
    } else {
        data["data"].as_array().map(|items| {
            items
                .iter()
                .filter_map(|model| model["id"].as_str())
                .collect::<Vec<_>>()
        })
    }
    .ok_or("服务响应不符合模型列表协议；请检查 API 根地址")?;
    let mut unique = std::collections::HashSet::new();
    let models = models
        .into_iter()
        .filter(|model| !model.trim().is_empty() && model.len() <= 200 && unique.insert(*model))
        .take(500)
        .map(str::to_owned)
        .collect::<Vec<_>>();
    if models.is_empty() {
        return Err("服务没有返回可用模型；请检查账号权限或手动填写模型 ID".into());
    }
    Ok(models)
}

pub async fn list_models(
    kind: &str,
    base_url: &str,
    api_key: Option<String>,
) -> AppResult<Vec<String>> {
    validate_base_url(kind, base_url)?;
    if api_key
        .as_ref()
        .is_some_and(|key| key.len() > 4096 || key.trim().is_empty() || key.contains(['\r', '\n']))
    {
        return Err("API Key 无效".into());
    }
    let suffix = if kind == "ollama" { "tags" } else { "models" };
    let mut request = client(15)?.get(format!("{}/{}", base_url.trim_end_matches('/'), suffix));
    if let Some(key) = api_key {
        request = request.bearer_auth(key.trim());
    }
    let data = response_json(
        request
            .send()
            .await
            .map_err(|_| "无法连接服务，请检查地址、服务是否启动和网络")?,
    )
    .await?;
    parse_models(kind, &data)
}

pub async fn test(p: &Provider, store: &Store) -> AppResult<String> {
    validate_provider(p)?;
    let models = list_models(&p.kind, &p.base_url, get_key(p, store)?).await?;
    let found = models
        .iter()
        .any(|m| m == &p.model || (p.kind == "ollama" && m == &format!("{}:latest", p.model)));
    Ok(if found {
        "连接正常，已找到配置的模型。此检查未发起生成请求。".into()
    } else {
        "服务可连接，但列表未包含该模型；请核对模型 ID 或服务商文档。".into()
    })
}

pub fn system_prompt(node: &WorkflowNode) -> String {
    let schema = match node.kind {
        NodeKind::Story => {
            r#"{"title":"故事标题","logline":"一句话梗概","content":"完整故事脚本，包含起承转合和结尾","characters":["角色名称与外观设定"]}"#
        }
        NodeKind::Storyboard => {
            r#"{"shots":[{"id":"shot-01","title":"镜头标题","description":"场景与人物动作","duration":5,"characters":["角色名称"],"dialogue":"台词，可为空","camera":"景别与运镜","imagePrompt":"用于生成该镜头首帧的提示词","videoPrompt":"动作、运镜与时间变化的提示词"}]}"#
        }
        NodeKind::Prompt => r#"{"text":"优化后的正面提示词","negativePrompt":"负面提示词"}"#,
        NodeKind::Brief
        | NodeKind::Character
        | NodeKind::Style
        | NodeKind::ImageGen
        | NodeKind::VideoGen
        | NodeKind::AudioGen
        | NodeKind::Director3d
        | NodeKind::Group => "{}",
    };
    format!("你是专业的短视频创作助手。只输出一个 JSON 对象，不要 Markdown 代码围栏。使用中文。严格遵循此结构：{schema}\n目标总时长 {} 秒。如生成分镜，必须恰好 {} 个镜头，镜头 ID 不重复，时长总和等于目标时长。\n用户定义的任务要求：{}",node.config.duration,node.config.shot_count,node.config.instructions)
}
pub async fn generate(
    p: &Provider,
    node: &WorkflowNode,
    input: &Value,
    store: &Store,
) -> AppResult<Value> {
    validate_provider(p)?;
    let messages = json!([{"role":"system","content":system_prompt(node)},{"role":"user","content":serde_json::to_string(input).map_err(|_|"输入无法序列化")?}]);
    let (suffix, body) = if p.kind == "ollama" {
        (
            "chat",
            json!({"model":p.model,"messages":messages,"stream":false,"format":"json","options":{"temperature":node.config.temperature}}),
        )
    } else {
        (
            "chat/completions",
            json!({"model":p.model,"messages":messages,"stream":false,"temperature":node.config.temperature}),
        )
    };
    let mut request = client(180)?.post(endpoint(p, suffix)).json(&body);
    if let Some(key) = get_key(p, store)? {
        request = request.bearer_auth(key);
    }
    let data = response_json(
        request
            .send()
            .await
            .map_err(|_| "连接中断或超时，提交结果未知；请核实服务端后手动重试")?,
    )
    .await?;
    let content = if p.kind == "ollama" {
        data["message"]["content"].as_str()
    } else {
        data["choices"][0]["message"]["content"].as_str()
    }
    .ok_or("服务未返回文本结果，请确认模型支持当前聊天协议")?;
    let trimmed = content.trim();
    let clean = trimmed
        .strip_prefix("```json")
        .or_else(|| trimmed.strip_prefix("```"))
        .and_then(|s| s.trim().strip_suffix("```"))
        .unwrap_or(trimmed)
        .trim();
    let value: Value = serde_json::from_str(clean)
        .map_err(|_| "模型未返回有效 JSON。请调整模型或任务要求后重跑；未自动重试")?;
    validate_output(&node.kind, &value)?;
    if node.kind == NodeKind::Storyboard {
        let shots = value["shots"].as_array().ok_or("分镜结构无效")?;
        let total: f64 = shots.iter().filter_map(|s| s["duration"].as_f64()).sum();
        if shots.len() != node.config.shot_count as usize
            || (total - f64::from(node.config.duration)).abs() > 0.5
        {
            return Err("分镜数量或总时长不符合配置，请调整任务要求后重跑；未自动重试".into());
        }
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::parse_models;
    use serde_json::json;

    #[test]
    fn parses_openai_compatible_model_ids_and_removes_duplicates() {
        let data = json!({
            "data": [
                {"id": "model-a"},
                {"id": "model-b"},
                {"id": "model-a"},
                {"id": " "},
                {"name": "missing-id"}
            ]
        });
        assert_eq!(
            parse_models("openai", &data).unwrap(),
            ["model-a", "model-b"]
        );
    }

    #[test]
    fn parses_ollama_model_names() {
        let data = json!({"models": [{"name": "llama3:latest"}, {"name": "qwen2.5"}]});
        assert_eq!(
            parse_models("ollama", &data).unwrap(),
            ["llama3:latest", "qwen2.5"]
        );
    }

    #[test]
    fn rejects_empty_or_malformed_model_catalogs() {
        assert!(parse_models("openai", &json!({"data": []})).is_err());
        assert!(parse_models("openai", &json!({"models": []})).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn windows_user_protection_round_trips_api_keys() {
        let key = b"sample-api-key-for-dpapi-test";
        let protected = super::windows_secret::protect(key).unwrap();
        assert_ne!(protected, key);
        assert_eq!(super::windows_secret::unprotect(&protected).unwrap(), key);
    }
}

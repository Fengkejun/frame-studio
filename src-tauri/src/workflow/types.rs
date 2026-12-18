use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet, VecDeque};

pub type AppResult<T> = Result<T, String>;

pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
pub fn uid() -> String {
    uuid::Uuid::new_v4().to_string()
}

#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum NodeKind {
    Brief,
    Story,
    Storyboard,
    Prompt,
    Character,
    Style,
    ImageGen,
    VideoGen,
    AudioGen,
    Director3d,
    Group,
}

#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum PortDataType {
    Text,
    Story,
    Storyboard,
    Character,
    Image,
    Video,
    Audio,
    Style,
    Pose3d,
    Any,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PortSpec {
    pub id: &'static str,
    pub data_type: PortDataType,
    pub max_connections: usize,
}

pub fn input_ports(kind: NodeKind) -> &'static [PortSpec] {
    match kind {
        NodeKind::Brief | NodeKind::Style => &[],
        NodeKind::Story => &[
            PortSpec {
                id: "text_in",
                data_type: PortDataType::Text,
                max_connections: 1,
            },
            PortSpec {
                id: "char_refs",
                data_type: PortDataType::Character,
                max_connections: 8,
            },
            PortSpec {
                id: "style_in",
                data_type: PortDataType::Style,
                max_connections: 4,
            },
        ],
        NodeKind::Storyboard => &[
            PortSpec {
                id: "story_in",
                data_type: PortDataType::Story,
                max_connections: 1,
            },
            PortSpec {
                id: "char_refs",
                data_type: PortDataType::Character,
                max_connections: 8,
            },
            PortSpec {
                id: "style_in",
                data_type: PortDataType::Style,
                max_connections: 4,
            },
        ],
        NodeKind::Prompt => &[
            PortSpec {
                id: "text_in",
                data_type: PortDataType::Text,
                max_connections: 1,
            },
            PortSpec {
                id: "story_in",
                data_type: PortDataType::Story,
                max_connections: 1,
            },
            PortSpec {
                id: "storyboard_in",
                data_type: PortDataType::Storyboard,
                max_connections: 1,
            },
            PortSpec {
                id: "char_refs",
                data_type: PortDataType::Character,
                max_connections: 8,
            },
            PortSpec {
                id: "style_in",
                data_type: PortDataType::Style,
                max_connections: 4,
            },
        ],
        NodeKind::Character => &[
            PortSpec {
                id: "text_in",
                data_type: PortDataType::Text,
                max_connections: 1,
            },
            PortSpec {
                id: "image_in",
                data_type: PortDataType::Image,
                max_connections: 4,
            },
        ],
        NodeKind::ImageGen => &[
            PortSpec {
                id: "text_in",
                data_type: PortDataType::Text,
                max_connections: 1,
            },
            PortSpec {
                id: "char_refs",
                data_type: PortDataType::Character,
                max_connections: 8,
            },
            PortSpec {
                id: "image_refs",
                data_type: PortDataType::Image,
                max_connections: 8,
            },
            PortSpec {
                id: "style_in",
                data_type: PortDataType::Style,
                max_connections: 4,
            },
            PortSpec {
                id: "pose3d_in",
                data_type: PortDataType::Pose3d,
                max_connections: 1,
            },
        ],
        NodeKind::VideoGen => &[
            PortSpec {
                id: "text_in",
                data_type: PortDataType::Text,
                max_connections: 1,
            },
            PortSpec {
                id: "start_frame",
                data_type: PortDataType::Image,
                max_connections: 1,
            },
            PortSpec {
                id: "end_frame",
                data_type: PortDataType::Image,
                max_connections: 1,
            },
            PortSpec {
                id: "char_refs",
                data_type: PortDataType::Character,
                max_connections: 8,
            },
            PortSpec {
                id: "image_refs",
                data_type: PortDataType::Image,
                max_connections: 8,
            },
            PortSpec {
                id: "video_in",
                data_type: PortDataType::Video,
                max_connections: 1,
            },
            PortSpec {
                id: "audio_in",
                data_type: PortDataType::Audio,
                max_connections: 1,
            },
            PortSpec {
                id: "style_in",
                data_type: PortDataType::Style,
                max_connections: 4,
            },
            PortSpec {
                id: "pose3d_in",
                data_type: PortDataType::Pose3d,
                max_connections: 1,
            },
        ],
        NodeKind::AudioGen => &[
            PortSpec {
                id: "text_in",
                data_type: PortDataType::Text,
                max_connections: 1,
            },
            PortSpec {
                id: "char_refs",
                data_type: PortDataType::Character,
                max_connections: 4,
            },
            PortSpec {
                id: "audio_in",
                data_type: PortDataType::Audio,
                max_connections: 1,
            },
        ],
        NodeKind::Director3d => &[
            PortSpec {
                id: "image_in",
                data_type: PortDataType::Image,
                max_connections: 4,
            },
            PortSpec {
                id: "char_refs",
                data_type: PortDataType::Character,
                max_connections: 8,
            },
        ],
        NodeKind::Group => &[PortSpec {
            id: "any_in",
            data_type: PortDataType::Any,
            max_connections: 8,
        }],
    }
}

pub fn output_ports(kind: NodeKind) -> &'static [PortSpec] {
    match kind {
        NodeKind::Brief | NodeKind::Prompt => &[PortSpec {
            id: "text_out",
            data_type: PortDataType::Text,
            max_connections: 32,
        }],
        NodeKind::Story => &[
            PortSpec {
                id: "story_out",
                data_type: PortDataType::Story,
                max_connections: 32,
            },
            PortSpec {
                id: "text_out",
                data_type: PortDataType::Text,
                max_connections: 32,
            },
        ],
        NodeKind::Storyboard => &[PortSpec {
            id: "storyboard_out",
            data_type: PortDataType::Storyboard,
            max_connections: 32,
        }],
        NodeKind::Character => &[
            PortSpec {
                id: "char_out",
                data_type: PortDataType::Character,
                max_connections: 32,
            },
            PortSpec {
                id: "image_out",
                data_type: PortDataType::Image,
                max_connections: 32,
            },
            PortSpec {
                id: "audio_out",
                data_type: PortDataType::Audio,
                max_connections: 32,
            },
        ],
        NodeKind::Style => &[PortSpec {
            id: "style_out",
            data_type: PortDataType::Style,
            max_connections: 32,
        }],
        NodeKind::ImageGen => &[PortSpec {
            id: "image_out",
            data_type: PortDataType::Image,
            max_connections: 32,
        }],
        NodeKind::VideoGen => &[PortSpec {
            id: "video_out",
            data_type: PortDataType::Video,
            max_connections: 32,
        }],
        NodeKind::AudioGen => &[PortSpec {
            id: "audio_out",
            data_type: PortDataType::Audio,
            max_connections: 32,
        }],
        NodeKind::Director3d => &[
            PortSpec {
                id: "pose3d_out",
                data_type: PortDataType::Pose3d,
                max_connections: 32,
            },
            PortSpec {
                id: "image_out",
                data_type: PortDataType::Image,
                max_connections: 32,
            },
            PortSpec {
                id: "video_out",
                data_type: PortDataType::Video,
                max_connections: 32,
            },
        ],
        NodeKind::Group => &[PortSpec {
            id: "any_out",
            data_type: PortDataType::Any,
            max_connections: 32,
        }],
    }
}

fn default_temperature() -> f64 {
    0.7
}
fn default_shot_count() -> u32 {
    3
}
fn default_duration() -> u32 {
    15
}
fn default_extra() -> Value {
    Value::Object(Default::default())
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NodeConfig {
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub provider_id: String,
    #[serde(default)]
    pub instructions: String,
    #[serde(default = "default_temperature")]
    pub temperature: f64,
    #[serde(default = "default_shot_count")]
    pub shot_count: u32,
    #[serde(default = "default_duration")]
    pub duration: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub character_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub character_state_id: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skill_ids: Vec<String>,
    #[serde(default = "default_extra")]
    pub extra: Value,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Position {
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Artifact {
    pub id: String,
    pub kind: NodeKind,
    pub value: Value,
    pub created_at: u64,
    pub source: String,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkflowNode {
    pub id: String,
    pub kind: NodeKind,
    pub label: String,
    pub position: Position,
    pub config: NodeConfig,
    pub output: Option<Artifact>,
    pub stale: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkflowEdge {
    pub id: String,
    pub source: String,
    pub target: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_handle: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_handle: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_type: Option<PortDataType>,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Viewport {
    pub x: f64,
    pub y: f64,
    pub zoom: f64,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Workflow {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub nodes: Vec<WorkflowNode>,
    pub edges: Vec<WorkflowEdge>,
    pub viewport: Viewport,
    pub updated_at: u64,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Provider {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub base_url: String,
    pub model: String,
    pub has_key: bool,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeRun {
    pub node_id: String,
    pub status: String,
    pub message: String,
    pub output: Option<Artifact>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunRecord {
    pub id: String,
    pub workflow_id: String,
    pub started_at: u64,
    pub finished_at: Option<u64>,
    pub status: String,
    pub snapshot: Workflow,
    pub providers: Vec<Provider>,
    pub nodes: Vec<NodeRun>,
}

fn port_types_compatible(source: PortDataType, target: PortDataType) -> bool {
    source == target || source == PortDataType::Any || target == PortDataType::Any
}

/// Resolves an edge's source and target port specs, including legacy v1 edges with empty/"output"/"input" handles.
pub fn resolve_edge_ports(
    source_kind: NodeKind,
    target_kind: NodeKind,
    source_handle: Option<&str>,
    target_handle: Option<&str>,
) -> AppResult<(PortSpec, PortSpec)> {
    let outs = output_ports(source_kind);
    let ins = input_ports(target_kind);

    let is_legacy_out = matches!(source_handle, None | Some("") | Some("output"));
    let is_legacy_in = matches!(target_handle, None | Some("") | Some("input"));

    let out_port = if is_legacy_out {
        outs.first()
            .copied()
            .ok_or_else(|| "起点节点没有可用输出端口".to_string())?
    } else {
        let handle = source_handle.unwrap_or_default();
        outs.iter()
            .copied()
            .find(|p| p.id == handle)
            .ok_or_else(|| format!("输出端口「{handle}」不存在"))?
    };

    let in_port = if is_legacy_in {
        // Legacy v1 compatibility: find first compatible input port matching output data type.
        ins.iter()
            .copied()
            .find(|p| port_types_compatible(out_port.data_type, p.data_type))
            .ok_or_else(|| "端口类型不兼容".to_string())?
    } else {
        let handle = target_handle.unwrap_or_default();
        ins.iter()
            .copied()
            .find(|p| p.id == handle)
            .ok_or_else(|| format!("输入端口「{handle}」不存在"))?
    };

    if !port_types_compatible(out_port.data_type, in_port.data_type) {
        return Err("端口类型不兼容".into());
    }
    Ok((out_port, in_port))
}

/// Saving allows an unfinished graph; execution additionally requires mandatory inputs.
pub fn validate_graph(w: &Workflow, executable: bool) -> AppResult<Vec<String>> {
    if !(w.schema_version == 1 || w.schema_version == 2)
        || w.id.is_empty()
        || w.id.len() > 128
        || w.name.trim().is_empty()
        || w.name.len() > 300
    {
        return Err("工作流版本或名称无效".into());
    }
    if w.nodes.is_empty()
        || w.nodes.len() > 200
        || w.edges.len() > 600
        || serde_json::to_vec(w).map_err(|_| "工作流无法序列化")?.len() > 4_000_000
    {
        return Err("工作流需包含 1–200 个节点、最多 600 条连接，文件不能超过 4 MB".into());
    }
    let nodes: HashMap<_, _> = w.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    if nodes.len() != w.nodes.len() {
        return Err("节点 ID 重复".into());
    }
    for n in &w.nodes {
        if n.id.is_empty()
            || n.id.len() > 128
            || n.label.len() > 200
            || n.config.text.len() > 32_000
            || n.config.instructions.len() > 12_000
            || !(0.0..=2.0).contains(&n.config.temperature)
            || !(1..=24).contains(&n.config.shot_count)
            || !(1..=600).contains(&n.config.duration)
            || !n.position.x.is_finite()
            || !n.position.y.is_finite()
        {
            return Err(format!("节点「{}」参数无效或超过限制", n.label));
        }
        if let Some(a) = &n.output {
            validate_output(&n.kind, &a.value)?;
        }
    }

    let mut in_degree: HashMap<&str, usize> = nodes.keys().map(|&id| (id, 0)).collect();
    let mut edge_ids = HashSet::new();
    let mut port_counts: HashMap<(&str, &str), usize> = HashMap::new();
    let mut exact_links: HashSet<(&str, &str, &str, &str)> = HashSet::new();

    for e in &w.edges {
        let s = nodes.get(e.source.as_str()).ok_or("连线起点不存在")?;
        let t = nodes.get(e.target.as_str()).ok_or("连线终点不存在")?;
        if !edge_ids.insert(&e.id) || e.source == e.target {
            return Err("连线重复或指向自身".into());
        }
        let (out_port, in_port) = resolve_edge_ports(
            s.kind,
            t.kind,
            e.source_handle.as_deref(),
            e.target_handle.as_deref(),
        )?;
        if !exact_links.insert((
            e.source.as_str(),
            out_port.id,
            e.target.as_str(),
            in_port.id,
        )) {
            return Err("同一对端口之间存在重复连线".into());
        }
        let port_key = (e.target.as_str(), in_port.id);
        let count = port_counts.entry(port_key).or_insert(0);
        *count += 1;
        if *count > in_port.max_connections {
            return Err(format!(
                "节点「{}」的端口「{}」最多连接 {} 个上游",
                t.label, in_port.id, in_port.max_connections
            ));
        }
        if let Some(d) = in_degree.get_mut(e.target.as_str()) {
            *d += 1;
        }
    }

    if executable {
        for n in &w.nodes {
            let requires_upstream = matches!(
                n.kind,
                NodeKind::Story | NodeKind::Storyboard | NodeKind::Prompt
            );
            if requires_upstream && in_degree[n.id.as_str()] == 0 {
                return Err(format!("请连接「{}」的输入", n.label));
            }
            if n.kind == NodeKind::Brief && n.config.text.trim().is_empty() {
                return Err("请填写创作需求".into());
            }
        }
    }

    let mut queue: VecDeque<&str> = w
        .nodes
        .iter()
        .filter(|n| in_degree[n.id.as_str()] == 0)
        .map(|n| n.id.as_str())
        .collect();
    let mut order = vec![];
    while let Some(id) = queue.pop_front() {
        order.push(id.to_string());
        for e in w.edges.iter().filter(|e| e.source == id) {
            let d = in_degree
                .get_mut(e.target.as_str())
                .ok_or("连线终点不存在")?;
            *d -= 1;
            if *d == 0 {
                queue.push_back(&e.target);
            }
        }
    }
    if order.len() != w.nodes.len() {
        return Err("工作流中存在循环，请断开循环连线".into());
    }
    Ok(order)
}

fn required_text(v: &Value, key: &str) -> bool {
    v.get(key)
        .and_then(Value::as_str)
        .is_some_and(|s| !s.trim().is_empty())
}

fn valid_asset_list(v: &Value) -> bool {
    v.get("assetIds")
        .and_then(Value::as_array)
        .is_some_and(|arr| {
            arr.iter().all(|item| {
                item.as_str()
                    .is_some_and(|s| !s.trim().is_empty() && s.len() <= 128)
            })
        })
}

pub fn validate_output(kind: &NodeKind, value: &Value) -> AppResult<()> {
    if serde_json::to_vec(value).map_err(|_| "输出无法解析")?.len() > 250_000 {
        return Err("模型输出过大".into());
    }
    let valid = match kind {
        NodeKind::Brief => required_text(value, "text"),
        NodeKind::Story => {
            required_text(value, "title")
                && required_text(value, "content")
                && required_text(value, "logline")
                && value["characters"]
                    .as_array()
                    .is_some_and(|a| a.iter().all(Value::is_string))
        }
        NodeKind::Prompt => required_text(value, "text") && value["negativePrompt"].is_string(),
        NodeKind::Storyboard => value["shots"].as_array().is_some_and(|shots| {
            let mut ids = HashSet::new();
            !shots.is_empty()
                && shots.len() <= 24
                && shots.iter().all(|s| {
                    [
                        "id",
                        "title",
                        "description",
                        "camera",
                        "imagePrompt",
                        "videoPrompt",
                    ]
                    .iter()
                    .all(|key| required_text(s, key))
                        && s["duration"]
                            .as_f64()
                            .is_some_and(|d| d > 0.0 && d <= 600.0)
                        && s["dialogue"].is_string()
                        && s["characters"]
                            .as_array()
                            .is_some_and(|a| a.iter().all(Value::is_string))
                        && ids.insert(s["id"].as_str().unwrap_or_default())
                })
        }),
        NodeKind::Character => required_text(value, "characterId"),
        NodeKind::Style => value.is_object(),
        NodeKind::ImageGen | NodeKind::VideoGen | NodeKind::AudioGen | NodeKind::Director3d => {
            valid_asset_list(value)
        }
        NodeKind::Group => value.is_object(),
    };
    if valid {
        Ok(())
    } else {
        Err("输出不符合节点结构，请检查必填字段、镜头 ID 和时长；可手动修正后继续".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn make_node(id: &str, kind: NodeKind) -> WorkflowNode {
        WorkflowNode {
            id: id.into(),
            kind,
            label: id.into(),
            position: Position { x: 0.0, y: 0.0 },
            config: NodeConfig {
                text: if kind == NodeKind::Brief {
                    "雨夜追逐".into()
                } else {
                    String::new()
                },
                provider_id: String::new(),
                instructions: String::new(),
                temperature: 0.7,
                shot_count: 3,
                duration: 15,
                template_id: None,
                character_id: None,
                character_state_id: None,
                skill_ids: vec![],
                extra: json!({}),
            },
            output: None,
            stale: false,
            parent_id: None,
        }
    }

    #[test]
    fn validates_legacy_v1_workflow_without_handles() {
        let wf = Workflow {
            schema_version: 1,
            id: "w1".into(),
            name: "测试故事".into(),
            nodes: vec![
                make_node("brief", NodeKind::Brief),
                make_node("story", NodeKind::Story),
                make_node("sb", NodeKind::Storyboard),
            ],
            edges: vec![
                WorkflowEdge {
                    id: "e1".into(),
                    source: "brief".into(),
                    target: "story".into(),
                    source_handle: None,
                    target_handle: None,
                    data_type: None,
                },
                WorkflowEdge {
                    id: "e2".into(),
                    source: "story".into(),
                    target: "sb".into(),
                    source_handle: Some("output".into()),
                    target_handle: Some("input".into()),
                    data_type: None,
                },
            ],
            viewport: Viewport {
                x: 0.0,
                y: 0.0,
                zoom: 1.0,
            },
            updated_at: 1,
        };
        let order = validate_graph(&wf, true).unwrap();
        assert_eq!(order, vec!["brief", "story", "sb"]);
    }

    #[test]
    fn supports_multi_character_and_style_inputs_into_image_gen() {
        let wf = Workflow {
            schema_version: 2,
            id: "w2".into(),
            name: "多角色动漫分镜".into(),
            nodes: vec![
                make_node("prompt", NodeKind::Prompt),
                make_node("char1", NodeKind::Character),
                make_node("char2", NodeKind::Character),
                make_node("style1", NodeKind::Style),
                make_node("img", NodeKind::ImageGen),
            ],
            edges: vec![
                WorkflowEdge {
                    id: "e1".into(),
                    source: "prompt".into(),
                    target: "img".into(),
                    source_handle: Some("text_out".into()),
                    target_handle: Some("text_in".into()),
                    data_type: Some(PortDataType::Text),
                },
                WorkflowEdge {
                    id: "e2".into(),
                    source: "char1".into(),
                    target: "img".into(),
                    source_handle: Some("char_out".into()),
                    target_handle: Some("char_refs".into()),
                    data_type: Some(PortDataType::Character),
                },
                WorkflowEdge {
                    id: "e3".into(),
                    source: "char2".into(),
                    target: "img".into(),
                    source_handle: Some("char_out".into()),
                    target_handle: Some("char_refs".into()),
                    data_type: Some(PortDataType::Character),
                },
                WorkflowEdge {
                    id: "e4".into(),
                    source: "style1".into(),
                    target: "img".into(),
                    source_handle: Some("style_out".into()),
                    target_handle: Some("style_in".into()),
                    data_type: Some(PortDataType::Style),
                },
            ],
            viewport: Viewport {
                x: 0.0,
                y: 0.0,
                zoom: 1.0,
            },
            updated_at: 1,
        };
        assert!(validate_graph(&wf, false).is_ok());
    }

    #[test]
    fn rejects_incompatible_port_types_and_cycles() {
        let bad_type = Workflow {
            schema_version: 2,
            id: "w-bad".into(),
            name: "类型错误".into(),
            nodes: vec![
                make_node("audio", NodeKind::AudioGen),
                make_node("img", NodeKind::ImageGen),
            ],
            edges: vec![WorkflowEdge {
                id: "e1".into(),
                source: "audio".into(),
                target: "img".into(),
                source_handle: Some("audio_out".into()),
                target_handle: Some("image_refs".into()),
                data_type: Some(PortDataType::Audio),
            }],
            viewport: Viewport {
                x: 0.0,
                y: 0.0,
                zoom: 1.0,
            },
            updated_at: 1,
        };
        assert!(validate_graph(&bad_type, false).is_err());

        let cyclic = Workflow {
            schema_version: 2,
            id: "w-cycle".into(),
            name: "环路错误".into(),
            nodes: vec![
                make_node("p1", NodeKind::Prompt),
                make_node("p2", NodeKind::Prompt),
            ],
            edges: vec![
                WorkflowEdge {
                    id: "e1".into(),
                    source: "p1".into(),
                    target: "p2".into(),
                    source_handle: Some("text_out".into()),
                    target_handle: Some("text_in".into()),
                    data_type: Some(PortDataType::Text),
                },
                WorkflowEdge {
                    id: "e2".into(),
                    source: "p2".into(),
                    target: "p1".into(),
                    source_handle: Some("text_out".into()),
                    target_handle: Some("text_in".into()),
                    data_type: Some(PortDataType::Text),
                },
            ],
            viewport: Viewport {
                x: 0.0,
                y: 0.0,
                zoom: 1.0,
            },
            updated_at: 1,
        };
        assert!(validate_graph(&cyclic, false).is_err());
    }
}

use serde::Serialize;
use std::process::Command;

use super::AppResult;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GpuInfo {
    pub name: String,
    pub vendor: String,
    pub vram_gb: Option<f64>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceInfo {
    pub os: String,
    pub cpu: String,
    pub memory_gb: Option<f64>,
    pub gpus: Vec<GpuInfo>,
    pub notes: Vec<String>,
}

fn run_powershell(script: &str) -> Option<String> {
    let output = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            script,
        ])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

pub fn scan() -> AppResult<DeviceInfo> {
    if !cfg!(target_os = "windows") {
        return Ok(DeviceInfo {
            os: std::env::consts::OS.into(),
            cpu: "未自动读取".into(),
            memory_gb: None,
            gpus: vec![],
            notes: vec!["当前设备扫描首版仅支持 Windows；可手动填写显卡与显存后查看推荐。".into()],
        });
    }
    let script = "$ErrorActionPreference='Stop'; $cpu=(Get-CimInstance Win32_Processor | Select-Object -First 1 -ExpandProperty Name); $mem=(Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory; $gpus=@(Get-CimInstance Win32_VideoController | ForEach-Object { @{ name=$_.Name; memoryBytes=$_.AdapterRAM } }); @{ cpu=$cpu; memoryBytes=$mem; gpus=$gpus } | ConvertTo-Json -Depth 4 -Compress";
    let raw = run_powershell(script).ok_or("无法读取 Windows 设备信息")?;
    let value: serde_json::Value =
        serde_json::from_str(&raw).map_err(|_| "Windows 设备信息格式无效")?;
    let memory_gb = value
        .get("memoryBytes")
        .and_then(serde_json::Value::as_f64)
        .map(|n| n / 1_073_741_824.0);
    let mut gpus: Vec<GpuInfo> = value
        .get("gpus")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|gpu| {
            let name = gpu.get("name")?.as_str()?.trim().to_owned();
            if name.is_empty() {
                return None;
            }
            let vendor = if name.to_ascii_lowercase().contains("nvidia") {
                "NVIDIA"
            } else if name.to_ascii_lowercase().contains("amd")
                || name.to_ascii_lowercase().contains("radeon")
            {
                "AMD"
            } else if name.to_ascii_lowercase().contains("intel") {
                "Intel"
            } else {
                "Unknown"
            };
            let vram_gb = gpu
                .get("memoryBytes")
                .and_then(serde_json::Value::as_f64)
                .filter(|n| *n > 0.0)
                .map(|n| n / 1_073_741_824.0);
            Some(GpuInfo {
                name,
                vendor: vendor.into(),
                vram_gb,
            })
        })
        .collect();
    if let Some(raw) = Command::new("nvidia-smi")
        .args([
            "--query-gpu=name,memory.total",
            "--format=csv,noheader,nounits",
        ])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
    {
        for (index, line) in raw.lines().enumerate() {
            let mut fields = line.splitn(2, ',');
            if let (Some(name), Some(mib)) = (fields.next(), fields.next()) {
                if let Ok(mib) = mib.trim().parse::<f64>() {
                    let exact = GpuInfo {
                        name: name.trim().to_owned(),
                        vendor: "NVIDIA".into(),
                        vram_gb: Some(mib / 1024.0),
                    };
                    if let Some(gpu) = gpus
                        .iter_mut()
                        .filter(|gpu| gpu.vendor == "NVIDIA")
                        .nth(index)
                    {
                        *gpu = exact;
                    } else {
                        gpus.push(exact);
                    }
                }
            }
        }
    }
    let mut notes = Vec::new();
    if gpus
        .iter()
        .any(|gpu| gpu.vendor == "NVIDIA" && gpu.vram_gb.is_none())
    {
        notes.push(
            "显卡驱动未提供显存数据；安装 NVIDIA 驱动或手动填写显存以获得更准确建议。".into(),
        );
    }
    if gpus.iter().any(|gpu| gpu.vendor != "NVIDIA") {
        notes.push(
            "非 NVIDIA 显卡的显存读数可能受 Windows 接口限制，请核对显卡厂商控制面板中的专用显存。"
                .into(),
        );
    }
    if gpus.is_empty() {
        notes.push("未检测到独立显卡；视频模型可能无法运行或速度很慢。".into());
    }
    Ok(DeviceInfo {
        os: "Windows".into(),
        cpu: value
            .get("cpu")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("未知处理器")
            .to_owned(),
        memory_gb,
        gpus,
        notes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_response_uses_camel_case_and_optional_memory() {
        let info = DeviceInfo {
            os: "Windows".into(),
            cpu: "CPU".into(),
            memory_gb: None,
            gpus: vec![GpuInfo {
                name: "GPU".into(),
                vendor: "NVIDIA".into(),
                vram_gb: Some(8.0),
            }],
            notes: vec![],
        };
        let value = serde_json::to_value(info).unwrap();
        assert_eq!(value["gpus"][0]["vramGb"], 8.0);
        assert!(value["memoryGb"].is_null());
    }
}

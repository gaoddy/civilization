//! 命令行启动与续跑：作为执行管理者的客户端。
//!
//! 提交成功即返回，不等待训练终态；训练由执行管理者继续推进。

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::client;
use crate::model::{BaseMeta, ExperimentGroup, ResumeMode, RunSummary};
use crate::orchestrator::BaseBuildOptions;

/// 续跑接口响应。
#[derive(Debug, Clone, Deserialize)]
pub struct ResumeResponse {
    pub started: bool,
    pub mode: String,
    pub message: String,
    pub run: RunSummary,
}

/// 读取参数 JSON（可含 `run_id`）并提交给执行管理者；提交成功立即返回。
pub async fn run_config(repo_root: PathBuf, config: &Path) -> Result<RunSummary, String> {
    let data = std::fs::read(config)
        .map_err(|error| format!("读取配置失败 {}：{error}", config.display()))?;
    serde_json::from_slice::<serde_json::Value>(&data)
        .map_err(|error| format!("解析配置失败：{error}"))?;
    let endpoint = client::ensure_running(&repo_root)
        .await
        .map_err(|error| error.message().to_string())?;
    let response = client::request(
        &endpoint,
        "POST",
        "/api/runs",
        Some(&data),
        Some("application/json"),
    )
    .await
    .map_err(|error| error.message().to_string())?;
    let summary: RunSummary = response
        .json()
        .map_err(|error| error.message().to_string())?;
    Ok(summary)
}

/// 读取实验组配置 JSON 并提交给执行管理者；提交成功立即返回。
pub async fn experiment_config(
    repo_root: PathBuf,
    config: &Path,
) -> Result<ExperimentGroup, String> {
    let data = std::fs::read(config)
        .map_err(|error| format!("读取配置失败 {}：{error}", config.display()))?;
    serde_json::from_slice::<serde_json::Value>(&data)
        .map_err(|error| format!("解析配置失败：{error}"))?;
    let endpoint = client::ensure_running(&repo_root)
        .await
        .map_err(|error| error.message().to_string())?;
    let response = client::request(
        &endpoint,
        "POST",
        "/api/experiments",
        Some(&data),
        Some("application/json"),
    )
    .await
    .map_err(|error| error.message().to_string())?;
    response.json().map_err(|error| error.message().to_string())
}

/// 本地构建基座（不经执行管理者），阻塞到结束。
pub async fn base_build_local(
    repo_root: PathBuf,
    options: BaseBuildOptions,
) -> Result<BaseMeta, String> {
    let hub = std::sync::Arc::new(crate::Hub::new(
        crate::run_dir::HubPaths::new(repo_root),
        String::new(),
    ));
    crate::orchestrator::base_build(hub, options)
        .await
        .map_err(|error| error.message().to_string())
}

/// 按 run_id 提交续跑；提交成功立即返回。
pub async fn resume_run(
    repo_root: PathBuf,
    run_id: &str,
    mode: Option<ResumeMode>,
) -> Result<ResumeResponse, String> {
    let endpoint = client::ensure_running(&repo_root)
        .await
        .map_err(|error| error.message().to_string())?;
    let body = match mode {
        Some(mode) => serde_json::json!({ "mode": mode.as_str() }).to_string(),
        None => "{}".to_string(),
    };
    let path = format!("/api/runs/{run_id}/resume");
    let response = client::request(
        &endpoint,
        "POST",
        &path,
        Some(body.as_bytes()),
        Some("application/json"),
    )
    .await
    .map_err(|error| error.message().to_string())?;
    response.json().map_err(|error| error.message().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_file(tag: &str, body: &str) -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "train-orchestrator-cli-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("时钟")
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).expect("创建目录");
        let path = dir.join("params.json");
        std::fs::write(&path, body).expect("写配置");
        (dir, path)
    }

    #[tokio::test]
    async fn run_config_reports_missing_and_broken_config() {
        let dir = std::env::temp_dir().join(format!(
            "train-orchestrator-cli-missing-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("时钟")
                .as_nanos()
        ));
        let error = run_config(dir.clone(), &dir.join("absent.json"))
            .await
            .expect_err("缺少配置应报错");
        assert!(error.contains("读取配置失败"), "{error}");

        let (broken_dir, broken) = unique_file("broken", "{");
        let error = run_config(broken_dir.clone(), &broken)
            .await
            .expect_err("坏 JSON 应报错");
        assert!(error.contains("解析配置失败"), "{error}");
        let _ = std::fs::remove_dir_all(broken_dir);
    }
}

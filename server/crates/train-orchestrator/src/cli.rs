//! 命令行启动与续跑：与管理平台走同一套编排（run-meta.json、阶段表与日志）。
//!
//! 不启动 REST，不依赖卡牌接口；以命名 run 启动并等待终态。

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use crate::Hub;
use crate::model::{ResumeMode, RunParams, RunStatus, RunSummary};
use crate::run_dir::{HubPaths, summarize};

/// 读取参数 JSON（可含 `run_id`）并启动一个新 run，等到终态。
pub async fn run_config(repo_root: PathBuf, config: &Path) -> Result<RunSummary, String> {
    let data = std::fs::read(config)
        .map_err(|error| format!("读取配置失败 {}：{error}", config.display()))?;
    let mut value: serde_json::Value =
        serde_json::from_slice(&data).map_err(|error| format!("解析配置失败：{error}"))?;
    let run_id = match value
        .as_object_mut()
        .and_then(|object| object.remove("run_id"))
    {
        None => None,
        Some(serde_json::Value::String(run_id)) => {
            let run_id = run_id.trim().to_string();
            (!run_id.is_empty()).then_some(run_id)
        }
        Some(_) => return Err("配置里的 run_id 必须是字符串".to_string()),
    };
    let params: RunParams =
        serde_json::from_value(value).map_err(|error| format!("训练参数无效：{error}"))?;
    let paths = HubPaths::new(&repo_root);
    let hub = Arc::new(Hub::new(paths, String::new()));
    let summary = crate::orchestrator::start(hub.clone(), run_id, params)
        .await
        .map_err(|error| error.message().to_string())?;
    println!("已启动：{}（分支 {}）", summary.run_id, summary.branch);
    wait_terminal(&hub, &summary).await
}

/// 按 run_id 续跑已有 run，等到终态。
pub async fn resume_run(
    repo_root: PathBuf,
    run_id: &str,
    mode: Option<ResumeMode>,
) -> Result<RunSummary, String> {
    let paths = HubPaths::new(&repo_root);
    let hub = Arc::new(Hub::new(paths, String::new()));
    let (summary, started, used_mode) = crate::orchestrator::resume(hub.clone(), run_id, mode)
        .await
        .map_err(|error| error.message().to_string())?;
    println!(
        "已续跑：{}（模式 {}，{}）",
        summary.run_id,
        used_mode.as_str(),
        if started {
            "已启动进程"
        } else {
            "无待执行阶段"
        }
    );
    if crate::orchestrator::is_terminal(summary.status) && !started {
        return Ok(summary);
    }
    wait_terminal(&hub, &summary).await
}

/// 编排靠本进程的任务推进；必须等到终态再退出，否则只起第一阶段就中断。
async fn wait_terminal(hub: &Hub, summary: &RunSummary) -> Result<RunSummary, String> {
    loop {
        tokio::time::sleep(Duration::from_secs(1)).await;
        let current = summarize(
            &hub.paths,
            &summary.catalog_hash,
            &summary.branch,
            &summary.run_id,
            false,
        );
        match current.status {
            RunStatus::Completed => return Ok(current),
            RunStatus::Failed => return Err(format!("训练失败：{}", summary.run_id)),
            RunStatus::Cancelled => return Err(format!("训练已取消：{}", summary.run_id)),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_config(tag: &str, body: &str) -> (PathBuf, PathBuf) {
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

    /// 命令行入口走同一套命名编排校验：非法 RUN_ID 在启动前被拒绝。
    #[tokio::test]
    async fn run_config_validates_named_run_before_spawning() {
        let (dir, path) = unique_config("named", r#"{"run_id": "bad id"}"#);
        let error = run_config(dir.clone(), &path)
            .await
            .expect_err("非法 RUN_ID 应被拒绝");
        assert!(error.contains("RUN_ID"), "{error}");
        let _ = std::fs::remove_dir_all(dir);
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

        let (broken_dir, broken) = unique_config("broken", "{");
        let error = run_config(broken_dir.clone(), &broken)
            .await
            .expect_err("坏 JSON 应报错");
        assert!(error.contains("解析配置失败"), "{error}");
        let _ = std::fs::remove_dir_all(broken_dir);
    }
}

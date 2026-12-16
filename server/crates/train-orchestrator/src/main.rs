//! `train-orchestrator` 命令行入口：与 `admin-server` 共用同一套训练编排。
//!
//! - `run --config <json>`：按参数启动一个新 run 并等待终态；
//! - `resume --run-id <id>`：按命名 run 续跑并等待终态。

use std::path::PathBuf;
use std::process::ExitCode;

use train_orchestrator::model::ResumeMode;

const USAGE: &str = "用法：
  train-orchestrator run --config <参数 JSON> [--repo-root <仓库根>]
  train-orchestrator resume --run-id <RUN_ID> [--mode restart-stage|continue-stage] [--repo-root <仓库根>]

环境变量：
  ADMIN_REPO_ROOT   仓库根，默认当前目录";

#[tokio::main]
async fn main() -> ExitCode {
    match run(std::env::args().skip(1).collect()).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("train-orchestrator: {message}");
            ExitCode::FAILURE
        }
    }
}

async fn run(args: Vec<String>) -> Result<(), String> {
    let Some(command) = args.first() else {
        return Err(USAGE.to_string());
    };
    match command.as_str() {
        "run" => run_command(&args[1..]).await,
        "resume" => resume_command(&args[1..]).await,
        "--help" | "-h" | "help" => {
            println!("{USAGE}");
            Ok(())
        }
        other => Err(format!("未知子命令：{other}\n{USAGE}")),
    }
}

async fn run_command(args: &[String]) -> Result<(), String> {
    let mut config: Option<PathBuf> = None;
    let mut repo_root = default_repo_root();
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--config" => {
                index += 1;
                config = Some(
                    args.get(index)
                        .ok_or_else(|| "--config 缺少路径".to_string())?
                        .into(),
                );
            }
            "--repo-root" => {
                index += 1;
                repo_root = args
                    .get(index)
                    .ok_or_else(|| "--repo-root 缺少路径".to_string())?
                    .into();
            }
            other => return Err(format!("未知参数：{other}\n{USAGE}")),
        }
        index += 1;
    }
    let config = config.ok_or_else(|| "run 需要 --config <参数 JSON>".to_string())?;
    let summary = train_orchestrator::cli::run_config(repo_root, &config).await?;
    println!("训练完成：{}", summary.run_id);
    Ok(())
}

async fn resume_command(args: &[String]) -> Result<(), String> {
    let mut run_id: Option<String> = None;
    let mut mode: Option<ResumeMode> = None;
    let mut repo_root = default_repo_root();
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--run-id" => {
                index += 1;
                run_id = Some(
                    args.get(index)
                        .ok_or_else(|| "--run-id 缺少取值".to_string())?
                        .clone(),
                );
            }
            "--mode" => {
                index += 1;
                let value = args
                    .get(index)
                    .ok_or_else(|| "--mode 缺少取值".to_string())?;
                mode = Some(ResumeMode::parse(value).ok_or_else(|| {
                    format!("续跑模式只支持 restart-stage 或 continue-stage：{value}")
                })?);
            }
            "--repo-root" => {
                index += 1;
                repo_root = args
                    .get(index)
                    .ok_or_else(|| "--repo-root 缺少路径".to_string())?
                    .into();
            }
            other => return Err(format!("未知参数：{other}\n{USAGE}")),
        }
        index += 1;
    }
    let run_id = run_id.ok_or_else(|| "resume 需要 --run-id <RUN_ID>".to_string())?;
    let summary = train_orchestrator::cli::resume_run(repo_root, &run_id, mode).await?;
    println!("训练完成：{}", summary.run_id);
    Ok(())
}

fn default_repo_root() -> PathBuf {
    if let Ok(value) = std::env::var("ADMIN_REPO_ROOT")
        && !value.trim().is_empty()
    {
        return PathBuf::from(value);
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

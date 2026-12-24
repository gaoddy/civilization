//! `train-orchestrator` 命令行入口：执行管理者本体与它的客户端命令。
//!
//! - `serve`：常驻执行管理者，独占训练编排与训练 REST 接口；
//! - `run --config <json>`：向执行管理者提交新 run，提交后立即返回；
//! - `resume --run-id <id>`：向执行管理者提交续跑，提交后立即返回。

use std::path::PathBuf;
use std::process::ExitCode;

use train_orchestrator::model::ResumeMode;

const USAGE: &str = "用法：
  train-orchestrator serve [--bind 127.0.0.1:8791] [--token <令牌>] [--repo-root <仓库根>]
  train-orchestrator run --config <参数 JSON> [--repo-root <仓库根>]
  train-orchestrator resume --run-id <RUN_ID> [--mode restart-stage|continue-stage] [--repo-root <仓库根>]
  train-orchestrator experiment --config <组配置 JSON> [--repo-root <仓库根>]
  train-orchestrator base-build [--from-run <RUN_ID>] [--no-archive] [--confirm] [--repo-root <仓库根>]

环境变量：
  SUPERVISOR_BIND    serve 的默认监听地址
  ADMIN_TOKEN        serve 的默认访问令牌
  ADMIN_REPO_ROOT    仓库根，默认当前目录";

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
        "serve" => serve_command(&args[1..]).await,
        "run" => run_command(&args[1..]).await,
        "resume" => resume_command(&args[1..]).await,
        "experiment" => experiment_command(&args[1..]).await,
        "base-build" => base_build_command(&args[1..]).await,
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
    println!("已提交：{}", summary.run_id);
    Ok(())
}

async fn serve_command(args: &[String]) -> Result<(), String> {
    let mut bind = std::env::var("SUPERVISOR_BIND")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| train_orchestrator::supervisor::DEFAULT_BIND.to_string());
    let mut explicit_token = std::env::var("ADMIN_TOKEN")
        .ok()
        .filter(|value| !value.trim().is_empty());
    let mut repo_root = default_repo_root();
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--bind" => {
                index += 1;
                bind = args
                    .get(index)
                    .ok_or_else(|| "--bind 缺少地址".to_string())?
                    .clone();
            }
            "--token" => {
                index += 1;
                explicit_token = Some(
                    args.get(index)
                        .ok_or_else(|| "--token 缺少取值".to_string())?
                        .clone(),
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
    train_orchestrator::supervisor::serve(repo_root, bind, explicit_token).await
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
    let response = train_orchestrator::cli::resume_run(repo_root, &run_id, mode).await?;
    println!("{}：{}", response.run.run_id, response.message);
    Ok(())
}

async fn experiment_command(args: &[String]) -> Result<(), String> {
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
    let config = config.ok_or_else(|| "experiment 需要 --config <组配置 JSON>".to_string())?;
    let group = train_orchestrator::cli::experiment_config(repo_root, &config).await?;
    let run_ids: Vec<&str> = group.arms.iter().map(|arm| arm.run_id.as_str()).collect();
    println!("已提交实验组 {}：{}", group.group_id, run_ids.join("、"));
    Ok(())
}

async fn base_build_command(args: &[String]) -> Result<(), String> {
    let mut from_run: Option<String> = None;
    let mut no_archive = false;
    let mut confirm = false;
    let mut repo_root = default_repo_root();
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--from-run" => {
                index += 1;
                from_run = Some(
                    args.get(index)
                        .ok_or_else(|| "--from-run 缺少 run_id".to_string())?
                        .clone(),
                );
            }
            "--no-archive" => no_archive = true,
            "--confirm" => confirm = true,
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
    let options = train_orchestrator::orchestrator::BaseBuildOptions {
        from_run,
        no_archive,
        confirm,
    };
    let meta = train_orchestrator::cli::base_build_local(repo_root, options).await?;
    println!(
        "基座已就绪：{}（{} 个阶段产物）",
        meta.catalog_hash,
        meta.artifacts.len()
    );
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

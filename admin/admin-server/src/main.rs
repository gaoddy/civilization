//! `admin-server` 命令行入口。
//!
//! - `serve`：常驻 REST 服务，默认监听 `127.0.0.1:8790`。
//! - `run --config <json>`：直接启动一次训练，用于脚本与调试。
//!
//! 训练子进程独立会话运行，本进程退出不影响训练。

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use admin_server::model::RunParams;
use admin_server::run_dir::HubPaths;

const USAGE: &str = "用法：
  admin-server serve [--bind 127.0.0.1:8790] [--token <令牌>] [--repo-root <仓库根>]
  admin-server run --config <参数 JSON> [--repo-root <仓库根>]

环境变量：
  ADMIN_BIND        serve 的默认监听地址
  ADMIN_TOKEN       serve 的默认访问令牌
  ADMIN_REPO_ROOT   仓库根，默认当前目录";

#[tokio::main]
async fn main() -> ExitCode {
    match run(std::env::args().skip(1).collect()).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("admin-server: {message}");
            ExitCode::FAILURE
        }
    }
}

async fn run(args: Vec<String>) -> Result<(), String> {
    let Some(command) = args.first() else {
        return Err(USAGE.to_string());
    };
    match command.as_str() {
        "serve" => serve(&args[1..]).await,
        "run" => run_once(&args[1..]).await,
        "--help" | "-h" | "help" => {
            println!("{USAGE}");
            Ok(())
        }
        other => Err(format!("未知子命令：{other}\n{USAGE}")),
    }
}

async fn serve(args: &[String]) -> Result<(), String> {
    let mut bind = std::env::var("ADMIN_BIND")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| "127.0.0.1:8790".to_string());
    let mut explicit_token = std::env::var("ADMIN_TOKEN")
        .ok()
        .filter(|value| !value.trim().is_empty());
    let repo_root = parse_common(args, &mut bind, &mut explicit_token)?;
    let paths = HubPaths::new(&repo_root);
    if !admin_server::repo_looks_valid(&repo_root) {
        return Err(format!(
            "仓库根 {} 下没有 server/ 目录，请用 --repo-root 指定文明战旗仓库",
            repo_root.display()
        ));
    }
    let (ip, port) = admin_server::parse_bind(&bind)?;
    let loopback = admin_server::is_loopback(&ip);
    if !loopback && explicit_token.is_none() {
        return Err(format!(
            "监听非回环地址 {bind} 必须显式提供 --token 或 ADMIN_TOKEN"
        ));
    }
    let token = match explicit_token {
        Some(token) => token,
        None => admin_server::load_or_create_token(&paths)?,
    };
    let _lock = admin_server::acquire_lock(&paths)?;
    let listener = tokio::net::TcpListener::bind((ip, port))
        .await
        .map_err(|error| format!("监听 {bind} 失败：{error}"))?;
    let local = listener
        .local_addr()
        .map_err(|error| format!("读取监听地址失败：{error}"))?;
    admin_server::write_endpoint(&paths, &local.ip().to_string(), local.port(), &token)?;
    println!(
        "admin-server: 监听 http://{}，仓库 {}",
        local,
        repo_root.display()
    );
    let hub = Arc::new(admin_server::Hub::new(paths, token));
    axum::serve(listener, admin_server::api::router(hub))
        .await
        .map_err(|error| format!("服务退出：{error}"))
}

async fn run_once(args: &[String]) -> Result<(), String> {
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
    let data = std::fs::read(&config)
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
    let hub = Arc::new(admin_server::Hub::new(paths, String::new()));
    let summary = admin_server::orchestrator::start(hub.clone(), run_id, params)
        .await
        .map_err(|error| error.message().to_string())?;
    println!("已启动：{}（分支 {}）", summary.run_id, summary.branch);
    // 编排靠本进程的任务推进；`run` 必须等到终态再退出，否则只起第一阶段就中断。
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        let current = admin_server::run_dir::summarize(
            &hub.paths,
            &summary.catalog_hash,
            &summary.branch,
            &summary.run_id,
            false,
        );
        match current.status {
            admin_server::model::RunStatus::Completed => return Ok(()),
            admin_server::model::RunStatus::Failed => {
                return Err(format!("训练失败：{}", summary.run_id));
            }
            admin_server::model::RunStatus::Cancelled => {
                return Err(format!("训练已取消：{}", summary.run_id));
            }
            _ => {}
        }
    }
}

fn parse_common(
    args: &[String],
    bind: &mut String,
    token: &mut Option<String>,
) -> Result<PathBuf, String> {
    let mut repo_root = default_repo_root();
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--bind" => {
                index += 1;
                *bind = args
                    .get(index)
                    .ok_or_else(|| "--bind 缺少地址".to_string())?
                    .clone();
            }
            "--token" => {
                index += 1;
                *token = Some(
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
    if let Ok(value) = std::env::var("ADMIN_REPO_ROOT")
        && !value.trim().is_empty()
        && repo_root == default_repo_root()
    {
        repo_root = PathBuf::from(value);
    }
    Ok(repo_root)
}

fn default_repo_root() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

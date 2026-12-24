//! 集成测试用的 `ai-train` 替身。
//!
//! 只按参数创建阶段产物，不训练；路径含 `slow-run` 时休眠，供停止测试使用。
//! 这是真实测试二进制，不依赖 shell 脚本，也不进入正式训练路径。

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(command) = args.first().cloned() else {
        eprintln!("fake ai-train: 缺少子命令");
        std::process::exit(2);
    };
    let value = |flag: &str| -> Option<String> {
        args.iter()
            .position(|arg| arg == flag)
            .and_then(|index| args.get(index + 1))
            .cloned()
    };
    if args.iter().any(|arg| arg.contains("slow-run")) {
        std::thread::sleep(Duration::from_secs(60));
    }
    let exit_code = std::env::var("FAKE_EXIT")
        .ok()
        .and_then(|value| value.parse().ok());
    if let Some(code) = exit_code {
        std::process::exit(code);
    }
    let catalog_hash = std::env::var("CIVILIZATION_CATALOG_HASH").unwrap_or_default();
    match command.as_str() {
        "board-pairs" => {
            let out = PathBuf::from(value("--out").expect("board-pairs 需要 --out"));
            write(
                &out,
                format!(
                    "{{\"kind\":\"header\",\"catalog_hash\":\"{}\"}}\n",
                    catalog_hash
                )
                .as_bytes(),
            );
            touch(&out.parent().unwrap_or(Path::new(".")).join("obs.bin"));
        }
        "train-board-value" => {
            let dir = PathBuf::from(value("--out-dir").expect("train-board-value 需要 --out-dir"));
            touch(&dir.join("board-value.json"));
            write_manifest(&dir, &catalog_hash);
            touch(&dir.join("deploy.safetensors"));
        }
        "teacher-demos" => {
            let out = PathBuf::from(value("--out").expect("teacher-demos 需要 --out"));
            write_demo(&out, &catalog_hash);
        }
        "train-behavior-cloning" => {
            let out = PathBuf::from(value("--out").expect("train-behavior-cloning 需要 --out"));
            touch(&out.join("deploy.safetensors"));
            write(
                &out.join("behavior-cloning.json"),
                format!(
                    "{{\"validation_kind_accuracy\":0.9,\"validation_top1_accuracy\":0.4,\"validation_random_baseline\":0.043,\"catalog_hash\":\"{catalog_hash}\"}}"
                )
                .as_bytes(),
            );
        }
        "train-recruit" => {
            let dir = PathBuf::from(value("--out-dir").expect("train-recruit 需要 --out-dir"));
            touch(&dir.join("deploy.safetensors"));
            touch(&dir.join("eval.json"));
            write_manifest(&dir, &catalog_hash);
        }
        "train-full-game" => {
            let dir = PathBuf::from(value("--out-dir").expect("train-full-game 需要 --out-dir"));
            touch(&dir.join("deploy.safetensors"));
            write_manifest(&dir, &catalog_hash);
            touch(&dir.join("run/metrics.jsonl"));
            if let Some(detail) = value("--detail-out") {
                write_detail(Path::new(&detail));
            }
        }
        "eval" => {
            let dir = PathBuf::from(value("--dir").expect("eval 需要 --dir"));
            let seeds: u64 = value("--seeds")
                .and_then(|text| text.parse().ok())
                .unwrap_or(1);
            let checkpoints: Vec<String> = args
                .windows(2)
                .filter(|pair| pair[0] == "--checkpoint")
                .map(|pair| pair[1].clone())
                .collect();
            let rows: Vec<serde_json::Value> = checkpoints
                .iter()
                .enumerate()
                .map(|(index, path)| {
                    serde_json::json!({
                        "path": path,
                        "report": {
                            "mean_placement": 1.5 + index as f64 * 0.5,
                            "advantage": 0.0,
                            "advantage_ci95": 0.0,
                            "ci95": 0.0,
                        },
                    })
                })
                .collect();
            let best = checkpoints.first().cloned().unwrap_or_default();
            let summary = serde_json::json!({
                "schema": 1,
                "seeds": seeds,
                "checkpoints": rows,
                "best": best,
            });
            write(
                &dir.join("eval.json"),
                serde_json::to_vec_pretty(&summary)
                    .expect("序列化假评测结果")
                    .as_slice(),
            );
            if let Some(detail) = value("--detail-out") {
                write_detail(Path::new(&detail));
            }
            if let Some(dest) = value("--copy-best-to") {
                if dest != best {
                    if let Some(parent) = Path::new(&dest).parent() {
                        fs::create_dir_all(parent).expect("创建目录");
                    }
                    if Path::new(&best).is_file() {
                        fs::copy(&best, &dest).expect("复制最佳检查点");
                    } else {
                        touch(Path::new(&dest));
                    }
                }
            }
        }
        other => {
            eprintln!("fake ai-train: 未知子命令 {other}");
            std::process::exit(2);
        }
    }
}

fn touch(path: &Path) {
    write(path, b"ok");
}

fn write(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("创建目录");
    }
    fs::write(path, bytes).expect("写文件");
}

fn write_manifest(dir: &Path, catalog_hash: &str) {
    write(
        &dir.join("manifest.json"),
        format!("{{\"catalog_hash\":\"{catalog_hash}\"}}").as_bytes(),
    );
}

fn write_demo(path: &Path, catalog_hash: &str) {
    let metadata = format!(
        "{{\"strategy_version\":\"fake\",\"catalog_hash\":\"{catalog_hash}\",\"producer\":\"fake\",\"episodes\":1}}"
    );
    let mut data = vec![0u8; 136];
    data[..8].copy_from_slice(b"CIVDEMO\0");
    data[44..52].copy_from_slice(&(metadata.len() as u64).to_le_bytes());
    data.extend_from_slice(metadata.as_bytes());
    write(path, &data);
}

fn write_detail(path: &Path) {
    let seats: Vec<String> = (0..8)
        .map(|seat| {
            format!(
                r#"{{"seat":{seat},"role":"{}","hero_id":"hero-{seat}","placement":{},"era":7,"hp":0,"eliminated":true,"board":[],"economy":{{"gold_earned":100,"gold_spent":90,"final_gold":10,"rerolls":10,"buys":20,"sells":2,"cards_played":1,"era_upgrades":6,"era_upgrade_turns":[4,6,8,10,12,14],"hero_power_uses":1,"minion_ability_uses":2,"damage_dealt":12}}}}"#,
                if seat == 0 { "learner" } else { "league" },
                seat + 1
            )
        })
        .collect();
    let line = format!(
        r#"{{"schema":1,"source":"train","run_id":"test","seed":1,"learner_seat":0,"truncated":false,"complete":true,"turn":18,"champion_seat":0,"seats":[{}],"episode_index":0,"heuristic_seats":[]}}"#,
        seats.join(",")
    );
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("创建明细目录");
    }
    let mut existing = fs::read(path).unwrap_or_default();
    existing.extend_from_slice(line.as_bytes());
    existing.push(b'\n');
    fs::write(path, existing).expect("写明细");
}

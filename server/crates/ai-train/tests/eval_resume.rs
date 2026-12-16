//! `ai-train eval --resume`：跳过已评检查点、合并结果并清理未完成检查点的明细残留。
#![cfg(feature = "train")]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn binary() -> &'static str {
    env!("CARGO_BIN_EXE_ai-train")
}

fn run(args: &[&str]) -> Output {
    Command::new(binary())
        .args(args)
        .output()
        .expect("启动 ai-train")
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "ai-train-eval-resume-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("时钟")
            .as_nanos()
    ));
    fs::create_dir_all(&dir).expect("创建临时目录");
    dir
}

fn detail_lines(path: &Path, checkpoint: &str) -> usize {
    let Ok(text) = fs::read_to_string(path) else {
        return 0;
    };
    text.lines()
        .filter(|line| {
            serde_json::from_str::<serde_json::Value>(line)
                .ok()
                .and_then(|value| {
                    value
                        .get("checkpoint")
                        .and_then(|item| item.as_str())
                        .map(|name| name == checkpoint)
                })
                .unwrap_or(false)
        })
        .count()
}

#[test]
fn eval_resume_skips_completed_checkpoints_and_trims_partial_details() {
    let dir = temp_dir("skip");
    let c1 = dir.join("c1");
    let c2 = dir.join("c2");
    let exported = run(&["baseline-export", "--out", &c1.to_string_lossy()]);
    assert!(
        exported.status.success(),
        "导出基线权重失败：{}",
        String::from_utf8_lossy(&exported.stderr)
    );
    fs::create_dir_all(&c2).expect("创建 c2");
    // 第二个检查点先写坏文件：第一个检查点评完后会在加载它时失败，留下未完成进度。
    fs::write(c2.join("deploy.safetensors"), b"broken").expect("写坏权重");

    let dir_arg = dir.to_string_lossy().to_string();
    let c1_arg = c1.join("deploy.safetensors").to_string_lossy().to_string();
    let c2_arg = c2.join("deploy.safetensors").to_string_lossy().to_string();
    let detail = dir.join("eval-games.jsonl");
    let detail_arg = detail.to_string_lossy().to_string();
    let args = [
        "eval",
        "--dir",
        &dir_arg,
        "--seeds",
        "1",
        "--learner-seats",
        "1",
        "--anchor",
        "heuristic",
        "--checkpoint",
        &c1_arg,
        "--checkpoint",
        &c2_arg,
        "--detail-out",
        &detail_arg,
    ];
    let failed = run(&args);
    assert!(!failed.status.success(), "坏检查点应使评测失败");
    let progress = dir.join("eval-progress.json");
    assert!(progress.is_file(), "第一个检查点评完后应写进度记录");
    let label = fs::read_to_string(&detail)
        .expect("读明细")
        .lines()
        .find_map(|line| {
            serde_json::from_str::<serde_json::Value>(line)
                .ok()
                .and_then(|value| {
                    value
                        .get("checkpoint")
                        .and_then(|item| item.as_str())
                        .map(str::to_string)
                })
        })
        .expect("明细应带检查点标识");
    let before = detail_lines(&detail, &label);
    assert!(before > 0, "第一个检查点应已写出逐局明细");

    fs::copy(c1.join("deploy.safetensors"), c2.join("deploy.safetensors")).expect("修复权重");
    let resumed = run(&[&args[..], &["--resume"]].concat());
    assert!(
        resumed.status.success(),
        "续跑应成功：{}",
        String::from_utf8_lossy(&resumed.stderr)
    );
    let summary: serde_json::Value =
        serde_json::from_slice(&fs::read(dir.join("eval.json")).expect("读 eval.json"))
            .expect("解析 eval.json");
    let rows = summary["checkpoints"].as_array().expect("检查点行");
    assert_eq!(rows.len(), 2, "合并后的结果应包含两个检查点");
    assert_eq!(
        detail_lines(&detail, &label),
        before,
        "续跑不应重复追加已完成检查点的明细"
    );
    assert!(!progress.exists(), "完成后应清理进度记录");
    let _ = fs::remove_dir_all(&dir);
}

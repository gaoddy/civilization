//! 构建脚本：把 git 短提交号写进编译期环境变量 `GIT_COMMIT`。
//!
//! `StrategyVersion` 通过 `option_env!("GIT_COMMIT")` 读取；取号失败（没装 git、
//! 不在仓库里等）时仍写入 `unknown`，保证编译产物行为一致。
//! 另外把 HEAD 与分支引用登记为构建依赖，切换提交后无需手动清理重建。

use std::path::Path;
use std::process::Command;

fn git_output(args: &[&str]) -> Option<String> {
    let output = Command::new("git").args(args).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8(output.stdout).ok()?;
    let text = text.trim();
    if text.is_empty() {
        None
    } else {
        Some(text.to_string())
    }
}

fn rerun_if_exists(path: &str) {
    if Path::new(path).exists() {
        println!("cargo:rerun-if-changed={path}");
    }
}

fn main() {
    let sha =
        git_output(&["rev-parse", "--short", "HEAD"]).unwrap_or_else(|| "unknown".to_string());
    println!("cargo:rustc-env=GIT_COMMIT={sha}");

    // worktree 下 `.git` 是文件：HEAD 在 worktree 专属 gitdir，
    // refs/heads 在主仓库的 common dir，两处都要登记。
    if let Some(git_dir) = git_output(&["rev-parse", "--absolute-git-dir"]) {
        rerun_if_exists(&format!("{git_dir}/HEAD"));
    }
    let common_dir = git_output(&["rev-parse", "--path-format=absolute", "--git-common-dir"])
        .or_else(|| git_output(&["rev-parse", "--git-common-dir"]));
    if let Some(common_dir) = common_dir {
        rerun_if_exists(&format!("{common_dir}/refs/heads"));
    }
}

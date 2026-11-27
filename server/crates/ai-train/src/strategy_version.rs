//! 训练与评测产物的策略版本：`<git>-<run-id>[-<parent>]`。

use std::fmt;

/// 一份产物的来源版本。
///
/// `git` 是编译期短提交号（见 `build.rs` 写入的 `GIT_COMMIT`），`run_id`
/// 标识本次运行，`parent` 标识它继承的上一份产物。只做字符串记录，
/// 不负责文件名清洗：`run_id` 里带 `/` 或空格由调用方自己负责。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StrategyVersion {
    pub git: String,
    pub run_id: String,
    pub parent: Option<String>,
}

impl StrategyVersion {
    /// 用当前二进制的编译期 git 短号构造。
    ///
    /// 构建环境没有 git 或取号失败时回落 `unknown`。空字符串按未提供处理：
    /// 空的 `run_id` 显示为 `unknown`，空的 `parent` 直接省略。
    pub fn current(run_id: &str, parent: Option<&str>) -> Self {
        Self {
            git: option_env!("GIT_COMMIT").unwrap_or("unknown").to_string(),
            run_id: run_id.to_string(),
            parent: parent.map(str::to_string),
        }
    }
}

impl fmt::Display for StrategyVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let git = if self.git.is_empty() {
            "unknown"
        } else {
            self.git.as_str()
        };
        let run_id = if self.run_id.is_empty() {
            "unknown"
        } else {
            self.run_id.as_str()
        };
        write!(f, "{git}-{run_id}")?;
        match self.parent.as_deref() {
            Some(parent) if !parent.is_empty() => write!(f, "-{parent}"),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::StrategyVersion;

    #[test]
    fn format_is_git_run_parent() {
        let version = StrategyVersion {
            git: "abc1234".into(),
            run_id: "s0".into(),
            parent: Some("v0".into()),
        };
        assert_eq!(version.to_string(), "abc1234-s0-v0");
    }

    #[test]
    fn missing_parent_is_omitted() {
        let version = StrategyVersion {
            git: "abc1234".into(),
            run_id: "s0".into(),
            parent: None,
        };
        assert_eq!(version.to_string(), "abc1234-s0");
    }

    #[test]
    fn empty_parent_is_omitted() {
        let version = StrategyVersion {
            git: "abc1234".into(),
            run_id: "s0".into(),
            parent: Some(String::new()),
        };
        assert_eq!(version.to_string(), "abc1234-s0");
    }

    #[test]
    fn empty_run_id_is_treated_as_missing() {
        let version = StrategyVersion {
            git: "abc1234".into(),
            run_id: String::new(),
            parent: Some("v0".into()),
        };
        assert_eq!(version.to_string(), "abc1234-unknown-v0");
    }

    #[test]
    fn empty_git_is_treated_as_missing() {
        let version = StrategyVersion {
            git: String::new(),
            run_id: "s0".into(),
            parent: None,
        };
        assert_eq!(version.to_string(), "unknown-s0");
    }

    #[test]
    fn current_uses_compile_time_git_commit() {
        let version = StrategyVersion::current("s0", None);
        assert!(
            !version.git.is_empty(),
            "GIT_COMMIT 应总是有值（失败时 unknown）"
        );
        assert_eq!(version.to_string(), format!("{}-s0", version.git));
    }

    #[test]
    fn current_treats_empty_parent_as_absent_on_display() {
        let version = StrategyVersion::current("s0", Some(""));
        assert_eq!(version.to_string(), format!("{}-s0", version.git));
    }
}

//! 行为克隆入口：直接驱动 `python -m train.behavior_cloning`。
//!
//! 训练管理服务端只调用 `ai-train`，不再经 make 或 shell 脚本；
//! 这里把演示分片、初始化权重与训练参数原样转给 Python 训练包。

use std::path::PathBuf;

use crate::bridge::python_interpreter;

/// `ai-train train-behavior-cloning` 的参数。
#[derive(Debug, Default)]
pub struct BehaviorCloningArgs {
    pub demos: Vec<PathBuf>,
    pub init: Option<PathBuf>,
    pub out: Option<PathBuf>,
    pub epochs: Option<u32>,
    pub seed: Option<u64>,
    pub max_demos_mb: Option<u64>,
    pub resume: bool,
}

impl BehaviorCloningArgs {
    pub fn parse(args: &[String]) -> Result<Self, String> {
        let mut parsed = Self::default();
        let mut index = 0;
        while index < args.len() {
            let flag = args[index].as_str();
            index += 1;
            match flag {
                "--demos" => {
                    let start = index;
                    while index < args.len() && !args[index].starts_with("--") {
                        parsed.demos.push(PathBuf::from(&args[index]));
                        index += 1;
                    }
                    if index == start {
                        return Err("--demos 至少需要一个文件".to_string());
                    }
                }
                "--init" => parsed.init = Some(PathBuf::from(take(args, &mut index, flag)?)),
                "--out" => parsed.out = Some(PathBuf::from(take(args, &mut index, flag)?)),
                "--epochs" => {
                    parsed.epochs = Some(parse_int(args, &mut index, flag)?);
                }
                "--seed" => parsed.seed = Some(parse_int(args, &mut index, flag)?),
                "--max-demos-mb" => {
                    parsed.max_demos_mb = Some(parse_int(args, &mut index, flag)?);
                }
                "--resume" => parsed.resume = true,
                other => return Err(format!("未知参数：{other}")),
            }
        }
        if parsed.demos.is_empty() {
            return Err("train-behavior-cloning 需要 --demos <文件>...".to_string());
        }
        Ok(parsed)
    }

    /// 拼出 Python 训练包的参数（不含解释器）。
    pub fn python_args(&self) -> Vec<String> {
        let mut args: Vec<String> = vec!["-m".to_string(), "train.behavior_cloning".to_string()];
        args.push("--demos".to_string());
        args.extend(self.demos.iter().map(|path| path.display().to_string()));
        if let Some(init) = &self.init {
            args.push("--init".to_string());
            args.push(init.display().to_string());
        }
        if let Some(out) = &self.out {
            args.push("--out".to_string());
            args.push(out.display().to_string());
        }
        if let Some(epochs) = self.epochs {
            args.push("--epochs".to_string());
            args.push(epochs.to_string());
        }
        if let Some(seed) = self.seed {
            args.push("--seed".to_string());
            args.push(seed.to_string());
        }
        if let Some(limit) = self.max_demos_mb {
            args.push("--max-demos-mb".to_string());
            args.push(limit.to_string());
        }
        if self.resume {
            args.push("--resume".to_string());
        }
        args
    }
}

fn take(args: &[String], index: &mut usize, flag: &str) -> Result<String, String> {
    let value = args
        .get(*index)
        .ok_or_else(|| format!("{flag} 缺少取值"))?
        .clone();
    *index += 1;
    Ok(value)
}

fn parse_int<T: std::str::FromStr>(
    args: &[String],
    index: &mut usize,
    flag: &str,
) -> Result<T, String> {
    let value = take(args, index, flag)?;
    value
        .parse()
        .map_err(|_| format!("{flag} 不是整数：{value}"))
}

/// 运行行为克隆；返回值即子进程退出码对应的结果。
pub fn run(cli: &[String]) -> Result<(), String> {
    let parsed = BehaviorCloningArgs::parse(cli)?;
    let python = python_interpreter();
    let mut command = std::process::Command::new(&python);
    command
        .args(parsed.python_args())
        .env("PYTHONPATH", repo_root())
        .stdin(std::process::Stdio::null());
    let status = command
        .status()
        .map_err(|error| format!("启动行为克隆失败（{}）：{error}", python.display()))?;
    if !status.success() {
        return Err(format!("行为克隆失败，退出码 {:?}", status.code()));
    }
    Ok(())
}

/// Python 训练包所在仓库根；与 `main.rs` 的 `repo_root` 同口径。
fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .expect("仓库根应存在")
        .to_path_buf()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `--resume` 透传给 Python 训练包；默认不传。
    #[test]
    fn resume_flag_passes_through_to_python() {
        let cli: Vec<String> = vec![
            "--demos".to_string(),
            "a.bin".to_string(),
            "--init".to_string(),
            "init.safetensors".to_string(),
            "--out".to_string(),
            "out".to_string(),
        ];
        let fresh = BehaviorCloningArgs::parse(&cli).expect("解析");
        assert!(!fresh.python_args().iter().any(|arg| arg == "--resume"));

        let mut resumed = cli;
        resumed.push("--resume".to_string());
        let parsed = BehaviorCloningArgs::parse(&resumed).expect("解析");
        assert!(parsed.resume);
        assert!(parsed.python_args().iter().any(|arg| arg == "--resume"));
    }
}

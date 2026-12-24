//! 阶段表与命令拼装。
//!
//! 服务端直接 spawn `ai-train`，不经过 make 或仓库内 shell 脚本；
//! 阶段顺序、跳过与停止全部由编排器控制。

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::model::{RunMeta, RunParams, STAGE_KEYS, StageProgress, StageState, StageStatus};
use crate::run_dir::{HubPaths, read_json};

/// 一个阶段的执行方式。
#[derive(Debug, Clone, PartialEq)]
pub enum StageAction {
    /// 直接运行 `ai-train` 的一次调用。
    Run(Vec<String>),
    /// 教师演示：按分片循环多次调用。
    RunMany(Vec<Vec<String>>),
}

/// 行为克隆门槛判定结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GateChoice {
    /// 使用行为克隆权重。
    BehaviorCloning,
    /// 退回棋盘估值权重。
    BoardValue,
}

impl GateChoice {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::BehaviorCloning => "behavior-cloning",
            Self::BoardValue => "board-value",
        }
    }
}

/// 支持复用已有产物的阶段；按阶段表顺序排列。
pub const REUSABLE_STAGES: [&str; 6] = [
    "board-pairs",
    "board-value",
    "teacher-demos",
    "behavior-cloning",
    "recruit",
    "full-game",
];

/// 解析后的复用产物路径；全部指向旧 run，不复制。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ResolvedReuse {
    /// 含 `pairs.jsonl` 与 `obs.bin` 的目录。
    pub board_pairs: Option<PathBuf>,
    /// 含 `deploy.safetensors` 与 `board-value.json` 的目录。
    pub board_value: Option<PathBuf>,
    /// 教师演示分片，按文件名排序。
    pub teacher_demos: Option<Vec<PathBuf>>,
    /// 含 `deploy.safetensors` 与 `behavior-cloning.json` 的目录。
    pub behavior_cloning: Option<PathBuf>,
    /// 含 `deploy.safetensors` 与 `eval.json` 的目录。
    pub recruit: Option<PathBuf>,
    /// 含 `deploy.safetensors` 与 `manifest.json` 的目录。
    pub full_game: Option<PathBuf>,
}

/// 供客户端启动表单展示的单个阶段复用来源。
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct ReuseCandidate {
    pub stage: String,
    pub name: String,
    pub path: String,
    pub available: bool,
}

fn require_file(path: &Path, label: &str) -> Result<(), String> {
    let ok = fs::metadata(path)
        .map(|meta| meta.is_file() && meta.len() > 0)
        .unwrap_or(false);
    if ok {
        Ok(())
    } else {
        Err(format!("{label} 缺失或为空：{}", path.display()))
    }
}

fn require_dir(path: &Path, label: &str) -> Result<(), String> {
    if path.is_dir() {
        Ok(())
    } else {
        Err(format!("{label} 目录不存在：{}", path.display()))
    }
}

/// 把用户填写的路径转为绝对路径：相对路径按仓库根解析，支持 `~/`。
fn absolute_source(repo_root: &Path, raw: &str) -> Result<PathBuf, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("复用路径为空".to_string());
    }
    let expanded = if trimmed == "~" {
        std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(trimmed))
    } else if let Some(rest) = trimmed.strip_prefix("~/") {
        std::env::var_os("HOME")
            .map(|home| PathBuf::from(home).join(rest))
            .unwrap_or_else(|| PathBuf::from(trimmed))
    } else {
        PathBuf::from(trimmed)
    };
    let path = if expanded.is_absolute() {
        expanded
    } else {
        repo_root.join(expanded)
    };
    fs::canonicalize(&path).map_err(|error| format!("复用路径不可用 {}：{error}", path.display()))
}

/// 来源填 run 目录时取其中的阶段子目录；直接填阶段目录时原样返回。
fn stage_dir(source: PathBuf, stage: &str) -> PathBuf {
    let nested = source.join(stage);
    if nested.is_dir() { nested } else { source }
}

/// 模型类阶段来源：允许填阶段目录，也允许直接填 `deploy.safetensors`。
fn model_source(repo_root: &Path, raw: &str, stage: &str, label: &str) -> Result<PathBuf, String> {
    let source = absolute_source(repo_root, raw)?;
    let dir = if source.is_file() {
        if source.file_name().and_then(|name| name.to_str()) == Some("deploy.safetensors") {
            source
                .parent()
                .map(Path::to_path_buf)
                .ok_or_else(|| format!("{label} 复用路径没有父目录：{}", source.display()))?
        } else {
            return Err(format!(
                "{label} 复用路径应为目录或 deploy.safetensors：{}",
                source.display()
            ));
        }
    } else {
        stage_dir(source, stage)
    };
    require_dir(&dir, label)?;
    Ok(dir)
}

fn resolve_board_pairs(repo_root: &Path, raw: &str) -> Result<PathBuf, String> {
    let source = absolute_source(repo_root, raw)?;
    let dir = if source.is_file() {
        if source.file_name().and_then(|name| name.to_str()) == Some("pairs.jsonl") {
            source
                .parent()
                .map(Path::to_path_buf)
                .ok_or_else(|| format!("棋盘对复用路径没有父目录：{}", source.display()))?
        } else {
            return Err(format!(
                "棋盘对复用路径应为目录或 pairs.jsonl：{}",
                source.display()
            ));
        }
    } else {
        let nested = source.join("board-value");
        if nested.join("pairs.jsonl").is_file() {
            nested
        } else {
            source
        }
    };
    require_dir(&dir, "棋盘对")?;
    require_file(&dir.join("pairs.jsonl"), "棋盘对 pairs.jsonl")?;
    require_file(&dir.join("obs.bin"), "棋盘对 obs.bin")?;
    Ok(dir)
}

fn resolve_teacher_demos(repo_root: &Path, raw: &str) -> Result<Vec<PathBuf>, String> {
    let source = absolute_source(repo_root, raw)?;
    let dir = if source.is_dir() {
        source
    } else if source
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with("demos-") && name.ends_with(".bin"))
    {
        source
            .parent()
            .map(Path::to_path_buf)
            .ok_or_else(|| format!("教师演示复用路径没有父目录：{}", source.display()))?
    } else {
        return Err(format!(
            "教师演示复用路径应为目录或 demos-*.bin：{}",
            source.display()
        ));
    };
    require_dir(&dir, "教师演示")?;
    let mut shards: Vec<PathBuf> = fs::read_dir(&dir)
        .map_err(|error| format!("读取教师演示目录失败 {}：{error}", dir.display()))?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("demos-") && name.ends_with(".bin"))
        })
        .collect();
    shards.sort();
    if shards.is_empty() {
        return Err(format!(
            "教师演示复用路径下没有 demos-*.bin：{}",
            dir.display()
        ));
    }
    for shard in &shards {
        require_file(shard, "教师演示分片")?;
    }
    Ok(shards)
}

/// 校验复用来源位于当前卡表指纹目录下，且来源 run 的元信息一致。
fn ensure_reuse_source(
    paths: &HubPaths,
    catalog_hash: &str,
    source: &Path,
    label: &str,
) -> Result<(), String> {
    let runs_root = fs::canonicalize(paths.runs_root()).unwrap_or_else(|_| paths.runs_root());
    let expected_root = runs_root.join(catalog_hash);
    let canonical = fs::canonicalize(source)
        .map_err(|error| format!("{label} 复用路径不可用 {}：{error}", source.display()))?;
    let Ok(relative) = canonical.strip_prefix(&expected_root) else {
        return Err(format!(
            "{label} 复用来源不在当前卡表指纹 {catalog_hash} 的目录下：{}",
            source.display()
        ));
    };
    // 目录层为 `<卡表指纹>/<run_id>/...`；来源 run 有元信息时再核对其指纹。
    let parts: Vec<_> = relative.components().collect();
    if parts.len() >= 2 {
        let run_dir = expected_root.join(parts[0]).join(parts[1]);
        let meta_path = run_dir.join("run-meta.json");
        if meta_path.is_file()
            && let Ok(meta) = read_json::<RunMeta>(&meta_path)
            && !meta.catalog_hash.is_empty()
            && meta.catalog_hash != catalog_hash
        {
            return Err(format!(
                "{label} 来源 run 的卡表指纹 {} 与当前卡表 {catalog_hash} 不一致",
                meta.catalog_hash
            ));
        }
    }
    Ok(())
}

fn require_artifact_hash(actual: Option<&str>, expected: &str, label: &str) -> Result<(), String> {
    match actual {
        Some(hash) if hash == expected => Ok(()),
        Some(hash) => Err(format!(
            "{label} 的卡表指纹 {hash} 与当前卡表 {expected} 不一致"
        )),
        None => Err(format!("{label} 缺少 catalog_hash，不能用当前卡表复用")),
    }
}

/// 读 JSON 文件里的 `catalog_hash` 字段。
fn json_catalog_hash(path: &Path, label: &str) -> Result<String, String> {
    let data =
        fs::read(path).map_err(|error| format!("读取{label}失败 {}：{error}", path.display()))?;
    let value: Value = serde_json::from_slice(&data)
        .map_err(|error| format!("解析{label}失败 {}：{error}", path.display()))?;
    value
        .get("catalog_hash")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| format!("{label}缺少 catalog_hash：{}", path.display()))
}

/// 棋盘对 `pairs.jsonl` 第一行头部的 `catalog_hash`。
fn pairs_catalog_hash(path: &Path) -> Result<String, String> {
    use std::io::{BufRead, BufReader};
    let file = fs::File::open(path)
        .map_err(|error| format!("读取棋盘对失败 {}：{error}", path.display()))?;
    let mut line = String::new();
    BufReader::new(file)
        .read_line(&mut line)
        .map_err(|error| format!("读取棋盘对头部失败 {}：{error}", path.display()))?;
    let value: Value = serde_json::from_str(&line)
        .map_err(|error| format!("解析棋盘对头部失败 {}：{error}", path.display()))?;
    value
        .get("catalog_hash")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| format!("棋盘对头部缺少 catalog_hash：{}", path.display()))
}

/// 教师演示二进制文件的元数据 `catalog_hash`。
fn demo_catalog_hash(path: &Path, label: &str) -> Result<String, String> {
    use std::io::{Read, Seek, SeekFrom};
    const HEADER_LEN: u64 = 136;
    let mut file = fs::File::open(path)
        .map_err(|error| format!("读取{label}失败 {}：{error}", path.display()))?;
    let mut header = [0u8; 136];
    file.read_exact(&mut header)
        .map_err(|error| format!("读取{label}头部失败 {}：{error}", path.display()))?;
    if &header[..8] != b"CIVDEMO\0" {
        return Err(format!("{label}不是有效的演示文件：{}", path.display()));
    }
    let metadata_len = u64::from_le_bytes([
        header[44], header[45], header[46], header[47], header[48], header[49], header[50],
        header[51],
    ]);
    if metadata_len == 0 || metadata_len > 64 * 1024 * 1024 {
        return Err(format!("{label}元数据长度无效：{}", path.display()));
    }
    file.seek(SeekFrom::Start(HEADER_LEN))
        .map_err(|error| format!("定位{label}元数据失败 {}：{error}", path.display()))?;
    let mut metadata = vec![0u8; metadata_len as usize];
    file.read_exact(&mut metadata)
        .map_err(|error| format!("读取{label}元数据失败 {}：{error}", path.display()))?;
    let value: Value = serde_json::from_slice(&metadata)
        .map_err(|error| format!("解析{label}元数据失败 {}：{error}", path.display()))?;
    value
        .get("catalog_hash")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| format!("{label}元数据缺少 catalog_hash：{}", path.display()))
}

/// 解析并校验 `params.reuse` 的全部来源；缺失或卡表指纹不一致都返回可读错误。
pub fn resolve_reuse(paths: &HubPaths, params: &RunParams) -> Result<ResolvedReuse, String> {
    let repo_root = &paths.repo_root;
    let catalog_hash = crate::catalog::current_catalog_hash();
    let mut resolved = ResolvedReuse::default();
    if let Some(raw) = params.reuse.source("board-pairs") {
        let dir = resolve_board_pairs(repo_root, raw)?;
        ensure_reuse_source(paths, &catalog_hash, &dir, "棋盘对")?;
        let actual = pairs_catalog_hash(&dir.join("pairs.jsonl"))?;
        require_artifact_hash(Some(&actual), &catalog_hash, "棋盘对")?;
        resolved.board_pairs = Some(dir);
    }
    if let Some(raw) = params.reuse.source("board-value") {
        let dir = model_source(repo_root, raw, "board-value", "棋盘估值")?;
        require_file(&dir.join("deploy.safetensors"), "棋盘估值权重")?;
        require_file(&dir.join("board-value.json"), "棋盘估值汇总")?;
        require_file(&dir.join("manifest.json"), "棋盘估值清单")?;
        ensure_reuse_source(paths, &catalog_hash, &dir, "棋盘估值")?;
        let actual = json_catalog_hash(&dir.join("manifest.json"), "棋盘估值清单")?;
        require_artifact_hash(Some(&actual), &catalog_hash, "棋盘估值")?;
        resolved.board_value = Some(dir);
    }
    if let Some(raw) = params.reuse.source("teacher-demos") {
        let shards = resolve_teacher_demos(repo_root, raw)?;
        if let Some(dir) = shards.first().and_then(|path| path.parent()) {
            ensure_reuse_source(paths, &catalog_hash, dir, "教师演示")?;
        }
        for shard in &shards {
            let actual = demo_catalog_hash(shard, "教师演示")?;
            require_artifact_hash(Some(&actual), &catalog_hash, "教师演示")?;
        }
        resolved.teacher_demos = Some(shards);
    }
    if let Some(raw) = params.reuse.source("behavior-cloning") {
        let dir = model_source(repo_root, raw, "behavior-cloning", "行为克隆")?;
        require_file(&dir.join("deploy.safetensors"), "行为克隆权重")?;
        require_file(&dir.join("behavior-cloning.json"), "行为克隆汇总")?;
        ensure_reuse_source(paths, &catalog_hash, &dir, "行为克隆")?;
        let actual = json_catalog_hash(&dir.join("behavior-cloning.json"), "行为克隆汇总")?;
        require_artifact_hash(Some(&actual), &catalog_hash, "行为克隆")?;
        resolved.behavior_cloning = Some(dir);
    }
    if let Some(raw) = params.reuse.source("recruit") {
        let dir = model_source(repo_root, raw, "recruit", "单座位构筑")?;
        require_file(&dir.join("deploy.safetensors"), "单座位构筑权重")?;
        require_file(&dir.join("eval.json"), "单座位构筑评测")?;
        require_file(&dir.join("manifest.json"), "单座位构筑清单")?;
        ensure_reuse_source(paths, &catalog_hash, &dir, "单座位构筑")?;
        let actual = json_catalog_hash(&dir.join("manifest.json"), "单座位构筑清单")?;
        require_artifact_hash(Some(&actual), &catalog_hash, "单座位构筑")?;
        resolved.recruit = Some(dir);
    }
    if let Some(raw) = params.reuse.source("full-game") {
        let dir = model_source(repo_root, raw, "full-game", "八人完整对局")?;
        require_file(&dir.join("deploy.safetensors"), "八人完整对局权重")?;
        require_file(&dir.join("manifest.json"), "八人完整对局清单")?;
        ensure_reuse_source(paths, &catalog_hash, &dir, "八人完整对局")?;
        let actual = json_catalog_hash(&dir.join("manifest.json"), "八人完整对局清单")?;
        require_artifact_hash(Some(&actual), &catalog_hash, "八人完整对局")?;
        resolved.full_game = Some(dir);
    }
    // 未勾选执行且被下游需要的基座阶段隐式共享本指纹基座。
    for stage in needed_base_stages(params) {
        resolve_base_stage(paths, &catalog_hash, stage, &mut resolved)?;
    }
    Ok(resolved)
}

/// 阶段的上游输入，与 `validate_selection` 的需求一致。
///
/// 完整对局的初始化来源决定它需要单座位构筑、行为克隆或棋盘估值；
/// `kl_coef > 0` 时还需要行为克隆权重作参考策略。
fn stage_inputs(key: &str, params: &RunParams) -> Vec<&'static str> {
    match key {
        "board-value" => vec!["board-pairs"],
        "behavior-cloning" => vec!["teacher-demos", "board-value"],
        "recruit" => vec!["board-pairs", "board-value"],
        "full-game" => {
            let mut inputs = vec!["board-pairs", "board-value"];
            match params.full_game_init {
                crate::model::FullGameInit::Recruit => inputs.push("recruit"),
                crate::model::FullGameInit::BehaviorCloning => inputs.push("behavior-cloning"),
                crate::model::FullGameInit::BoardValue => {}
            }
            if params.kl_coef > 0.0 {
                inputs.push("behavior-cloning");
            }
            inputs
        }
        "eval" => vec!["full-game"],
        _ => Vec::new(),
    }
}

/// 未勾选执行、也未显式复用，但被已选阶段（传递）依赖的基座阶段。
fn needed_base_stages(params: &RunParams) -> Vec<&'static str> {
    let mut needed: Vec<&'static str> = Vec::new();
    let mut stack: Vec<&str> = STAGE_KEYS
        .iter()
        .copied()
        .filter(|key| params.stage_selected(key))
        .collect();
    while let Some(stage) = stack.pop() {
        for input in stage_inputs(stage, params) {
            if params.stage_selected(input) || params.reuse.source(input).is_some() {
                continue;
            }
            if crate::model::BASE_STAGE_KEYS.contains(&input) && !needed.contains(&input) {
                needed.push(input);
                stack.push(input);
            }
        }
    }
    needed
}

/// 从 `train-data/<卡表指纹>/base/` 解析单个基座阶段，校验基座元信息与产物指纹。
fn resolve_base_stage(
    paths: &HubPaths,
    catalog_hash: &str,
    stage: &str,
    resolved: &mut ResolvedReuse,
) -> Result<(), String> {
    crate::run_dir::validate_base_stage(paths, catalog_hash, stage)?;
    let base = paths.base_dir(catalog_hash);
    match stage {
        "board-pairs" => {
            let dir = base.join("board-value");
            require_file(&dir.join("pairs.jsonl"), "基座棋盘对 pairs.jsonl")?;
            require_file(&dir.join("obs.bin"), "基座棋盘对 obs.bin")?;
            resolved.board_pairs = Some(dir);
        }
        "board-value" => {
            let dir = base.join("board-value");
            require_file(&dir.join("deploy.safetensors"), "基座棋盘估值权重")?;
            require_file(&dir.join("board-value.json"), "基座棋盘估值汇总")?;
            require_file(&dir.join("manifest.json"), "基座棋盘估值清单")?;
            resolved.board_value = Some(dir);
        }
        "teacher-demos" => {
            let mut shards: Vec<PathBuf> = fs::read_dir(&base)
                .map_err(|error| format!("读取基座目录失败 {}：{error}", base.display()))?
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| {
                    path.file_name()
                        .and_then(|name| name.to_str())
                        .is_some_and(|name| name.starts_with("demos-") && name.ends_with(".bin"))
                })
                .collect();
            shards.sort();
            if shards.is_empty() {
                return Err(format!("基座缺少教师演示分片：{}", base.display()));
            }
            resolved.teacher_demos = Some(shards);
        }
        "behavior-cloning" => {
            let dir = base.join("behavior-cloning");
            require_file(&dir.join("deploy.safetensors"), "基座行为克隆权重")?;
            require_file(&dir.join("behavior-cloning.json"), "基座行为克隆汇总")?;
            resolved.behavior_cloning = Some(dir);
        }
        "recruit" => {
            let dir = base.join("recruit");
            require_file(&dir.join("deploy.safetensors"), "基座单座位构筑权重")?;
            require_file(&dir.join("eval.json"), "基座单座位构筑评测")?;
            require_file(&dir.join("manifest.json"), "基座单座位构筑清单")?;
            resolved.recruit = Some(dir);
        }
        other => return Err(format!("未知基座阶段：{other}")),
    }
    Ok(())
}

/// 复用阶段的备注文案；未复用返回 `None`。
pub fn reuse_note(resolved: &ResolvedReuse, key: &str) -> Option<String> {
    let label = match key {
        "board-pairs" => resolved
            .board_pairs
            .as_ref()
            .map(|path| path.join("pairs.jsonl")),
        "board-value" => resolved.board_value.clone(),
        "teacher-demos" => resolved
            .teacher_demos
            .as_ref()
            .and_then(|shards| shards.first())
            .and_then(|path| path.parent().map(Path::to_path_buf)),
        "behavior-cloning" => resolved.behavior_cloning.clone(),
        "recruit" => resolved.recruit.clone(),
        "full-game" => resolved.full_game.clone(),
        _ => None,
    }?;
    Some(format!("复用已有产物：{}", label.display()))
}

/// 校验阶段选择：未知或重复 key、执行与复用冲突，以及勾选阶段的输入是否可用。
///
/// 未被任何勾选阶段需要的未勾选阶段直接跳过，不要求复用来源。
pub fn validate_selection(params: &RunParams) -> Result<(), String> {
    crate::model::parse_seat_strategies(&params.seat_strategies)?;
    if let Some(stages) = &params.stages {
        if stages.is_empty() {
            return Err("至少选择一个执行阶段".to_string());
        }
        for (index, key) in stages.iter().enumerate() {
            if !STAGE_KEYS.contains(&key.as_str()) {
                return Err(format!("未知阶段：{key}"));
            }
            if stages[..index].contains(key) {
                return Err(format!("阶段重复：{key}"));
            }
        }
    }
    for key in REUSABLE_STAGES {
        if params.stage_selected(key) && params.reuse.source(key).is_some() {
            return Err(format!(
                "阶段「{}」同时勾选执行与复用来源：请取消其一",
                crate::model::stage_name(key)
            ));
        }
    }
    let available = |key: &str| {
        params.stage_selected(key)
            || params.reuse.source(key).is_some()
            || crate::model::BASE_STAGE_KEYS.contains(&key)
    };
    for stage in STAGE_KEYS {
        if !params.stage_selected(stage) {
            continue;
        }
        for input in stage_inputs(stage, params) {
            if !available(input) {
                return Err(format!(
                    "阶段「{}」需要「{}」的产物：请勾选执行或填写复用来源",
                    crate::model::stage_name(stage),
                    crate::model::stage_name(input)
                ));
            }
        }
    }
    Ok(())
}

/// 阶段初始状态：勾选为待执行，未勾选为跳过并写明原因；启动与续跑共用。
pub fn initial_stage_state(key: &str, selected: bool, reuse_note: Option<String>) -> StageState {
    let mut state = StageState::pending(key);
    if !selected {
        state.status = StageStatus::Skipped;
        state.note = Some(reuse_note.unwrap_or_else(|| "未选择执行".to_string()));
    }
    state
}

/// 列出某个 run 的六个可复用阶段路径与可用状态，供启动表单自动带出。
///
/// 来源 run 的卡表指纹与当前卡表不一致时，六个阶段全部标为不可用。
pub fn reuse_candidates(paths: &HubPaths, meta: &RunMeta) -> Result<Vec<ReuseCandidate>, String> {
    let run_dir = paths.run_dir(&meta.catalog_hash, &meta.run_id);
    let compatible = meta.catalog_hash == crate::catalog::current_catalog_hash();
    let resolved = if compatible {
        resolve_reuse(paths, &meta.params).unwrap_or_default()
    } else {
        ResolvedReuse::default()
    };
    let candidate = |stage: &str, path: PathBuf, available: bool| ReuseCandidate {
        stage: stage.to_string(),
        name: crate::model::stage_name(stage).to_string(),
        path: path.display().to_string(),
        available: compatible && available,
    };
    let mut items = Vec::with_capacity(REUSABLE_STAGES.len());

    let (pairs_path, pairs_ok) = match &resolved.board_pairs {
        Some(dir) => (dir.join("pairs.jsonl"), true),
        None => {
            let dir = run_dir.join("board-value");
            let ok = fs::metadata(dir.join("pairs.jsonl"))
                .map(|meta| meta.len() > 0)
                .unwrap_or(false)
                && fs::metadata(dir.join("obs.bin"))
                    .map(|meta| meta.len() > 0)
                    .unwrap_or(false);
            (dir.join("pairs.jsonl"), ok)
        }
    };
    items.push(candidate("board-pairs", pairs_path, pairs_ok));

    let (board_dir, board_ok) = match &resolved.board_value {
        Some(dir) => (dir.clone(), true),
        None => {
            let dir = run_dir.join("board-value");
            let ok = fs::metadata(dir.join("deploy.safetensors"))
                .map(|meta| meta.len() > 0)
                .unwrap_or(false)
                && fs::metadata(dir.join("board-value.json"))
                    .map(|meta| meta.len() > 0)
                    .unwrap_or(false);
            (dir, ok)
        }
    };
    items.push(candidate("board-value", board_dir, board_ok));

    let (demos_dir, demos_ok) = match &resolved.teacher_demos {
        Some(shards) => {
            let dir = shards
                .first()
                .and_then(|path| path.parent())
                .map(Path::to_path_buf)
                .unwrap_or_else(|| run_dir.clone());
            (dir, true)
        }
        None => {
            let ok = fs::read_dir(&run_dir)
                .map(|entries| {
                    entries.flatten().any(|entry| {
                        entry.file_name().to_str().is_some_and(|name| {
                            name.starts_with("demos-") && name.ends_with(".bin")
                        })
                    })
                })
                .unwrap_or(false);
            (run_dir.clone(), ok)
        }
    };
    items.push(candidate("teacher-demos", demos_dir, demos_ok));

    let (bc_dir, bc_ok) = match &resolved.behavior_cloning {
        Some(dir) => (dir.clone(), true),
        None => {
            let dir = run_dir.join("behavior-cloning");
            let ok = fs::metadata(dir.join("deploy.safetensors"))
                .map(|meta| meta.len() > 0)
                .unwrap_or(false)
                && fs::metadata(dir.join("behavior-cloning.json"))
                    .map(|meta| meta.len() > 0)
                    .unwrap_or(false);
            (dir, ok)
        }
    };
    items.push(candidate("behavior-cloning", bc_dir, bc_ok));

    let (recruit_dir, recruit_ok) = match &resolved.recruit {
        Some(dir) => (dir.clone(), true),
        None => {
            let dir = run_dir.join("recruit");
            let ok = fs::metadata(dir.join("deploy.safetensors"))
                .map(|meta| meta.len() > 0)
                .unwrap_or(false)
                && fs::metadata(dir.join("eval.json"))
                    .map(|meta| meta.len() > 0)
                    .unwrap_or(false);
            (dir, ok)
        }
    };
    items.push(candidate("recruit", recruit_dir, recruit_ok));

    let (full_dir, full_ok) = match &resolved.full_game {
        Some(dir) => (dir.clone(), true),
        None => {
            let dir = run_dir.join("full-game");
            let ok = fs::metadata(dir.join("deploy.safetensors"))
                .map(|meta| meta.len() > 0)
                .unwrap_or(false)
                && fs::metadata(dir.join("manifest.json"))
                    .map(|meta| meta.len() > 0)
                    .unwrap_or(false);
            (dir, ok)
        }
    };
    items.push(candidate("full-game", full_dir, full_ok));
    Ok(items)
}

#[derive(Debug, Clone)]
struct Layout {
    run: PathBuf,
    /// 新 run 自己的棋盘估值目录（训练输出落点）。
    new_board_value: PathBuf,
    /// 棋盘对解析后的目录（复用来源或新 run）。
    pairs_dir: PathBuf,
    /// 下游读取的棋盘估值目录（复用来源或新 run）。
    board_value: PathBuf,
    /// 行为克隆输入分片（复用来源或新 run）。
    demos: Vec<PathBuf>,
    /// 下游读取的行为克隆目录（复用来源或新 run）。
    behavior_cloning: PathBuf,
    /// 下游读取的单座位构筑目录（复用来源或新 run）。
    recruit: PathBuf,
    /// 新 run 自己的八人完整对局目录（训练与评测输出落点）。
    new_full_game: PathBuf,
    /// 快照评选与最终评测读取检查点的完整对局目录（复用来源或新 run）。
    full_game: PathBuf,
    /// 粗筛输出目录，固定在新 run。
    snapshots: PathBuf,
    /// 复筛输出目录，固定在新 run。
    screen_eval: PathBuf,
    /// 最佳检查点固定复制到新 run。
    best: PathBuf,
}

/// 旧数据候选：某个 run 在某个阶段的可复用产物。
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct ReuseOption {
    pub run_id: String,
    pub created_at: String,
    pub path: String,
}

/// 把 `target` run 目录里的产物当复用来源的其他 run，返回其 run_id。
///
/// 扫全部卡表指纹；复用路径解析不到（来源已缺失）的不算引用。
pub fn reuse_dependents(paths: &HubPaths, target: &Path) -> Vec<String> {
    let target = fs::canonicalize(target).unwrap_or_else(|_| target.to_path_buf());
    let mut dependents = Vec::new();
    for (hash, run_id) in crate::run_dir::list_all_runs(paths) {
        let run_dir = paths.run_dir(&hash, &run_id);
        if fs::canonicalize(&run_dir).is_ok_and(|dir| dir == target) {
            continue;
        }
        let Some(meta) = crate::run_dir::load_meta(paths, &hash, &run_id) else {
            continue;
        };
        let refers = REUSABLE_STAGES
            .iter()
            .filter_map(|stage| meta.params.reuse.source(stage))
            .filter_map(|raw| absolute_source(&paths.repo_root, raw).ok())
            .any(|source| source.starts_with(&target));
        if refers {
            dependents.push(run_id);
        }
    }
    dependents
}

/// 某个阶段的全部旧数据候选。
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct StageReuseOptions {
    pub stage: String,
    pub name: String,
    pub options: Vec<ReuseOption>,
}

/// 当前卡表指纹下全部 run 的可复用产物候选，按阶段归组、创建时间倒序。
///
/// 只扫当前卡表指纹目录（其他指纹的产物不能复用）；读不到 `run-meta.json` 的
/// 旧 run 跳过。单个 run 读取失败不影响其他 run。
pub fn reuse_options(paths: &HubPaths) -> Vec<StageReuseOptions> {
    let catalog_hash = crate::catalog::current_catalog_hash();
    // 每个阶段一份候选；`true` 表示产物就在该 run 自己的目录里（不是它复用的旧 run）。
    let mut collected: Vec<Vec<(ReuseOption, bool)>> =
        REUSABLE_STAGES.iter().map(|_| Vec::new()).collect();
    for run_id in crate::run_dir::list_run_ids(paths, &catalog_hash) {
        let Some(meta) = crate::run_dir::load_meta(paths, &catalog_hash, &run_id) else {
            continue;
        };
        let Ok(candidates) = reuse_candidates(paths, &meta) else {
            continue;
        };
        let run_dir = paths.run_dir(&catalog_hash, &run_id);
        for candidate in candidates.into_iter().filter(|item| item.available) {
            let Some(index) = REUSABLE_STAGES
                .iter()
                .position(|stage| *stage == candidate.stage)
            else {
                continue;
            };
            let own = Path::new(&candidate.path).starts_with(&run_dir);
            collected[index].push((
                ReuseOption {
                    run_id: run_id.clone(),
                    created_at: meta.created_at.clone(),
                    path: candidate.path,
                },
                own,
            ));
        }
    }
    REUSABLE_STAGES
        .iter()
        .enumerate()
        .map(|(index, stage)| {
            let mut options = std::mem::take(&mut collected[index]);
            // 同一份产物被多个 run 引用时只保留产物所在的那个 run，按时间倒序展示。
            options.sort_by(|a, b| {
                b.1.cmp(&a.1)
                    .then_with(|| b.0.created_at.cmp(&a.0.created_at))
            });
            let mut seen = std::collections::HashSet::new();
            options.retain(|(option, _)| seen.insert(option.path.clone()));
            options.sort_by(|a, b| b.0.created_at.cmp(&a.0.created_at));
            StageReuseOptions {
                stage: (*stage).to_string(),
                name: crate::model::stage_name(stage).to_string(),
                options: options.into_iter().map(|(option, _)| option).collect(),
            }
        })
        .collect()
}

impl Layout {
    fn new(paths: &HubPaths, meta: &RunMeta) -> Result<Self, String> {
        let run = paths.run_dir(&meta.catalog_hash, &meta.run_id);
        let reuse = resolve_reuse(paths, &meta.params)?;
        let new_board_value = run.join("board-value");
        let pairs_dir = reuse
            .board_pairs
            .clone()
            .unwrap_or_else(|| new_board_value.clone());
        let board_value = reuse
            .board_value
            .clone()
            .unwrap_or_else(|| new_board_value.clone());
        let demos = match &reuse.teacher_demos {
            Some(shards) => shards.clone(),
            None => demo_shards(&run, &meta.params),
        };
        let behavior_cloning = reuse
            .behavior_cloning
            .clone()
            .unwrap_or_else(|| run.join("behavior-cloning"));
        let recruit = reuse.recruit.clone().unwrap_or_else(|| run.join("recruit"));
        let new_full_game = run.join("full-game");
        let full_game = reuse
            .full_game
            .clone()
            .unwrap_or_else(|| new_full_game.clone());
        let snapshots = new_full_game.join("snapshots");
        let screen_eval = new_full_game.join("screen-eval");
        let best = new_full_game.join("best/deploy.safetensors");
        Ok(Self {
            run,
            new_board_value,
            pairs_dir,
            board_value,
            demos,
            behavior_cloning,
            recruit,
            new_full_game,
            full_game,
            snapshots,
            screen_eval,
            best,
        })
    }

    fn pairs(&self) -> PathBuf {
        self.pairs_dir.join("pairs.jsonl")
    }

    fn behavior_cloning_init(&self) -> PathBuf {
        self.board_value.join("deploy.safetensors")
    }

    fn behavior_cloning_out(&self) -> PathBuf {
        self.run.join("behavior-cloning")
    }

    fn recruit_out(&self) -> PathBuf {
        self.run.join("recruit")
    }

    fn full_game_out(&self) -> PathBuf {
        self.new_full_game.clone()
    }
}

/// 评测分级计划：全快照粗筛 → 前 k 复筛 → best 最终验收。
#[derive(Debug, Clone)]
pub struct EvalTierPlan {
    pub coarse_seeds: u32,
    pub screen_seeds: u32,
    pub top_k: usize,
    pub final_seeds: u32,
    pub anchors: Vec<String>,
    pub seat_strategy_specs: Vec<String>,
    pub common: Vec<String>,
    /// 粗筛候选：全部中途快照与训练终点（显式列出）。
    pub coarse_checkpoints: Vec<PathBuf>,
    /// 粗筛输出目录（`eval.json` 落这里）。
    pub snapshots_dir: PathBuf,
    /// 复筛输出目录。
    pub screen_dir: PathBuf,
    /// 最终验收输出目录（`eval.json` 落这里）。
    pub full_game_dir: PathBuf,
    /// 最佳检查点复制目标。
    pub best_path: PathBuf,
    /// 跨 run 评测缓存目录（`train-data/<卡表指纹>/eval-cache`）。
    pub cache_dir: PathBuf,
}

pub fn eval_tier_plan(paths: &HubPaths, meta: &RunMeta) -> Result<EvalTierPlan, String> {
    let layout = Layout::new(paths, meta)?;
    let params = &meta.params;
    let seat_strategy_specs = crate::model::parse_seat_strategies(&params.seat_strategies)?;
    let mut common = Vec::new();
    if params.ablate_features {
        common.push("--ablate-features".to_string());
        common.push("on".to_string());
    }
    let coarse_checkpoints = snapshot_checkpoints(&layout);
    if coarse_checkpoints.is_empty() {
        return Err("没有可用于评测的检查点（快照与训练终点都不存在）".to_string());
    }
    Ok(EvalTierPlan {
        coarse_seeds: params.eval_coarse_seeds,
        screen_seeds: params.eval_screen_seeds,
        top_k: params.eval_top_k.max(1) as usize,
        final_seeds: params.seeds,
        anchors: params.anchors.clone(),
        seat_strategy_specs,
        common,
        coarse_checkpoints,
        snapshots_dir: layout.snapshots,
        screen_dir: layout.screen_eval,
        full_game_dir: layout.new_full_game,
        best_path: layout.best,
        cache_dir: paths.catalog_runs(&meta.catalog_hash).join("eval-cache"),
    })
}

fn eval_extra(
    dir: &Path,
    seeds: u32,
    anchors: &[String],
    checkpoints: &[PathBuf],
    plan: &EvalTierPlan,
    resume: bool,
) -> Vec<String> {
    let string = |path: &Path| path.display().to_string();
    let mut extra = vec![
        "--dir".into(),
        string(dir),
        "--seeds".into(),
        seeds.to_string(),
    ];
    for anchor in anchors {
        extra.push("--anchor".into());
        extra.push(anchor.clone());
    }
    for path in checkpoints {
        extra.push("--checkpoint".into());
        extra.push(string(path));
    }
    for spec in &plan.seat_strategy_specs {
        extra.push("--seat-strategy".into());
        extra.push(spec.clone());
    }
    extra.push("--eval-cache".into());
    extra.push(plan.cache_dir.display().to_string());
    if resume {
        extra.push("--resume".into());
    }
    extra
}

/// 粗筛命令：全部快照与训练终点，100 种子启发式。
pub fn coarse_eval_command(plan: &EvalTierPlan, resume: bool) -> Vec<String> {
    let anchors = vec!["heuristic".to_string()];
    let extra = eval_extra(
        &plan.snapshots_dir,
        plan.coarse_seeds,
        &anchors,
        &plan.coarse_checkpoints,
        plan,
        resume,
    );
    with_args("eval", extra, &plan.common)
}

/// 复筛命令：粗筛前 k 个检查点，300 种子启发式，选出 best 并复制。
pub fn screen_eval_command(
    plan: &EvalTierPlan,
    checkpoints: &[PathBuf],
    resume: bool,
) -> Vec<String> {
    let anchors = vec!["heuristic".to_string()];
    let mut extra = eval_extra(
        &plan.screen_dir,
        plan.screen_seeds,
        &anchors,
        checkpoints,
        plan,
        resume,
    );
    extra.push("--copy-best-to".into());
    extra.push(plan.best_path.display().to_string());
    with_args("eval", extra, &plan.common)
}

/// 最终验收命令：best 检查点，2000 种子 × 全部锚点，写逐局明细。
pub fn final_eval_command(plan: &EvalTierPlan, checkpoint: &Path, resume: bool) -> Vec<String> {
    let mut extra = eval_extra(
        &plan.full_game_dir,
        plan.final_seeds,
        &plan.anchors,
        &[checkpoint.to_path_buf()],
        plan,
        resume,
    );
    extra.push("--detail-out".into());
    extra.push(
        plan.full_game_dir
            .join("eval-games.jsonl")
            .display()
            .to_string(),
    );
    with_args("eval", extra, &plan.common)
}

fn eval_checkpoint_rows(eval_json: &Path) -> Result<Vec<Value>, String> {
    let data = read_json::<Value>(eval_json)?;
    data.get("checkpoints")
        .and_then(Value::as_array)
        .cloned()
        .ok_or_else(|| format!("评测输出缺少 checkpoints：{}", eval_json.display()))
}

/// 从评测输出按平均名次升序取前 `top_k` 个检查点。
pub fn top_eval_checkpoints(eval_json: &Path, top_k: usize) -> Result<Vec<PathBuf>, String> {
    let rows = eval_checkpoint_rows(eval_json)?;
    let mut ranked: Vec<(f64, PathBuf)> = rows
        .iter()
        .filter_map(|row| {
            let path = PathBuf::from(row.get("path")?.as_str()?);
            let placement = row
                .get("report")
                .and_then(|report| report.get("mean_placement"))
                .and_then(Value::as_f64)
                .unwrap_or(f64::MAX);
            Some((placement, path))
        })
        .collect();
    if ranked.is_empty() {
        return Err(format!("评测输出里没有检查点结果：{}", eval_json.display()));
    }
    ranked.sort_by(|left, right| {
        left.0
            .partial_cmp(&right.0)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    Ok(ranked
        .into_iter()
        .take(top_k.max(1))
        .map(|(_, path)| path)
        .collect())
}

/// 从评测输出取最佳检查点（优先 `best` 字段，其次平均名次最低）。
pub fn best_eval_checkpoint(eval_json: &Path) -> Result<PathBuf, String> {
    let data = read_json::<Value>(eval_json)?;
    if let Some(best) = data.get("best").and_then(Value::as_str) {
        return Ok(PathBuf::from(best));
    }
    top_eval_checkpoints(eval_json, 1)?
        .pop()
        .ok_or_else(|| format!("评测输出没有最佳检查点：{}", eval_json.display()))
}

/// 把粗筛与复筛结果并入最终 `eval.json` 的 `tiers` 字段。
pub fn attach_eval_tiers(
    final_eval: &Path,
    coarse_eval: &Path,
    screen_eval: &Path,
    top_k: usize,
    selected: &[PathBuf],
) -> Result<(), String> {
    let mut value = read_json::<Value>(final_eval)?;
    let coarse = read_json::<Value>(coarse_eval)?;
    let screen = read_json::<Value>(screen_eval)?;
    let tier = |doc: &Value| {
        serde_json::json!({
            "seeds": doc.get("seeds").cloned().unwrap_or(Value::Null),
            "checkpoints": doc
                .get("checkpoints")
                .cloned()
                .unwrap_or_else(|| Value::Array(Vec::new())),
            "best": doc.get("best").cloned().unwrap_or(Value::Null),
        })
    };
    let mut coarse_tier = tier(&coarse);
    coarse_tier["top_k"] = serde_json::json!(top_k);
    coarse_tier["selected"] = serde_json::json!(
        selected
            .iter()
            .map(|path| path.display().to_string())
            .collect::<Vec<_>>()
    );
    value["tiers"] = serde_json::json!({
        "coarse": coarse_tier,
        "screen": tier(&screen),
    });
    crate::run_dir::write_json_atomic(final_eval, &value)
}

/// 粗筛候选：各快照目录下的权重，外加训练终点（完整对局复用时取旧 run）。
fn snapshot_checkpoints(layout: &Layout) -> Vec<PathBuf> {
    let mut checkpoints = Vec::new();
    let snapshots = layout.full_game.join("snapshots");
    if let Ok(entries) = fs::read_dir(&snapshots) {
        let mut dirs: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
        dirs.sort();
        for dir in dirs {
            let candidate = dir.join("deploy.safetensors");
            if candidate.is_file() {
                checkpoints.push(candidate);
            }
        }
    }
    let final_weights = layout.full_game.join("deploy.safetensors");
    if final_weights.is_file() {
        checkpoints.push(final_weights);
    }
    checkpoints
}

/// 教师演示分片路径：`demos-0.bin ...`。
pub fn demo_shards(run: &Path, params: &RunParams) -> Vec<PathBuf> {
    if params.demo_episodes == 0 || params.demo_shard_episodes == 0 {
        return Vec::new();
    }
    let count = params.demo_episodes.div_ceil(params.demo_shard_episodes);
    (0..count)
        .map(|index| run.join(format!("demos-{index}.bin")))
        .collect()
}

/// 解析一行 `进度[标签]：完成/总数 单位（说明）`；说明可缺省。
pub fn parse_progress_line(line: &str) -> Option<(&str, u64, u64, &str, Option<&str>)> {
    let rest = line.trim().strip_prefix("进度[")?;
    let (label, rest) = rest.split_once("]：")?;
    let (counts, rest) = rest.split_once(' ')?;
    let (done, total) = counts.split_once('/')?;
    let done = done.parse().ok()?;
    let total = total.parse().ok()?;
    let (unit, detail) = match rest.split_once('（') {
        Some((unit, detail)) => (unit, Some(detail.strip_suffix('）')?)),
        None => (rest, None),
    };
    if label.is_empty() || unit.is_empty() {
        return None;
    }
    Some((label, done, total, unit, detail))
}

/// 各阶段在进度行里使用的标签。
fn progress_label(key: &str) -> Option<&'static str> {
    match key {
        "board-pairs" => Some("棋盘对"),
        "board-value" => Some("棋盘估值"),
        "teacher-demos" => Some("教师演示"),
        "behavior-cloning" => Some("行为克隆"),
        "recruit" => Some("单座位构筑"),
        "full-game" => Some("八人完整对局"),
        "eval" => Some("评测"),
        _ => None,
    }
}

/// 运行中阶段的实时进度：教师演示按已落盘分片计数，其余取日志里最后一条
/// 对应标签的进度行。已完成、跳过或失败阶段返回 `None`。
pub fn stage_progress(
    paths: &HubPaths,
    meta: &RunMeta,
    key: &str,
    state: &StageState,
) -> Option<StageProgress> {
    if state.status != StageStatus::Running {
        return None;
    }
    let run_dir = paths.run_dir(&meta.catalog_hash, &meta.run_id);
    if key == "teacher-demos" {
        let shards = demo_shards(&run_dir, &meta.params);
        if shards.is_empty() {
            return None;
        }
        let mut done_episodes = 0u64;
        let mut done_shards = 0u64;
        let shard_episodes = u64::from(meta.params.demo_shard_episodes);
        for shard in &shards {
            if shard.is_file() && shard.metadata().map(|info| info.len() > 0).unwrap_or(false) {
                done_shards += 1;
                let remaining = u64::from(meta.params.demo_episodes).saturating_sub(done_episodes);
                done_episodes += shard_episodes.min(remaining);
            }
        }
        return Some(StageProgress {
            done: done_episodes,
            total: u64::from(meta.params.demo_episodes),
            unit: "局".to_string(),
            detail: Some(format!("分片 {done_shards}/{}", shards.len())),
        });
    }
    let label = progress_label(key)?;
    let log = crate::run_dir::meta_log_path(paths, meta);
    let tail = crate::log_tail::tail(&log, 400);
    tail.lines()
        .rev()
        .filter_map(parse_progress_line)
        .find(|(line_label, ..)| *line_label == label)
        .map(|(_, done, total, unit, detail)| StageProgress {
            done,
            total,
            unit: unit.to_string(),
            detail: detail.map(str::to_string),
        })
}

/// 读取行为克隆阶段收尾写入的门槛选择；`stages/behavior-cloning.json` 的 `gate` 记录选择。
pub fn read_gate(paths: &HubPaths, meta: &RunMeta) -> Option<GateChoice> {
    let path = paths
        .run_dir(&meta.catalog_hash, &meta.run_id)
        .join("stages/behavior-cloning.json");
    let data = fs::read(path).ok()?;
    let value: Value = serde_json::from_slice(&data).ok()?;
    match value.get("gate")?.as_str()? {
        "behavior-cloning" => Some(GateChoice::BehaviorCloning),
        "board-value" => Some(GateChoice::BoardValue),
        _ => None,
    }
}

/// 门槛选择：优先取行为克隆阶段收尾记录的结果；行为克隆被复用跳过时按汇总现算。
pub fn gate_choice(paths: &HubPaths, meta: &RunMeta) -> Result<GateChoice, String> {
    if let Some(choice) = read_gate(paths, meta) {
        return Ok(choice);
    }
    let behavior_cloning_available = meta.params.stage_selected("behavior-cloning")
        || meta.params.reuse.source("behavior-cloning").is_some();
    if !behavior_cloning_available {
        return Ok(GateChoice::BoardValue);
    }
    evaluate_gate(paths, meta)
}

/// 判定行为克隆门槛；读不到汇总文件时报错，避免静默选错初始化。
///
/// 行为克隆复用时读旧 run 的汇总，门槛口径不变。
pub fn evaluate_gate(paths: &HubPaths, meta: &RunMeta) -> Result<GateChoice, String> {
    let layout = Layout::new(paths, meta)?;
    let summary = layout.behavior_cloning.join("behavior-cloning.json");
    let data = fs::read(&summary)
        .map_err(|error| format!("读取行为克隆汇总失败 {}：{error}", summary.display()))?;
    let value: Value = serde_json::from_slice(&data)
        .map_err(|error| format!("解析行为克隆汇总失败 {}：{error}", summary.display()))?;
    let kind = value
        .get("validation_kind_accuracy")
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    let top1 = value
        .get("validation_top1_accuracy")
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    let baseline = value
        .get("validation_random_baseline")
        .and_then(Value::as_f64)
        .unwrap_or(0.043);
    if kind >= 0.70 || top1 >= 3.0 * baseline {
        Ok(GateChoice::BehaviorCloning)
    } else {
        Ok(GateChoice::BoardValue)
    }
}

/// 阶段内续训需要的进度与检查点；缺少时返回可读错误。
///
/// 全部阶段都支持阶段内续训：有检查点的阶段检查文件是否存在，教师演示以已完成分片作为断点。
pub fn resume_ready(run_dir: &Path, key: &str) -> Result<(), String> {
    let stage_name = crate::model::stage_name(key);
    let missing = |detail: &str| -> Result<(), String> {
        Err(format!(
            "「{stage_name}」阶段还没有可续训的{detail}；请选择「重跑本阶段」"
        ))
    };
    let require = |path: PathBuf, label: &str| -> Result<(), String> {
        if path.is_file() {
            Ok(())
        } else {
            missing(label)
        }
    };
    match key {
        "board-pairs" => require(
            run_dir.join("board-value").join("pairs-progress.json"),
            "采样进度记录",
        ),
        "board-value" => {
            require(
                run_dir.join("board-value").join("checkpoint.safetensors"),
                "检查点",
            )?;
            require(
                run_dir.join("board-value").join("progress.json"),
                "进度记录",
            )
        }
        "teacher-demos" => {
            let has_shard = fs::read_dir(run_dir)
                .map(|entries| {
                    entries.flatten().any(|entry| {
                        let name = entry.file_name().to_string_lossy().to_string();
                        name.starts_with("demos-")
                            && name.ends_with(".bin")
                            && entry.metadata().is_ok_and(|meta| meta.len() > 0)
                    })
                })
                .unwrap_or(false);
            if has_shard {
                Ok(())
            } else {
                missing("演示分片")
            }
        }
        "behavior-cloning" => {
            require(
                run_dir
                    .join("behavior-cloning")
                    .join("checkpoint.safetensors"),
                "检查点",
            )?;
            require(
                run_dir.join("behavior-cloning").join("progress.json"),
                "进度记录",
            )
        }
        "recruit" => {
            require(
                run_dir
                    .join("recruit")
                    .join("run")
                    .join("checkpoint.safetensors"),
                "检查点",
            )?;
            require(
                run_dir.join("recruit").join("run").join("progress.json"),
                "进度记录",
            )
        }
        "full-game" => {
            require(
                run_dir
                    .join("full-game")
                    .join("run")
                    .join("checkpoint.safetensors"),
                "检查点",
            )?;
            require(
                run_dir.join("full-game").join("run").join("progress.json"),
                "进度记录",
            )
        }
        "eval" => {
            let markers = [
                run_dir.join("full-game/eval-progress.json"),
                run_dir.join("full-game/screen-eval/eval-progress.json"),
                run_dir.join("full-game/snapshots/eval-progress.json"),
            ];
            if markers.iter().any(|path| path.is_file()) {
                Ok(())
            } else {
                missing("评测进度记录")
            }
        }
        other => Err(format!("未知阶段：{other}")),
    }
}

/// 单座位构筑的初始化权重：按门槛选择行为克隆或棋盘估值，并解析复用来源。
pub fn gate_init_path(
    paths: &HubPaths,
    meta: &RunMeta,
    choice: GateChoice,
) -> Result<PathBuf, String> {
    let layout = Layout::new(paths, meta)?;
    Ok(match choice {
        GateChoice::BehaviorCloning => layout.behavior_cloning.join("deploy.safetensors"),
        GateChoice::BoardValue => layout.behavior_cloning_init(),
    })
}

/// 拼装某阶段的执行动作；`init` 是单座位构筑的初始化权重，`resume` 为真时
/// 给支持续训的阶段加 `--resume`（由编排器保证只在阶段内续训的起始阶段使用）。
pub fn stage_action(
    paths: &HubPaths,
    meta: &RunMeta,
    key: &str,
    init: Option<&Path>,
    resume: bool,
) -> Result<StageAction, String> {
    let layout = Layout::new(paths, meta)?;
    let params = &meta.params;
    let seat_strategy_specs = crate::model::parse_seat_strategies(&params.seat_strategies)?;
    let shaping = crate::model::parse_shapings(&params.shaping)?;
    if !params.kl_coef.is_finite() || params.kl_coef < 0.0 {
        return Err(format!("kl_coef 必须为非负有限数：{}", params.kl_coef));
    }
    let reference_weights = layout.behavior_cloning.join("deploy.safetensors");
    let mut common = Vec::new();
    if params.ablate_features {
        common.push("--ablate-features".to_string());
        common.push("on".to_string());
    }
    let resume_flag = |args: &mut Vec<String>| {
        if resume {
            args.push("--resume".into());
        }
    };
    let string = |path: &Path| path.display().to_string();

    match key {
        "board-pairs" => {
            let mut args = vec![
                "--out".into(),
                string(&layout.new_board_value.join("pairs.jsonl")),
                "--games".into(),
                params.games.to_string(),
                "--seed".into(),
                params.seed.to_string(),
            ];
            resume_flag(&mut args);
            Ok(StageAction::Run(with_args("board-pairs", args, &common)))
        }
        "board-value" => {
            let mut args = vec![
                "--pairs".into(),
                string(&layout.pairs()),
                "--out-dir".into(),
                string(&layout.new_board_value),
                "--seed".into(),
                params.seed.to_string(),
            ];
            resume_flag(&mut args);
            Ok(StageAction::Run(with_args("train-board-value", args, &[])))
        }
        "teacher-demos" => {
            let shards = demo_shards(&layout.run, params);
            if shards.is_empty() {
                return Err("教师演示参数无效：局数与分片局数必须为正".to_string());
            }
            let mut commands = Vec::with_capacity(shards.len());
            let mut offset = 0u32;
            for shard in &shards {
                let count = params
                    .demo_shard_episodes
                    .min(params.demo_episodes - offset);
                commands.push(with_args(
                    "teacher-demos",
                    vec![
                        "--out".into(),
                        string(shard),
                        "--episodes".into(),
                        count.to_string(),
                        "--episode-offset".into(),
                        offset.to_string(),
                        "--seed".into(),
                        params.seed.to_string(),
                    ],
                    &common,
                ));
                offset += count;
            }
            Ok(StageAction::RunMany(commands))
        }
        "behavior-cloning" => {
            let demos: Vec<String> = layout.demos.iter().map(|path| string(path)).collect();
            if demos.is_empty() {
                return Err("行为克隆缺少教师演示分片参数".to_string());
            }
            let mut args: Vec<String> = vec!["train-behavior-cloning".into(), "--demos".into()];
            args.extend(demos);
            args.extend([
                "--init".into(),
                string(&layout.behavior_cloning_init()),
                "--out".into(),
                string(&layout.behavior_cloning_out()),
                "--epochs".into(),
                params.behavior_cloning_epochs.to_string(),
                "--seed".into(),
                params.seed.to_string(),
            ]);
            resume_flag(&mut args);
            Ok(StageAction::Run(args))
        }
        "recruit" => {
            let init = init.ok_or_else(|| "单座位构筑缺少初始化权重".to_string())?;
            let mut args = vec![
                "--out-dir".into(),
                string(&layout.recruit_out()),
                "--seed".into(),
                params.seed.to_string(),
                "--episodes".into(),
                params.episodes.to_string(),
                "--batch-episodes".into(),
                params.batch_episodes.to_string(),
                "--eval-seeds".into(),
                params.recruit_eval_seeds.to_string(),
                "--distribution".into(),
                params.recruit_distribution.to_string(),
                "--holdout-ratio".into(),
                format!(
                    "{:.3}",
                    f64::from(params.recruit_holdout_percent.min(100)) / 100.0
                ),
                "--snapshot-eval-seeds".into(),
                params.recruit_snapshot_eval_seeds.to_string(),
                "--combat-samples".into(),
                params.recruit_combat_samples.to_string(),
                "--reward-shape".into(),
                params.recruit_reward_shape.as_str().into(),
                "--hero-mode".into(),
                params.recruit_hero_mode.as_str().into(),
                "--pairs".into(),
                string(&layout.pairs()),
                "--board-value".into(),
                string(init),
            ];
            if params.recruit_snapshot_every > 0 {
                args.push("--snapshot-every".into());
                args.push(params.recruit_snapshot_every.to_string());
            }
            if params.recruit_eval_every > 0 {
                args.push("--eval-every".into());
                args.push(params.recruit_eval_every.to_string());
            }
            resume_flag(&mut args);
            Ok(StageAction::Run(with_args("train-recruit", args, &common)))
        }
        "full-game" => {
            if params.shaping.contains(&crate::model::Shaping::Guide)
                && params
                    .build_guide
                    .as_deref()
                    .map(str::trim)
                    .is_none_or(str::is_empty)
            {
                return Err("势函数包含 guide 时必须配置构筑指引".to_string());
            }
            let actor_init = match params.full_game_init {
                crate::model::FullGameInit::Recruit => layout.recruit.join("deploy.safetensors"),
                crate::model::FullGameInit::BehaviorCloning => {
                    layout.behavior_cloning.join("deploy.safetensors")
                }
                crate::model::FullGameInit::BoardValue => {
                    layout.board_value.join("deploy.safetensors")
                }
            };
            if !params.recruit_mix.is_finite() || !(0.0..=1.0).contains(&params.recruit_mix) {
                return Err(format!(
                    "recruit_mix 必须在 0 到 1 之间：{}",
                    params.recruit_mix
                ));
            }
            let mut args = vec![
                "--out-dir".into(),
                string(&layout.full_game_out()),
                "--seed".into(),
                params.seed.to_string(),
                "--episodes".into(),
                params.full_game_episodes.to_string(),
                "--batch-episodes".into(),
                params.batch_episodes.to_string(),
                "--pairs".into(),
                string(&layout.pairs()),
                "--board-value".into(),
                string(&layout.board_value),
                "--recruit".into(),
                string(&actor_init),
                "--recruit-mix".into(),
                params.recruit_mix.to_string(),
                "--detail-out".into(),
                string(&layout.new_full_game.join("train-games.jsonl")),
                "--shaping".into(),
                shaping.clone(),
            ];
            if params.kl_coef > 0.0 {
                args.push("--reference-weights".into());
                args.push(string(&reference_weights));
                args.push("--kl-coef".into());
                args.push(params.kl_coef.to_string());
            }
            if let Some(raw) = params
                .build_guide
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
            {
                let candidate = Path::new(raw);
                let path = if candidate.is_absolute() {
                    candidate.to_path_buf()
                } else {
                    paths.repo_root.join(candidate)
                };
                require_file(&path, "构筑指引")?;
                args.push("--build-guide".into());
                args.push(string(&path));
            }
            for spec in &seat_strategy_specs {
                args.push("--seat-strategy".into());
                args.push(spec.clone());
            }
            resume_flag(&mut args);
            Ok(StageAction::Run(with_args(
                "train-full-game",
                args,
                &common,
            )))
        }
        other => Err(format!("未知阶段：{other}")),
    }
}

fn with_args(subcommand: &str, mut args: Vec<String>, common: &[String]) -> Vec<String> {
    let mut all = vec![subcommand.to_string()];
    all.append(&mut args);
    all.extend(common.iter().cloned());
    all
}

/// 阶段重跑前清理该阶段的运行目录与明细文件；保留更早阶段的产物。
pub fn clean_stage(run_dir: &Path, key: &str) -> Result<(), String> {
    let remove = |path: PathBuf| -> Result<(), String> {
        match fs::remove_dir_all(&path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(format!("清理 {} 失败：{error}", path.display())),
        }
    };
    let remove_file = |path: PathBuf| -> Result<(), String> {
        match fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(format!("清理 {} 失败：{error}", path.display())),
        }
    };
    match key {
        "board-pairs" => {
            remove(run_dir.join("board-value"))?;
        }
        "board-value" => {
            // 保留上一阶段的 `pairs.jsonl` 与 `obs.bin`，只清本阶段产物。
            for name in [
                "board-value.json",
                "deploy.safetensors",
                "manifest.json",
                "metrics.jsonl",
                "checkpoint.safetensors",
                "best.safetensors",
                "progress.json",
                "pairs-progress.json",
            ] {
                remove_file(run_dir.join("board-value").join(name))?;
            }
            remove(run_dir.join("board-value").join("pairs-batches"))?;
        }
        "teacher-demos" => {
            for entry in fs::read_dir(run_dir)
                .map_err(|error| error.to_string())?
                .flatten()
            {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with("demos-") && name.ends_with(".bin") {
                    remove_file(entry.path())?;
                }
            }
        }
        "behavior-cloning" => remove(run_dir.join("behavior-cloning"))?,
        "recruit" => remove(run_dir.join("recruit"))?,
        "full-game" => {
            remove(run_dir.join("full-game"))?;
        }
        "eval" => {
            remove_file(run_dir.join("full-game/eval.json"))?;
            remove_file(run_dir.join("full-game/eval-games.jsonl"))?;
            remove_file(run_dir.join("full-game/eval-progress.json"))?;
            remove(run_dir.join("full-game/screen-eval"))?;
            remove_file(run_dir.join("full-game/snapshots/eval.json"))?;
            remove_file(run_dir.join("full-game/snapshots/eval-games.jsonl"))?;
            remove_file(run_dir.join("full-game/snapshots/eval-progress.json"))?;
            remove(run_dir.join("full-game/best"))?;
            remove_file(run_dir.join("report.md"))?;
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::run_dir::new_meta;

    fn meta() -> RunMeta {
        new_meta(&HubPaths::new("/repo"), "run-1", RunParams::default())
    }

    #[test]
    fn stage_action_passes_resume_only_when_requested() {
        let paths = HubPaths::new("/repo");
        let meta = meta();
        let StageAction::Run(args) = stage_action(&paths, &meta, "full-game", None, true).unwrap()
        else {
            panic!("full-game 应为进程阶段");
        };
        assert!(args.iter().any(|arg| arg == "--resume"));
        let StageAction::Run(args) = stage_action(&paths, &meta, "full-game", None, false).unwrap()
        else {
            panic!("full-game 应为进程阶段");
        };
        assert!(!args.iter().any(|arg| arg == "--resume"));
        let init = Path::new("/repo/board-value/deploy.safetensors");
        let StageAction::Run(args) =
            stage_action(&paths, &meta, "recruit", Some(init), true).unwrap()
        else {
            panic!("recruit 应为进程阶段");
        };
        assert!(args.iter().any(|arg| arg == "--resume"));
        // 其余可续阶段同样透传 `--resume`；教师演示以分片为断点，不传该参数。
        for key in ["board-pairs", "board-value", "behavior-cloning"] {
            let action = stage_action(&paths, &meta, key, None, true).unwrap();
            let args = match action {
                StageAction::Run(args) => args,
                other => panic!("{key} 应为进程阶段：{other:?}"),
            };
            assert!(
                args.iter().any(|arg| arg == "--resume"),
                "{key} 续训应传 --resume"
            );
        }
        let StageAction::RunMany(commands) =
            stage_action(&paths, &meta, "teacher-demos", None, true).unwrap()
        else {
            panic!("teacher-demos 应为分片阶段");
        };
        assert!(
            commands
                .iter()
                .all(|args| !args.iter().any(|arg| arg == "--resume")),
            "教师演示续训按已有分片跳过，不传 --resume"
        );
    }

    #[test]
    fn resume_ready_accepts_all_stages_with_expected_markers() {
        let dir = std::env::temp_dir().join(format!(
            "train-orchestrator-resume-ready-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("时钟")
                .as_nanos()
        ));
        fs::create_dir_all(&dir).expect("创建目录");
        // 缺进度时给出可读错误。
        for key in [
            "board-pairs",
            "board-value",
            "teacher-demos",
            "behavior-cloning",
            "recruit",
            "full-game",
            "eval",
        ] {
            let error = resume_ready(&dir, key).expect_err(key);
            assert!(error.contains("请选择「重跑本阶段」"), "{key}: {error}");
        }
        let touch = |rel: &str| {
            let path = dir.join(rel);
            fs::create_dir_all(path.parent().expect("父目录")).expect("创建父目录");
            fs::write(&path, b"x").expect("写文件");
        };
        touch("board-value/pairs-progress.json");
        assert!(resume_ready(&dir, "board-pairs").is_ok());
        touch("board-value/checkpoint.safetensors");
        touch("board-value/progress.json");
        assert!(resume_ready(&dir, "board-value").is_ok());
        touch("demos-0.bin");
        assert!(resume_ready(&dir, "teacher-demos").is_ok());
        touch("behavior-cloning/checkpoint.safetensors");
        touch("behavior-cloning/progress.json");
        assert!(resume_ready(&dir, "behavior-cloning").is_ok());
        touch("recruit/run/checkpoint.safetensors");
        touch("recruit/run/progress.json");
        assert!(resume_ready(&dir, "recruit").is_ok());
        touch("full-game/run/checkpoint.safetensors");
        touch("full-game/run/progress.json");
        assert!(resume_ready(&dir, "full-game").is_ok());
        touch("full-game/snapshots/eval-progress.json");
        assert!(resume_ready(&dir, "eval").is_ok());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn recruit_action_passes_experiment_params() {
        let paths = HubPaths::new("/repo");
        let meta = meta();
        let init = Path::new("/repo/board-value/deploy.safetensors");
        let StageAction::Run(args) =
            stage_action(&paths, &meta, "recruit", Some(init), false).unwrap()
        else {
            panic!("recruit 应为进程阶段");
        };
        let joined = args.join(" ");
        for expected in [
            "--distribution 2000",
            "--holdout-ratio 0.200",
            "--snapshot-eval-seeds 100",
            "--combat-samples 1",
            "--reward-shape binary",
            "--hero-mode uniform",
        ] {
            assert!(
                joined.contains(expected),
                "{expected} 未传给 train-recruit：{joined}"
            );
        }
        assert!(
            !joined.contains("--snapshot-every"),
            "0 表示关闭，不应传快照间隔"
        );
        assert!(
            !joined.contains("--eval-every"),
            "0 表示关闭，不应传评测间隔"
        );
    }

    #[test]
    fn full_game_passes_build_guide_when_configured() {
        let dir = tempfile::tempdir().unwrap();
        let guide = dir.path().join("build-guide.json");
        fs::write(&guide, "{}").unwrap();
        let paths = HubPaths::new(dir.path());
        let params = RunParams {
            build_guide: Some(guide.display().to_string()),
            ..RunParams::default()
        };
        let meta = new_meta(&paths, "run-1", params);
        let StageAction::Run(args) = stage_action(&paths, &meta, "full-game", None, false).unwrap()
        else {
            panic!("full-game 应为进程阶段");
        };
        assert!(
            args.windows(2)
                .any(|pair| pair[0] == "--build-guide" && pair[1] == guide.display().to_string())
        );

        let mut missing = meta.clone();
        missing.params.build_guide = Some(dir.path().join("missing.json").display().to_string());
        let error = stage_action(&paths, &missing, "full-game", None, false).unwrap_err();
        assert!(error.contains("构筑指引"), "{error}");

        let mut without_guide = meta;
        without_guide.params.build_guide = None;
        without_guide.params.shaping = vec![crate::model::Shaping::Guide];
        let error = stage_action(&paths, &without_guide, "full-game", None, false).unwrap_err();
        assert!(error.contains("构筑指引"), "{error}");
    }

    #[test]
    fn kl_prior_only_applies_to_full_game() {
        let paths = HubPaths::new("/repo");
        let meta = meta();
        let init = Path::new("/repo/board-value/deploy.safetensors");
        let StageAction::Run(args) =
            stage_action(&paths, &meta, "recruit", Some(init), false).unwrap()
        else {
            panic!("recruit 应为进程阶段");
        };
        assert!(
            !args.iter().any(|arg| arg == "--kl-coef"),
            "recruit 不加经济动作下限惩罚：{args:?}"
        );
        assert!(!args.iter().any(|arg| arg == "--reference-weights"));

        let StageAction::Run(args) = stage_action(&paths, &meta, "full-game", None, false).unwrap()
        else {
            panic!("full-game 应为进程阶段");
        };
        assert!(args.windows(2).any(|pair| pair == ["--kl-coef", "0.03"]));
        assert!(args.windows(2).any(|pair| pair[0] == "--reference-weights"
            && pair[1].ends_with("behavior-cloning/deploy.safetensors")));

        let mut disabled = meta;
        disabled.params.kl_coef = 0.0;
        let StageAction::Run(args) =
            stage_action(&paths, &disabled, "full-game", None, false).unwrap()
        else {
            panic!("full-game 应为进程阶段");
        };
        assert!(!args.iter().any(|arg| arg == "--kl-coef"));
        assert!(!args.iter().any(|arg| arg == "--reference-weights"));
    }

    #[test]
    fn full_game_passes_selected_shaping() {
        let paths = HubPaths::new("/repo");
        let mut meta = meta();
        let StageAction::Run(args) = stage_action(&paths, &meta, "full-game", None, false).unwrap()
        else {
            panic!("full-game 应为进程阶段");
        };
        let shaping = args
            .windows(2)
            .find(|pair| pair[0] == "--shaping")
            .map(|pair| pair[1].clone());
        assert_eq!(shaping.as_deref(), Some("enhanced,rule"));

        meta.params.shaping = vec![crate::model::Shaping::Rule];
        let StageAction::Run(args) = stage_action(&paths, &meta, "full-game", None, false).unwrap()
        else {
            panic!("full-game 应为进程阶段");
        };
        let shaping = args
            .windows(2)
            .find(|pair| pair[0] == "--shaping")
            .map(|pair| pair[1].clone());
        assert_eq!(shaping.as_deref(), Some("rule"));

        meta.params.shaping = vec![];
        let error =
            stage_action(&paths, &meta, "full-game", None, false).expect_err("空势函数列表应报错");
        assert!(error.contains("势函数列表为空"), "{error}");
    }

    /// 旧 `run-meta.json` 的单个字符串 `shaping` 仍可读，按单元素列表处理。
    #[test]
    fn legacy_single_shaping_string_deserializes() {
        let legacy: RunParams = serde_json::from_value(serde_json::json!({
            "seed": 3,
            "shaping": "rule",
        }))
        .expect("旧 run-meta 应能读取");
        assert_eq!(legacy.shaping, vec![crate::model::Shaping::Rule]);

        let current: RunParams = serde_json::from_value(serde_json::json!({
            "shaping": ["enhanced", "learned"],
        }))
        .expect("列表格式应能读取");
        assert_eq!(
            current.shaping,
            vec![
                crate::model::Shaping::Enhanced,
                crate::model::Shaping::Learned
            ]
        );
        assert_eq!(
            crate::model::parse_shapings(&current.shaping).expect("规范化"),
            "enhanced,learned"
        );
        assert_eq!(
            RunParams::default().shaping,
            vec![crate::model::Shaping::Enhanced, crate::model::Shaping::Rule]
        );
    }

    #[test]
    fn default_seat_strategies_cover_all_eight_seats() {
        let params = RunParams::default();
        assert_eq!(
            params.seat_strategies,
            vec![
                "0=current",
                "1=current",
                "2=current",
                "3=heuristic",
                "4=league",
                "5=league",
                "6=league",
                "7=league"
            ]
        );
        assert_eq!(
            crate::model::parse_seat_strategies(&params.seat_strategies)
                .expect("默认座位策略应合法"),
            params.seat_strategies
        );
    }

    #[test]
    fn eval_passes_anchors_and_detail() {
        let dir = tempfile::tempdir().unwrap();
        let paths = HubPaths::new(dir.path());
        let meta = meta();
        let run = paths.run_dir(&meta.catalog_hash, "run-1");
        fs::create_dir_all(run.join("full-game")).unwrap();
        fs::write(run.join("full-game/deploy.safetensors"), b"y").unwrap();
        let plan = eval_tier_plan(&paths, &meta).unwrap();
        let args = final_eval_command(&plan, &plan.best_path, false);
        assert!(args.iter().any(|arg| arg == "--detail-out"));
        assert_eq!(
            args.iter().filter(|arg| *arg == "--anchor").count(),
            meta.params.anchors.len()
        );
    }

    #[test]
    fn seat_strategies_pass_through_to_full_game_and_eval() {
        let paths = HubPaths::new("/repo");
        let mut meta = meta();
        meta.params.seat_strategies = vec![
            "1=heuristic".to_string(),
            "2=weak_greedy,current".to_string(),
            "7=random".to_string(),
        ];
        let StageAction::Run(args) = stage_action(&paths, &meta, "full-game", None, false).unwrap()
        else {
            panic!("full-game 应为进程阶段");
        };
        let specs: Vec<&str> = args
            .windows(2)
            .filter(|pair| pair[0] == "--seat-strategy")
            .map(|pair| pair[1].as_str())
            .collect();
        assert_eq!(
            specs,
            vec!["1=heuristic", "2=weak_greedy,current", "7=random"],
            "full-game 应透传规范化的座位策略"
        );

        // 评测分级三段命令同样透传座位策略。
        let dir = tempfile::tempdir().unwrap();
        let eval_paths = HubPaths::new(dir.path());
        let run = eval_paths.run_dir(&meta.catalog_hash, "run-1");
        fs::create_dir_all(run.join("full-game")).unwrap();
        fs::write(run.join("full-game/deploy.safetensors"), b"y").unwrap();
        let plan = eval_tier_plan(&eval_paths, &meta).unwrap();
        for command in [
            coarse_eval_command(&plan, false),
            screen_eval_command(&plan, &plan.coarse_checkpoints, false),
            final_eval_command(&plan, &plan.best_path, false),
        ] {
            let specs: Vec<&str> = command
                .windows(2)
                .filter(|pair| pair[0] == "--seat-strategy")
                .map(|pair| pair[1].as_str())
                .collect();
            assert_eq!(
                specs,
                vec!["1=heuristic", "2=weak_greedy,current", "7=random"],
                "评测命令应透传规范化的座位策略"
            );
        }

        meta.params.seat_strategies = vec!["8=heuristic".to_string()];
        let error =
            stage_action(&paths, &meta, "full-game", None, false).expect_err("越界座位应拒绝");
        assert!(error.contains("超出范围"), "{error}");
        meta.params.seat_strategies = vec!["0=unknown".to_string()];
        let error = validate_selection(&meta.params).expect_err("未知策略应拒绝");
        assert!(error.contains("未知座位策略"), "{error}");
    }

    #[test]
    fn full_game_initial_source_and_recruit_mix() {
        let dir = tempfile::tempdir().unwrap();
        let paths = HubPaths::new(dir.path());
        let mut meta = new_meta(&paths, "run-1", RunParams::default());
        meta.params.full_game_init = crate::model::FullGameInit::BehaviorCloning;
        meta.params.recruit_mix = 0.5;
        let StageAction::Run(args) = stage_action(&paths, &meta, "full-game", None, false).unwrap()
        else {
            panic!("full-game 应为进程阶段");
        };
        let value = |flag: &str| {
            args.windows(2)
                .find(|pair| pair[0] == flag)
                .map(|pair| pair[1].clone())
        };
        assert!(
            value("--recruit")
                .unwrap()
                .ends_with("/behavior-cloning/deploy.safetensors"),
            "{args:?}"
        );
        assert_eq!(value("--recruit-mix").as_deref(), Some("0.5"));

        meta.params.full_game_init = crate::model::FullGameInit::BoardValue;
        meta.params.recruit_mix = 0.0;
        let StageAction::Run(args) = stage_action(&paths, &meta, "full-game", None, false).unwrap()
        else {
            panic!("full-game 应为进程阶段");
        };
        let value = |flag: &str| {
            args.windows(2)
                .find(|pair| pair[0] == flag)
                .map(|pair| pair[1].clone())
        };
        assert!(
            value("--recruit")
                .unwrap()
                .ends_with("/board-value/deploy.safetensors"),
            "{args:?}"
        );
        assert_eq!(value("--recruit-mix").as_deref(), Some("0"));
    }

    #[test]
    fn selection_allows_skipping_behavior_cloning_or_recruit() {
        // R4：跳过单座位构筑，完整对局从行为克隆权重起跑。
        let mut r4 = selection(&["full-game", "eval"]);
        r4.full_game_init = crate::model::FullGameInit::BehaviorCloning;
        r4.kl_coef = 0.0;
        validate_selection(&r4).expect("跳过单座位构筑应合法");

        // R5：跳过行为克隆，单座位构筑门槛退回棋盘估值初始化。
        let mut r5 = selection(&["recruit", "full-game", "eval"]);
        r5.kl_coef = 0.0;
        validate_selection(&r5).expect("跳过行为克隆应合法");
        let paths = HubPaths::new("/repo");
        let meta = new_meta(&paths, "run-1", r5);
        assert_eq!(
            gate_choice(&paths, &meta).expect("门槛选择"),
            GateChoice::BoardValue,
            "无行为克隆时门槛直接选棋盘估值"
        );
    }

    #[test]
    fn eval_tiers_plan_and_commands() {
        let dir = tempfile::tempdir().unwrap();
        let paths = HubPaths::new(dir.path());
        let meta = new_meta(&paths, "run-1", RunParams::default());
        let run = paths.run_dir(&meta.catalog_hash, "run-1");
        fs::create_dir_all(run.join("full-game/snapshots/00020")).unwrap();
        fs::write(
            run.join("full-game/snapshots/00020/deploy.safetensors"),
            b"x",
        )
        .unwrap();
        fs::write(run.join("full-game/deploy.safetensors"), b"y").unwrap();

        let plan = eval_tier_plan(&paths, &meta).unwrap();
        let coarse: Vec<String> = plan
            .coarse_checkpoints
            .iter()
            .map(|path| path.display().to_string())
            .collect();
        assert_eq!(coarse.len(), 2);
        assert!(
            coarse
                .iter()
                .any(|path| path.ends_with("snapshots/00020/deploy.safetensors"))
        );
        assert!(
            coarse
                .iter()
                .any(|path| path.ends_with("full-game/deploy.safetensors"))
        );
        assert_eq!(plan.coarse_seeds, 100);
        assert_eq!(plan.screen_seeds, 300);
        assert_eq!(plan.top_k, 2);
        assert_eq!(plan.final_seeds, 2000);

        let coarse_args = coarse_eval_command(&plan, false);
        assert_eq!(coarse_args.first().map(String::as_str), Some("eval"));
        let value = |args: &[String], flag: &str| {
            args.windows(2)
                .find(|pair| pair[0] == flag)
                .map(|pair| pair[1].clone())
        };
        assert_eq!(
            value(&coarse_args, "--dir"),
            Some(plan.snapshots_dir.display().to_string())
        );
        assert_eq!(value(&coarse_args, "--seeds").as_deref(), Some("100"));
        assert_eq!(
            value(&coarse_args, "--anchor").as_deref(),
            Some("heuristic")
        );
        assert_eq!(
            coarse_args
                .windows(2)
                .filter(|pair| pair[0] == "--checkpoint")
                .count(),
            2
        );
        assert!(!coarse_args.iter().any(|arg| arg == "--resume"));

        let selected = vec![plan.coarse_checkpoints[0].clone()];
        let screen_args = screen_eval_command(&plan, &selected, true);
        assert_eq!(
            value(&screen_args, "--dir"),
            Some(plan.screen_dir.display().to_string())
        );
        assert_eq!(value(&screen_args, "--seeds").as_deref(), Some("300"));
        assert_eq!(
            value(&screen_args, "--copy-best-to"),
            Some(plan.best_path.display().to_string())
        );
        assert!(screen_args.iter().any(|arg| arg == "--resume"));

        let final_args = final_eval_command(&plan, &plan.best_path, false);
        assert_eq!(
            value(&final_args, "--dir"),
            Some(plan.full_game_dir.display().to_string())
        );
        assert_eq!(value(&final_args, "--seeds").as_deref(), Some("2000"));
        let anchors: Vec<&str> = final_args
            .windows(2)
            .filter(|pair| pair[0] == "--anchor")
            .map(|pair| pair[1].as_str())
            .collect();
        assert_eq!(anchors, vec!["heuristic", "weak"]);
        assert_eq!(
            value(&final_args, "--checkpoint"),
            Some(plan.best_path.display().to_string())
        );
        assert!(value(&final_args, "--detail-out").is_some());
    }

    #[test]
    fn eval_tier_selection_and_merge() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let coarse = root.join("snapshots/eval.json");
        fs::create_dir_all(coarse.parent().unwrap()).unwrap();
        fs::write(
            &coarse,
            serde_json::to_vec(&serde_json::json!({
                "seeds": 100,
                "checkpoints": [
                    {"path": "/a/snapshots/00020/deploy.safetensors", "report": {"mean_placement": 3.2}},
                    {"path": "/a/snapshots/00040/deploy.safetensors", "report": {"mean_placement": 2.1}},
                    {"path": "/a/full-game/deploy.safetensors", "report": {"mean_placement": 2.6}}
                ],
                "best": "/a/snapshots/00040/deploy.safetensors"
            }))
            .unwrap(),
        )
        .unwrap();
        let top = top_eval_checkpoints(&coarse, 2).unwrap();
        assert_eq!(
            top,
            vec![
                PathBuf::from("/a/snapshots/00040/deploy.safetensors"),
                PathBuf::from("/a/full-game/deploy.safetensors"),
            ]
        );
        assert_eq!(
            best_eval_checkpoint(&coarse).unwrap(),
            PathBuf::from("/a/snapshots/00040/deploy.safetensors")
        );

        let screen = root.join("screen-eval/eval.json");
        fs::create_dir_all(screen.parent().unwrap()).unwrap();
        fs::write(
            &screen,
            serde_json::to_vec(&serde_json::json!({
                "seeds": 300,
                "checkpoints": [{"path": "/a/snapshots/00040/deploy.safetensors", "report": {"mean_placement": 2.0}}],
                "best": "/a/snapshots/00040/deploy.safetensors"
            }))
            .unwrap(),
        )
        .unwrap();
        let final_eval = root.join("full-game/eval.json");
        fs::create_dir_all(final_eval.parent().unwrap()).unwrap();
        fs::write(
            &final_eval,
            serde_json::to_vec(&serde_json::json!({
                "seeds": 2000,
                "checkpoints": [{"path": "/a/snapshots/00040/deploy.safetensors", "report": {"mean_placement": 2.0}}],
                "best": "/a/snapshots/00040/deploy.safetensors"
            }))
            .unwrap(),
        )
        .unwrap();
        attach_eval_tiers(&final_eval, &coarse, &screen, 2, &top).unwrap();
        let merged: Value = read_json(&final_eval).unwrap();
        assert_eq!(merged["seeds"], 2000);
        assert_eq!(merged["tiers"]["coarse"]["seeds"], 100);
        assert_eq!(merged["tiers"]["coarse"]["top_k"], 2);
        assert_eq!(
            merged["tiers"]["coarse"]["selected"],
            serde_json::json!([
                "/a/snapshots/00040/deploy.safetensors",
                "/a/full-game/deploy.safetensors"
            ])
        );
        assert_eq!(merged["tiers"]["screen"]["seeds"], 300);
        assert_eq!(
            merged["tiers"]["screen"]["best"],
            "/a/snapshots/00040/deploy.safetensors"
        );
    }

    #[test]
    fn clean_board_value_keeps_pairs() {
        let dir = tempfile::tempdir().unwrap();
        let board = dir.path().join("board-value");
        fs::create_dir_all(&board).unwrap();
        fs::write(board.join("pairs.jsonl"), b"x").unwrap();
        fs::write(board.join("board-value.json"), b"x").unwrap();
        clean_stage(dir.path(), "board-value").unwrap();
        assert!(board.join("pairs.jsonl").is_file());
        assert!(!board.join("board-value.json").exists());
    }

    #[test]
    fn gate_reads_recorded_choice() {
        let dir = tempfile::tempdir().unwrap();
        let paths = HubPaths::new(dir.path());
        let meta = meta();
        let stages = paths.run_dir(&meta.catalog_hash, "run-1").join("stages");
        fs::create_dir_all(&stages).unwrap();
        fs::write(
            stages.join("behavior-cloning.json"),
            br#"{"schema":1,"stage":"behavior-cloning","status":"done","gate":"board-value"}"#,
        )
        .unwrap();
        assert_eq!(read_gate(&paths, &meta), Some(GateChoice::BoardValue));
    }

    fn write_file(path: &Path) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, b"ok").unwrap();
    }

    fn demo_bytes(catalog_hash: &str) -> Vec<u8> {
        let metadata = format!(
            r#"{{"strategy_version":"test","catalog_hash":"{catalog_hash}","producer":"test","episodes":1}}"#
        );
        let mut data = vec![0u8; 136];
        data[..8].copy_from_slice(b"CIVDEMO\0");
        data[44..52].copy_from_slice(&(metadata.len() as u64).to_le_bytes());
        data.extend_from_slice(metadata.as_bytes());
        data
    }

    /// 造一个来源 run 的完整产物目录（位于当前卡表指纹目录下）。
    fn reuse_source(root: &Path) -> PathBuf {
        let root = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
        let hash = crate::catalog::current_catalog_hash();
        let source = root.join("train-data").join(&hash).join("develop/source");
        write_file_with(
            &source.join("board-value/pairs.jsonl"),
            format!(r#"{{"kind":"header","catalog_hash":"{hash}"}}"#).as_bytes(),
        );
        write_file(&source.join("board-value/obs.bin"));
        write_file(&source.join("board-value/deploy.safetensors"));
        write_file(&source.join("board-value/board-value.json"));
        write_file_with(
            &source.join("board-value/manifest.json"),
            format!(r#"{{"catalog_hash":"{hash}"}}"#).as_bytes(),
        );
        write_file_with(&source.join("demos-0.bin"), &demo_bytes(&hash));
        write_file_with(&source.join("demos-1.bin"), &demo_bytes(&hash));
        write_file(&source.join("behavior-cloning/deploy.safetensors"));
        write_file_with(
            &source.join("behavior-cloning/behavior-cloning.json"),
            format!(
                r#"{{"validation_kind_accuracy":0.9,"validation_top1_accuracy":0.4,"validation_random_baseline":0.043,"catalog_hash":"{hash}"}}"#
            )
            .as_bytes(),
        );
        write_file(&source.join("recruit/deploy.safetensors"));
        write_file(&source.join("recruit/eval.json"));
        write_file_with(
            &source.join("recruit/manifest.json"),
            format!(r#"{{"catalog_hash":"{hash}"}}"#).as_bytes(),
        );
        write_file(&source.join("full-game/deploy.safetensors"));
        write_file_with(
            &source.join("full-game/manifest.json"),
            format!(r#"{{"catalog_hash":"{hash}"}}"#).as_bytes(),
        );
        write_file(&source.join("full-game/snapshots/00010/deploy.safetensors"));
        source
    }

    fn write_file_with(path: &Path, bytes: &[u8]) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, bytes).unwrap();
    }

    fn reuse_meta(paths: &HubPaths, source: &Path, stages: &[&str]) -> RunMeta {
        let mut params = RunParams::default();
        let text = source.display().to_string();
        for stage in stages {
            match *stage {
                "board-pairs" => params.reuse.board_pairs = Some(text.clone()),
                "board-value" => params.reuse.board_value = Some(text.clone()),
                "teacher-demos" => params.reuse.teacher_demos = Some(text.clone()),
                "behavior-cloning" => params.reuse.behavior_cloning = Some(text.clone()),
                "recruit" => params.reuse.recruit = Some(text.clone()),
                "full-game" => params.reuse.full_game = Some(text.clone()),
                other => panic!("未知阶段 {other}"),
            }
        }
        new_meta(paths, "run-1", params)
    }

    #[test]
    fn resolve_reuse_accepts_run_dir_and_artifact_paths() {
        let dir = tempfile::tempdir().unwrap();
        let paths = HubPaths::new(dir.path());
        let source = reuse_source(dir.path());
        let meta = reuse_meta(&paths, &source, REUSABLE_STAGES.as_slice());
        let resolved = resolve_reuse(&paths, &meta.params).unwrap();
        assert_eq!(resolved.board_pairs, Some(source.join("board-value")));
        assert_eq!(resolved.board_value, Some(source.join("board-value")));
        assert_eq!(
            resolved.teacher_demos,
            Some(vec![source.join("demos-0.bin"), source.join("demos-1.bin")])
        );
        assert_eq!(
            resolved.behavior_cloning,
            Some(source.join("behavior-cloning"))
        );
        assert_eq!(resolved.recruit, Some(source.join("recruit")));
        assert_eq!(resolved.full_game, Some(source.join("full-game")));

        // 直接填阶段产物路径也可解析。
        let mut params = RunParams::default();
        params.reuse.board_pairs =
            Some(source.join("board-value/pairs.jsonl").display().to_string());
        params.reuse.recruit = Some(
            source
                .join("recruit/deploy.safetensors")
                .display()
                .to_string(),
        );
        let resolved = resolve_reuse(&paths, &params).unwrap();
        assert_eq!(resolved.board_pairs, Some(source.join("board-value")));
        assert_eq!(resolved.recruit, Some(source.join("recruit")));
    }

    #[test]
    fn resolve_reuse_rejects_missing_artifact() {
        let dir = tempfile::tempdir().unwrap();
        let paths = HubPaths::new(dir.path());
        let empty = dir.path().join("empty");
        fs::create_dir_all(&empty).unwrap();
        let mut params = RunParams::default();
        params.reuse.recruit = Some(empty.display().to_string());
        let error = resolve_reuse(&paths, &params).unwrap_err();
        assert!(error.contains("单座位构筑权重"), "{error}");
    }

    #[test]
    fn downstream_args_point_to_reused_paths() {
        let dir = tempfile::tempdir().unwrap();
        let paths = HubPaths::new(dir.path());
        let source = reuse_source(dir.path());
        let meta = reuse_meta(
            &paths,
            &source,
            &[
                "board-pairs",
                "board-value",
                "teacher-demos",
                "behavior-cloning",
            ],
        );
        let run = paths.run_dir(&meta.catalog_hash, "run-1");

        let init = gate_init_path(&paths, &meta, GateChoice::BehaviorCloning).unwrap();
        let StageAction::Run(args) =
            stage_action(&paths, &meta, "recruit", Some(&init), false).unwrap()
        else {
            panic!("recruit 应为进程阶段");
        };
        let pairs = args
            .windows(2)
            .find(|pair| pair[0] == "--pairs")
            .map(|pair| &pair[1])
            .unwrap();
        assert_eq!(
            pairs,
            &source.join("board-value/pairs.jsonl").display().to_string()
        );
        let init = args
            .windows(2)
            .find(|pair| pair[0] == "--board-value")
            .map(|pair| &pair[1])
            .unwrap();
        assert_eq!(
            init,
            &source
                .join("behavior-cloning/deploy.safetensors")
                .display()
                .to_string()
        );
        assert_eq!(
            args.windows(2)
                .find(|pair| pair[0] == "--out-dir")
                .map(|pair| pair[1].clone()),
            Some(run.join("recruit").display().to_string()),
            "训练输出去新 run 目录"
        );

        let StageAction::Run(args) = stage_action(&paths, &meta, "full-game", None, false).unwrap()
        else {
            panic!("full-game 应为进程阶段");
        };
        for (flag, expected) in [
            ("--pairs", source.join("board-value/pairs.jsonl")),
            ("--board-value", source.join("board-value")),
        ] {
            let value = args
                .windows(2)
                .find(|pair| pair[0] == flag)
                .map(|pair| &pair[1])
                .unwrap();
            assert_eq!(value, &expected.display().to_string(), "{flag}");
        }
        assert_eq!(
            args.windows(2)
                .find(|pair| pair[0] == "--out-dir")
                .map(|pair| pair[1].clone()),
            Some(run.join("full-game").display().to_string())
        );

        // 行为克隆门槛读旧 run 汇总，初始化权重解析到复用的行为克隆目录。
        assert_eq!(
            evaluate_gate(&paths, &meta).unwrap(),
            GateChoice::BehaviorCloning
        );
        assert_eq!(
            gate_init_path(&paths, &meta, GateChoice::BehaviorCloning).unwrap(),
            source.join("behavior-cloning/deploy.safetensors")
        );
        assert_eq!(
            gate_init_path(&paths, &meta, GateChoice::BoardValue).unwrap(),
            source.join("board-value/deploy.safetensors")
        );
    }

    #[test]
    fn reused_behavior_cloning_uses_source_demos() {
        let dir = tempfile::tempdir().unwrap();
        let paths = HubPaths::new(dir.path());
        let source = reuse_source(dir.path());
        let meta = reuse_meta(&paths, &source, &["teacher-demos", "behavior-cloning"]);
        let StageAction::Run(args) =
            stage_action(&paths, &meta, "behavior-cloning", None, false).unwrap()
        else {
            panic!("behavior-cloning 应为进程阶段");
        };
        let demos: Vec<String> = args
            .iter()
            .position(|arg| arg == "--demos")
            .map(|index| {
                args[index + 1..]
                    .iter()
                    .take_while(|arg| !arg.starts_with("--"))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        assert_eq!(
            demos,
            vec![
                source.join("demos-0.bin").display().to_string(),
                source.join("demos-1.bin").display().to_string()
            ]
        );
    }

    #[test]
    fn reused_full_game_keeps_eval_output_in_new_run() {
        let dir = tempfile::tempdir().unwrap();
        let paths = HubPaths::new(dir.path());
        let source = reuse_source(dir.path());
        let meta = reuse_meta(&paths, &source, &["full-game"]);
        let run = paths.run_dir(&meta.catalog_hash, "run-1");

        let plan = eval_tier_plan(&paths, &meta).unwrap();
        assert_eq!(plan.coarse_checkpoints.len(), 2);
        assert!(
            plan.coarse_checkpoints
                .iter()
                .all(|path| path.display().to_string().contains("source/"))
        );
        assert_eq!(plan.snapshots_dir, run.join("full-game/snapshots"));
        assert_eq!(
            plan.best_path,
            run.join("full-game/best/deploy.safetensors")
        );
        let coarse = coarse_eval_command(&plan, false);
        assert_eq!(
            coarse
                .windows(2)
                .find(|pair| pair[0] == "--dir")
                .map(|pair| pair[1].clone()),
            Some(run.join("full-game/snapshots").display().to_string())
        );
        let screen = screen_eval_command(&plan, &plan.coarse_checkpoints, false);
        assert_eq!(
            screen
                .windows(2)
                .find(|pair| pair[0] == "--copy-best-to")
                .map(|pair| pair[1].clone()),
            Some(
                run.join("full-game/best/deploy.safetensors")
                    .display()
                    .to_string()
            ),
            "最佳检查点复制到新 run"
        );
    }

    #[test]
    fn reuse_candidates_lists_paths_and_availability() {
        let dir = tempfile::tempdir().unwrap();
        let paths = HubPaths::new(dir.path());
        let source = reuse_source(dir.path());
        let meta = new_meta(
            &paths,
            "run-1",
            RunParams {
                reuse: crate::model::ReuseParams {
                    recruit: Some(source.display().to_string()),
                    ..Default::default()
                },
                ..Default::default()
            },
        );
        let candidates = reuse_candidates(&paths, &meta).unwrap();
        assert_eq!(candidates.len(), 6);
        let recruit = candidates
            .iter()
            .find(|item| item.stage == "recruit")
            .unwrap();
        assert!(recruit.available);
        assert_eq!(recruit.path, source.join("recruit").display().to_string());
        let board_pairs = candidates
            .iter()
            .find(|item| item.stage == "board-pairs")
            .unwrap();
        assert!(!board_pairs.available, "新 run 没有本地棋盘对产物");
    }

    #[test]
    fn resolve_reuse_rejects_other_catalog_directory() {
        let dir = tempfile::tempdir().unwrap();
        let paths = HubPaths::new(dir.path());
        let old_hash = "0000000000000000";
        let source = dir
            .path()
            .join("train-data")
            .join(old_hash)
            .join("develop/source");
        write_file(&source.join("recruit/deploy.safetensors"));
        write_file(&source.join("recruit/eval.json"));
        write_file_with(
            &source.join("recruit/manifest.json"),
            format!(r#"{{"catalog_hash":"{old_hash}"}}"#).as_bytes(),
        );
        let mut params = RunParams::default();
        params.reuse.recruit = Some(source.display().to_string());
        let error = resolve_reuse(&paths, &params).unwrap_err();
        assert!(error.contains("不在当前卡表指纹"), "{error}");
    }

    #[test]
    fn resolve_reuse_rejects_mismatched_artifact_hash() {
        let dir = tempfile::tempdir().unwrap();
        let paths = HubPaths::new(dir.path());
        let source = reuse_source(dir.path());
        // 来源目录在当前卡表下，但产物指纹被改成另一份卡表。
        write_file_with(
            &source.join("full-game/manifest.json"),
            br#"{"catalog_hash":"ffffffffffffffff"}"#,
        );
        let mut params = RunParams::default();
        params.reuse.full_game = Some(source.display().to_string());
        let error = resolve_reuse(&paths, &params).unwrap_err();
        assert!(error.contains("不一致"), "{error}");
    }

    #[test]
    fn reject_runs_from_other_catalog_for_reuse_candidates() {
        let dir = tempfile::tempdir().unwrap();
        let paths = HubPaths::new(dir.path());
        let mut meta = new_meta(&paths, "run-1", RunParams::default());
        meta.catalog_hash = "0000000000000000".to_string();
        let candidates = reuse_candidates(&paths, &meta).unwrap();
        assert_eq!(candidates.len(), 6);
        assert!(candidates.iter().all(|item| !item.available));
    }

    fn selection(keys: &[&str]) -> RunParams {
        RunParams {
            stages: Some(keys.iter().map(|key| (*key).to_string()).collect()),
            ..RunParams::default()
        }
    }

    #[test]
    fn selection_defaults_to_all_stages() {
        let params = RunParams::default();
        assert_eq!(
            params.stages.as_deref(),
            Some(crate::model::all_stages().as_slice())
        );
        validate_selection(&params).expect("默认全选合法");
    }

    #[test]
    fn missing_stages_derive_from_reuse() {
        let mut params = RunParams {
            stages: None,
            ..RunParams::default()
        };
        params.reuse.recruit = Some("/old/run".to_string());
        assert!(!params.stage_selected("recruit"));
        assert!(params.stage_selected("full-game"));
        validate_selection(&params).expect("旧 run 缺 stages 时按复用推导");
    }

    #[test]
    fn selection_allows_stages_without_dependencies() {
        validate_selection(&selection(&["board-pairs", "teacher-demos"]))
            .expect("无依赖阶段可单独执行");
        validate_selection(&selection(&["board-pairs"])).expect("棋盘对可单独执行");
    }

    #[test]
    fn selection_rejects_unknown_and_duplicate_keys() {
        let error = validate_selection(&selection(&["board-pairs", "unknown"]))
            .expect_err("未知阶段必须拒绝");
        assert!(error.contains("未知阶段"), "{error}");
        let error = validate_selection(&selection(&["board-pairs", "board-pairs"]))
            .expect_err("重复阶段必须拒绝");
        assert!(error.contains("重复"), "{error}");
        let error = validate_selection(&selection(&[])).expect_err("空选择必须拒绝");
        assert!(error.contains("至少选择"), "{error}");
    }

    #[test]
    fn selection_rejects_execute_with_reuse_source() {
        let mut params = selection(&["board-pairs", "teacher-demos"]);
        params.reuse.board_pairs = Some("/old/run".to_string());
        let error = validate_selection(&params).expect_err("执行与复用互斥");
        assert!(error.contains("棋盘对"), "{error}");
        assert!(error.contains("同时勾选"), "{error}");
    }

    #[test]
    fn selection_requires_upstream_inputs() {
        let error = validate_selection(&selection(&["eval"])).expect_err("最终评测缺完整对局");
        assert!(error.contains("八人完整对局"), "{error}");

        // 基座阶段未勾选时隐式从基座复用，不再要求显式勾选。
        validate_selection(&selection(&[
            "board-pairs",
            "board-value",
            "teacher-demos",
            "recruit",
        ]))
        .expect("单座位构筑可从基座取行为克隆");

        validate_selection(&selection(&["board-value"])).expect("棋盘估值可从基座取棋盘对");
    }

    #[test]
    fn selection_accepts_reuse_as_input() {
        let mut params = selection(&[
            "board-value",
            "teacher-demos",
            "behavior-cloning",
            "recruit",
            "full-game",
            "eval",
        ]);
        params.reuse.board_pairs = Some("/old/run".to_string());
        validate_selection(&params).expect("复用棋盘对可满足下游输入");
    }

    #[test]
    fn initial_state_skips_unselected_stage() {
        let state = initial_stage_state("eval", false, None);
        assert_eq!(state.status, StageStatus::Skipped);
        assert_eq!(state.note.as_deref(), Some("未选择执行"));
        let state = initial_stage_state("eval", true, None);
        assert_eq!(state.status, StageStatus::Pending);
        assert!(state.note.is_none());
        let state = initial_stage_state("eval", false, Some("复用已有产物：/old".to_string()));
        assert_eq!(state.status, StageStatus::Skipped);
        assert_eq!(state.note.as_deref(), Some("复用已有产物：/old"));
    }

    #[test]
    fn parses_progress_lines_with_and_without_detail() {
        assert_eq!(
            parse_progress_line("进度[单座位构筑]：1552/5000 局（更新 194，均回报 +0.12）"),
            Some((
                "单座位构筑",
                1552,
                5000,
                "局",
                Some("更新 194，均回报 +0.12")
            ))
        );
        assert_eq!(
            parse_progress_line("进度[棋盘对]：80/800 对"),
            Some(("棋盘对", 80, 800, "对", None))
        );
        assert_eq!(
            parse_progress_line("评测进度：锚点 heuristic，10/100 局"),
            None
        );
        assert_eq!(parse_progress_line("进度[行为克隆]：3/20"), None);
    }

    #[test]
    fn stage_progress_reads_last_matching_log_line() {
        let root = std::env::temp_dir().join(format!(
            "admin-stage-log-progress-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("时钟")
                .as_nanos()
        ));
        let paths = HubPaths::new(&root);
        let meta = new_meta(&paths, "run-1", RunParams::default());
        let log = crate::run_dir::meta_log_path(&paths, &meta);
        fs::create_dir_all(log.parent().expect("日志目录")).expect("创建日志目录");
        fs::write(
            &log,
            "进度[单座位构筑]：8/5000 局（更新 1）\n\
             进度[八人完整对局]：100/3000 局（更新 5）\n\
             进度[八人完整对局]：400/3000 局（更新 9，熵 1.2）\n",
        )
        .expect("写日志");
        let mut state = initial_stage_state("full-game", true, None);
        state.status = StageStatus::Running;
        let progress = stage_progress(&paths, &meta, "full-game", &state).expect("应有进度");
        assert_eq!(progress.done, 400);
        assert_eq!(progress.total, 3000);
        assert_eq!(progress.unit, "局");
        assert_eq!(progress.detail.as_deref(), Some("更新 9，熵 1.2"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn teacher_demos_progress_counts_finished_shards() {
        let root = std::env::temp_dir().join(format!(
            "admin-stage-progress-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("时钟")
                .as_nanos()
        ));
        let paths = HubPaths::new(&root);
        let params = RunParams {
            demo_episodes: 600,
            demo_shard_episodes: 250,
            ..RunParams::default()
        };
        let meta = new_meta(&paths, "run-1", params);
        let run_dir = paths.run_dir(&meta.catalog_hash, &meta.run_id);
        fs::create_dir_all(&run_dir).expect("创建 run 目录");
        fs::write(run_dir.join("demos-0.bin"), b"data").expect("写第一片");
        let mut state = initial_stage_state("teacher-demos", true, None);
        state.status = StageStatus::Running;
        let progress =
            stage_progress(&paths, &meta, "teacher-demos", &state).expect("应有分片进度");
        assert_eq!(progress.done, 250);
        assert_eq!(progress.total, 600);
        assert_eq!(progress.unit, "局");
        assert_eq!(progress.detail.as_deref(), Some("分片 1/3"));
        state.status = StageStatus::Done;
        assert!(stage_progress(&paths, &meta, "teacher-demos", &state).is_none());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn clean_stage_removes_new_resume_markers() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let board = root.join("board-value");
        fs::create_dir_all(board.join("pairs-batches")).unwrap();
        for name in [
            "pairs.jsonl",
            "board-value.json",
            "checkpoint.safetensors",
            "best.safetensors",
            "progress.json",
            "pairs-progress.json",
        ] {
            fs::write(board.join(name), b"x").unwrap();
        }
        fs::write(board.join("pairs-batches/batch-0.jsonl"), b"x").unwrap();
        clean_stage(root, "board-value").unwrap();
        assert!(board.join("pairs.jsonl").is_file(), "棋盘对数据应保留");
        for name in [
            "board-value.json",
            "checkpoint.safetensors",
            "best.safetensors",
            "progress.json",
            "pairs-progress.json",
        ] {
            assert!(!board.join(name).exists(), "{name} 应被清理");
        }
        assert!(!board.join("pairs-batches").exists(), "批次目录应被清理");

        let full = root.join("full-game");
        fs::create_dir_all(full.join("snapshots")).unwrap();
        fs::create_dir_all(full.join("screen-eval")).unwrap();
        fs::create_dir_all(full.join("best")).unwrap();
        fs::write(full.join("eval-progress.json"), b"x").unwrap();
        fs::write(full.join("snapshots/eval-progress.json"), b"x").unwrap();
        fs::write(full.join("screen-eval/eval.json"), b"x").unwrap();
        fs::write(root.join("report.md"), b"x").unwrap();
        clean_stage(root, "eval").unwrap();
        assert!(!full.join("eval-progress.json").exists());
        assert!(!full.join("snapshots/eval-progress.json").exists());
        assert!(!full.join("screen-eval").exists());
        assert!(!full.join("best").exists());
        assert!(!root.join("report.md").exists());
    }
}

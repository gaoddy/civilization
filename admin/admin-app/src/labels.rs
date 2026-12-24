//! 服务端取值到中文文案的映射与数值格式化；训练列表与训练记录页共用。

use serde_json::Value;

/// run 状态。
pub fn status_label(status: &str) -> &'static str {
    match status {
        "running" => "运行中",
        "completed" => "已完成",
        "cancelled" => "已取消",
        "failed" => "失败",
        "pending" => "等待",
        "legacy" => "旧记录",
        _ => "未知",
    }
}

/// 阶段名。
pub fn stage_label(key: &str) -> String {
    match key {
        "board-pairs" => "棋盘对",
        "board-value" => "棋盘估值",
        "teacher-demos" => "教师演示",
        "behavior-cloning" => "行为克隆",
        "bc-gate" => "行为克隆门槛",
        "recruit" => "单座位构筑",
        "full-game" => "八人完整对局",
        "eval" => "最终评测",
        "snapshot-eval" => "快照评选",
        "report" => "报告",
        other => other,
    }
    .to_string()
}

/// 阶段用途说明：详情页阶段时间线里的一句话解释。
pub fn stage_description(key: &str) -> &'static str {
    match key {
        "board-pairs" => "启发式自对弈生成棋盘局面强弱样本对，供棋盘估值网络训练。",
        "board-value" => "用棋盘对样本训练棋盘估值网络，并输出校准指标。",
        "teacher-demos" => "启发式教师完整对局，导出决策演示数据并分片写成 demos-*.bin。",
        "behavior-cloning" => "用教师演示做监督学习，为策略网络提供热启动权重。",
        "bc-gate" => "校验行为克隆指标，决定使用行为克隆权重还是退回棋盘估值权重。",
        "recruit" => "单座位招募与构筑环境的 PPO 训练，学习构筑期决策。",
        "full-game" => "八人自博弈 PPO 混训，训练最终对局策略。",
        "snapshot-eval" => "用启发式评测全部中途快照与训练终点，选出最佳检查点。",
        "eval" => "对最佳检查点做多种子验收评测，报告名次优势与置信区间。",
        "report" => "汇总训练与评测指标，生成 report.md。",
        _ => "",
    }
}

/// 从月份开始显示的时间戳：`2026-12-16 19:46:35` → `12-16 19:46:35`。
///
/// 缺失、空串或格式不符时返回 `-`；只去掉年份与日期前的部分。
pub fn short_datetime(value: Option<&str>) -> String {
    let Some(trimmed) = value.map(str::trim).filter(|value| !value.is_empty()) else {
        return "-".to_string();
    };
    match trimmed.get(5..19) {
        Some(rest) if trimmed.as_bytes().get(4) == Some(&b'-') => rest.to_string(),
        _ => trimmed.to_string(),
    }
}

/// 座位角色文案；未知取值原样返回。
pub fn role_label(role: &str) -> String {
    match role {
        "learner" => "学习者".to_string(),
        "anchor" => "锚点".to_string(),
        "heuristic" => "启发式".to_string(),
        "weak_greedy" => "弱贪心".to_string(),
        "league" => "联盟".to_string(),
        "random" => "随机".to_string(),
        other => other.to_string(),
    }
}

/// 评测锚点文案；`anchor-N` 记为联盟锚点，未知取值原样返回。
pub fn anchor_label(anchor: &str) -> String {
    match anchor {
        "heuristic" => "启发式".to_string(),
        "weak_greedy" => "弱贪心".to_string(),
        other => match other.strip_prefix("anchor-") {
            Some(index) => format!("联盟 {index}"),
            None => other.to_string(),
        },
    }
}

/// 阶段状态；未知取值原样返回。
pub fn stage_status_label(status: &str) -> String {
    match status {
        "pending" => "等待",
        "running" => "运行中",
        "done" => "完成",
        "failed" => "失败",
        "skipped" => "跳过",
        "cancelled" => "取消",
        other => other,
    }
    .to_string()
}

/// 续跑模式。
pub fn resume_mode_label(value: &str) -> &str {
    match value {
        "restart-stage" => "重跑本阶段",
        "continue-stage" => "阶段内续训",
        other => other,
    }
}

/// 取值里的字符串字段；缺失时返回 `-`。
pub fn string_of(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or("-")
        .to_string()
}

/// 表格单元：字符串原样，整数原样，小数保留两位。
pub fn format_value(value: &Value) -> String {
    if let Some(text) = value.as_str() {
        return text.to_string();
    }
    if let Some(number) = value.as_u64() {
        return number.to_string();
    }
    if let Some(number) = value.as_f64() {
        return format!("{number:.2}");
    }
    "-".to_string()
}

/// 秒数 → `时:分:秒` 或 `分:秒`。
pub fn format_duration(seconds: u64) -> String {
    let hours = seconds / 3600;
    let minutes = (seconds % 3600) / 60;
    let secs = seconds % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{secs:02}")
    } else {
        format!("{minutes:02}:{secs:02}")
    }
}

/// 字节 → MB。
pub fn format_bytes(bytes: u64) -> String {
    let mb = bytes as f64 / (1024.0 * 1024.0);
    format!("{mb:.1} MB")
}

/// 磁盘剩余空间：1 GB 及以上显示 GB，否则按 MB 显示。
pub fn format_disk_space(bytes: u64) -> String {
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    if bytes as f64 >= GIB {
        format!("{:.1} GB", bytes as f64 / GIB)
    } else {
        format_bytes(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stage_labels_are_translated() {
        assert_eq!(stage_label("full-game"), "八人完整对局");
        assert_eq!(stage_status_label("done"), "完成");
        assert_eq!(status_label("completed"), "已完成");
    }

    #[test]
    fn datetimes_start_at_the_month() {
        assert_eq!(
            short_datetime(Some("2026-12-16 19:46:35")),
            "12-16 19:46:35"
        );
        assert_eq!(short_datetime(None), "-");
        assert_eq!(short_datetime(Some("")), "-");
        assert_eq!(short_datetime(Some("not-a-time")), "not-a-time");
    }

    #[test]
    fn disk_space_uses_gb_from_one_gib() {
        assert_eq!(format_disk_space(107_374_182_400), "100.0 GB");
        assert_eq!(format_disk_space(1024 * 1024 * 1024), "1.0 GB");
        assert_eq!(format_disk_space(512 * 1024 * 1024), "512.0 MB");
    }

    #[test]
    fn durations_switch_format_at_an_hour() {
        assert_eq!(format_duration(59), "00:59");
        assert_eq!(format_duration(3600), "1:00:00");
    }

    #[test]
    fn roles_and_anchors_are_translated() {
        assert_eq!(role_label("learner"), "学习者");
        assert_eq!(role_label("anchor"), "锚点");
        assert_eq!(role_label("custom"), "custom");
        assert_eq!(anchor_label("heuristic"), "启发式");
        assert_eq!(anchor_label("weak_greedy"), "弱贪心");
        assert_eq!(anchor_label("anchor-2"), "联盟 2");
        assert_eq!(anchor_label("other"), "other");
    }

    #[test]
    fn values_fall_back_to_a_dash() {
        assert_eq!(format_value(&serde_json::json!(null)), "-");
        assert_eq!(format_value(&serde_json::json!(1.5)), "1.50");
        assert_eq!(string_of(&serde_json::json!({}), "id"), "-");
    }
}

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
    fn durations_switch_format_at_an_hour() {
        assert_eq!(format_duration(59), "00:59");
        assert_eq!(format_duration(3600), "1:00:00");
    }

    #[test]
    fn values_fall_back_to_a_dash() {
        assert_eq!(format_value(&serde_json::json!(null)), "-");
        assert_eq!(format_value(&serde_json::json!(1.5)), "1.50");
        assert_eq!(string_of(&serde_json::json!({}), "id"), "-");
    }
}

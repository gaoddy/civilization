# 建议对象选择器

> 状态：已实现
> 入口：`SuggestionTargetPicker.new()`，`client/ui/business/suggestion_target_picker.gd`（`class_name SuggestionTargetPicker`）

## 用途

建议弹窗内的对象选择器：按名称或 id 搜索卡牌、英雄或技能，点选后回传对象 id。条目由调用方给出，组件不读取卡牌数据。

## 属性与方法

| 成员 | 类型 | 说明 |
| --- | --- | --- |
| `target_selected(id)` | `signal` | 点选条目时发出 |
| `closed` | `signal` | 关闭时发出，由调用方清引用 |
| `open_picker(items, current_id)` | `void` | 打开并列出条目；`current_id` 以主色高亮 |
| `close_picker()` | `void` | 关闭并释放 |

- `items` 为 `[{id, name}]`；名称相同按 id 升序。
- 空查询最多列出前 80 项，超出时底部提示「显示前 80 项，输入名称或 id 搜索更多」。
- 搜索同时匹配名称与 id，不区分大小写；无结果时列表为空并显示空态文案。
- 内部节点名：`SuggestionTargetPicker`、`SuggestionTargetSearch`、`SuggestionTargetScroll`、`SuggestionTargetList`、`SuggestionTargetOption<N>`、`SuggestionTargetHint`、`SuggestionTargetCancel`。

## 交互与禁用场景

- 点遮罩、按 `Esc` 或点「取消」关闭；点条目先发出 `target_selected` 再关闭。
- 不做多选、分组、远程搜索或分页；不直接访问网络与全局状态。
- 不使用 Godot 原生 tooltip；条目语义写入 `accessibility_name` 并保留可见名称。

## 使用者

- [建议弹窗](suggestion-dialog.md)。

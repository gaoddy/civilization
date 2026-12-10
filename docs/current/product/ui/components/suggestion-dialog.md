# 建议弹窗

> 状态：已实现
> 入口：`SuggestionDialog.new()`，`client/ui/business/suggestion_dialog.gd`（`class_name SuggestionDialog`）

## 用途

从图鉴卡牌/英雄详情收集玩家建议：选择分类（卡牌 / 机制 / 技能 / 英雄 / 其他）、选择具体对象、填写正文并提交。组件只发出提交意图，不直接访问网络；提交结果由页面调用 `show_success` / `show_error` 回填。

## 属性与方法

| 成员 | 类型 | 说明 |
| --- | --- | --- |
| `submit_requested(category, target_id, content)` | `signal` | 本地校验通过后发出；`target_id` 在机制/其他分类为空串 |
| `closed` | `signal` | 关闭时发出，由页面清引用 |
| `open_dialog(origin_id, hero)` | `void` | 打开弹窗；`hero` 为真时默认分类为英雄，否则为卡牌 |
| `show_success()` | `void` | 切换为成功态，隐藏表单与底部按钮 |
| `show_error(text)` | `void` | 恢复可提交状态并展示错误 |
| `close_dialog(force)` | `void` | 关闭；提交中默认拒绝，成功后可强制关闭 |

## 布局

- 居中弹窗，宽度桌面 480、手机 420；`raised` 面板，圆角与内边距沿用主题。
- 自上而下：标题 → 分类五段切换（`ToolbarButton`，`ButtonGroup` 单选）→ 对象行 → 正文输入 → 字数计数 → 错误文案 → 底部取消/提交 → 成功态。
- 对象行显示当前对象名称与 `▾`，点击打开 [建议对象选择器](suggestion-target-picker.md)；机制与其他分类隐藏对象行。
- 正文为多行 `TextEdit`，桌面高 120、手机高 100，`line_wrapping_boundary`；右下角显示 `N / 1000`，超限转危险色。
- 内部节点名：`SuggestionDialog`、`SuggestionTitle`、`SuggestionCategoryRow`、`CategoryCard` / `CategoryMechanic` / `CategorySkill` / `CategoryHero` / `CategoryOther`、`SuggestionTargetRow`、`SuggestionTargetSelect`、`SuggestionContent`、`SuggestionCounter`、`SuggestionError`、`SuggestionCancel`、`SuggestionSubmit`、`SuggestionSuccess`、`SuggestionSuccessClose`。

## 默认值

- 普通卡详情进入：分类为卡牌，对象为当前卡牌；切到英雄时若同 id 英雄存在则沿用，否则取第一个英雄。
- 英雄详情进入：分类为英雄，对象为当前英雄；切到卡牌时若同 id 卡牌存在则沿用，否则取第一张卡。
- 切到技能时优先取当前卡牌/英雄的第一个技能；没有技能时取技能表第一项。
- 切到机制或其他时清空对象；切回需要对象的分类时按上述规则重新取默认值。

## 状态

| 状态 | 表现 |
| --- | --- |
| 编辑 | 提交按钮可用；正文为空、需要对象但未选或超过 1000 字时就地提示，不发起请求 |
| 提交中 | 提交按钮禁用并显示「提交中…」，弹窗不能被取消关闭 |
| 成功 | 标题改为「已提交」，隐藏表单与底部按钮，显示感谢文案与「关闭」 |
| 失败 | 恢复提交按钮，错误文案展示服务端稳定错误码对应的本地文本 |

## 依赖与禁用场景

- 依赖 `CardDB` 只读展示表生成卡牌/英雄/技能名称；不引用 `GameStore` 或 `Net`。
- 不负责网络请求、鉴权与提交频率；不做建议列表、状态回看或运营操作。
- 不使用 Godot 原生 tooltip；控件语义写入 `accessibility_name`。

## 使用者

- [卡牌图鉴](card-gallery.md)，由大厅图鉴页与对局图鉴覆盖层装配。

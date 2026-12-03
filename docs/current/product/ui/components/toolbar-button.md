# 方角工具栏按钮

> 状态：已实现
> 入口：`ToolbarButton`，`client/ui/base/toolbar_button.gd`；返回按钮通过 `UIControls.back_button(text, node_name)` 创建
> 使用：`ToolbarButton.new(text, variant)`；高度统一取 `UITheme.pill_button_height()`，调用方不传尺寸

## 1. 用途

全局共享的方角工具按钮：图鉴头部工具行（视图分段、筛选下拉、返回）与各页顶部返回按钮。方角、1px 描边、实底，默认不带引导流光；单行文本，只发出继承的 `pressed` 信号，不构造业务意图。

## 2. 属性

| 属性 | 类型 | 说明 |
| --- | --- | --- |
| `text` | `String` | 单行按钮文案 |
| `variant` | `String` | `neutral`（默认）、`primary`、`danger` |
| `custom_minimum_size.y` | `float` | 构造时取 `UITheme.pill_button_height()`，不接受调用方传尺寸 |
| `disabled` | `bool` | 继承 `Button`；禁用时底色转 `color-surface`、文字转 `color-text-muted` |

## 3. 样式与令牌

- 圆角 `radius-none`（0）；左右内边距 `space-lg`，上下 `space-2xs`；描边 1px。
- 高度由 `UITheme.pill_button_height()` 统一给出：全局 `pill-button-height`（32），触控端不低于 `hit_small()`（iPhone 44）；需要调整尺寸时改共享层，不在调用方覆盖。
- 字号 `font-body-sm`。
- 视觉由 `UITheme.toolbar_button_style(variant, state)` 提供，与 `pill_button_style` 共用底色、描边与状态，只在圆角上区分。
- 默认不带引导流光：`FrameMaterial.set_guide_preference(self, false)` 把偏好写入 meta，页面级 `dress_page` 重扫后仍保持关闭；需要时由页面显式打开。

## 4. 事件

- 继承 `pressed`；不新增信号。

## 5. 禁用场景

- 不用于多行文案；不把多个语义塞进一枚按钮。
- 需要图标、费用或次数角标时使用 `GameIconButton`。

## 6. 使用者

- 图鉴头部工具行：`GalleryModeBar` 的视图分段、`GalleryFilterSelect` 的三个筛选下拉、`CardGallery` 的返回按钮。
- 顶部返回按钮：排行榜、个人主页与账号页统一通过 `UIControls.back_button(text)` 创建，节点名为 `BackButton`；图鉴返回按钮节点名沿用 `GalleryClose`。

## 7. 验证

- `make client-smoke SMOKE=gallery,ranked,layout`：图鉴头部控件均为 `ToolbarButton`、圆角为 0、`frame_guide` 偏好为 `false`；排行榜返回按钮为 `ToolbarButton`，标题在标题栏水平居中。

## 8. 关联

- 胶囊按钮：[pill-button.md](pill-button.md)
- 按钮变体：[button.md](button.md)
- 框体材质：[frame-material.md](frame-material.md)

# admin-app 因 Rattune 顶部导航栏 API 变更编译失败

状态：已修复待验证

## 现象与复现

- `cd admin && cargo check -p admin-app` 报 2 个错误：E0061（`custom_top_bar` 参数数量不符）、E0277（闭包返回类型不符），admin-app 无法编译。
- 只影响 admin 客户端构建，不涉及服务端、训练与卡牌数据。

## 影响范围

- `admin/admin-app/src/pages/train/components/start_sheet.rs` 的抽屉标题栏；产品行为、布局、文案与无障碍名不变。

## 根因

- 所在层：依赖 API 变更未同步。Rattune `27d8a10`（已合入 `3936f77`）把顶部导航栏拆成 `base_top_bar`、`custom_top_bar(content)`、`top_bar(title, leading, actions)` 三粒度。
- `custom_top_bar` 从「title + leading + actions + 按 action 定制内容的工厂」改为只接收整块内容闭包 `impl FnOnce() -> El`，旧签名与 `RattuneButtonContent` 工厂入口被移除。
- admin-app 仍按旧签名调用，且依赖旧工厂给「启动训练」套用主按钮外观；Rattune 更新后该调用不再匹配新签名。

## 修复方案

- `start_sheet.rs` 的 `sheet_bar` 改用 `custom_top_bar(move || ...)` 自拼栏内布局：左右槽 `grow(1.0)` 等宽、中间标题 `typography::text_with(..., RattuneTextRole::Title)`，保持标题居中；内容根设 `role("toolbar")` 与 `label("启动训练")`（新 API 不再代设）。
- 入口改用 `controls::custom_button`：
  - 「启动训练」传 `RattunePrimaryButtonContent`（Compact），保持主按钮外观；
  - 「取消」「参数说明」传 `PlainActionContent`（原 `SheetBarFace::Plain`），开启态由 `RattuneButtonSpec::selected` 表达，不再由闭包捕获。
- 删除 `SheetBarFace` 枚举与 `Primary` 变体。

## 验证方式

- 失败用例（修复前失败、修复后通过）：`cd admin && cargo check -p admin-app`。
- 回归（`admin/admin-app/tests/view.rs`）：
  - `list_with_start_sheet_renders`：抽屉可渲染；
  - `start_sheet_header_centers_title_between_actions`：取消在标题左、标题在参数说明左、参数说明在启动训练左，标题左右留白差 < 40；
  - `start_button_opens_and_cancels_sheet`：点「启动训练」开抽屉、点「取消」关闭。
- 全量：`make admin-check`（格式、clippy `-D warnings`、admin workspace 单测）。

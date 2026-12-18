# 启动训练失败时抽屉内无反馈，看起来点击无反应

状态：已修复待验证

## 现象与复现

- 打开「启动训练」抽屉后点标题栏的「启动训练」，接口返回错误时抽屉保持打开且看不到任何提示，用户感知为「点击没有反应」。
- 稳定复现：服务端返回错误（如缺少 `ai-train` 二进制）时，在抽屉内点击启动。

## 影响范围

- 仅启动训练抽屉内的提交失败反馈；成功路径与其余页面不受影响。

## 根因

- 所在层：`admin/admin-app/src/pages/train/ui.rs` 与 `src/pages/train/components/start_sheet.rs`。
- 错误经 `state.set_error` 后只在列表页正文渲染 banner，而抽屉是全屏遮罩层，盖住了列表页，错误提示被遮挡不可见。

## 修复方案

- 在 `start_sheet` 内容列中，标题栏下方按 `state.error()` 渲染错误 banner，使失败提示显示在抽屉内。
- 不改请求、状态与成功路径。

## 验证方式

- 视图用例 `start_failure_shows_inside_sheet`：抽屉打开且存在错误时，`start-sheet` 内存在对应 `alert`；修复前失败，修复后通过。
- `make admin-check` 通过。

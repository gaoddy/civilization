# 管理平台令牌保存与多端交互适配技术方案

> 状态：已实现
> 关联：[文明战旗管理平台](../../../docs/requirements/admin-platform.md)、Rattune `docs/ai/technical/app-stack/navigation.md`

## 1. Rattune：自适应模块导航

- 在 `rattune-app/src/navigation/adaptive.rs` 新增统一组件：
  - `RattuneAdaptiveNavItem { label, icon, key }`：入口展示信息，key 缺省为 `nav-<根页面 key>`。
  - `RattuneAdaptiveNav<S, P>`：入口列表、激活回调 `Fn(&mut RattuneAppHost<S>, &P)`、侧边栏状态与可选顶部/底部区域。
  - `adaptive_tab_page` / `adaptive_tab_page_with`：按 `RattuneSizeClass::current()` 选择形态；紧凑档渲染页面栈加自定义底栏（图标在上、文案在下），常规与宽松档渲染侧边栏加工作区（侧边栏与工作区间 1px 分隔）。`_with` 版本读取 `Cx::titlebar_inset` 给侧边栏顶部区域加左内边距并启用窗口拖动。
  - `adaptive_content_width()`：按当前令牌与档位换算工作区可用宽度，页面用它做分栏与表格宽度决策。
- 根容器、侧边栏、工作区与底栏带稳定 key：`adaptive-tab-page`、`adaptive-sidebar`、`adaptive-workspace`、`adaptive-bottom-bar`。
- `rattune-ui` 的 `RattuneBottomBarItem` 增加 `.key()`，`custom_bottom_bar` 把 key 应用到入口元素上；既有底栏行为不变。
- 集成测试在 `crates/rattune-test-support/tests/adaptive_tab_page.rs`，覆盖紧凑/宽屏形态、切 Tab、iPad 横屏与工作区位置。

## 2. admin-app：偏好保存

- `AppState` 新增 `saved_server`、`saved_token` 两个字段保存已持久化的连接配置；`server`/`token` 仍是编辑草稿。
- `RattuneApp::preferences` 声明 `server` 与 `token` 两项偏好（默认空串）；`launch` 用偏好值初始化草稿与已保存值，地址为空回落到 `api::DEFAULT_BASE`。
- `RattuneApp::persist` 只写 `saved_server`/`saved_token`，因此退出/后台不会把未点保存的草稿写入。
- 设置页 `Action::Save`：`AppState::save_connection` 把草稿规范化后写入已保存值；`RattuneAppHost::persist()` 立即落盘；`AppState::set_settings_notice(Some("已保存"))` 在设置页内以信息横幅显示反馈（不使用骨架底部全局提示条，避免落在底部导航下方）；随后派发 `AppAction::Connect` 重连。连接结果继续走既有 `connect` 状态更新。
- 设置页的「连接」只调用 `AppAction::Connect`，不写偏好。
- iOS 平台判定用 `rattune_app::current()`：`can_restart` 仅 macOS 且回环地址为真；「本机自动拉起」行与自动拉起逻辑同样只在 macOS 生效。

## 3. admin-app：导航与壳层

- `lib.rs` 的根视图改用 `adaptive_tab_page_with`；外壳组件 `components/shell.rs` 提供 `navigation(state)`（入口文案、图标与 key；`on_activate` 派发 `AppAction::SwitchModule`；顶部品牌区域、底部连接状态区域）与 `frame(state, overlay, content)`（窗口背景与浮层宿主）。
- 模块切换仍经 `AppAction::SwitchModule`，训练记录二级页仍压在训练模块栈上；`components::shell` 不再自绘顶部模块条。
- 连接状态在宽屏侧边栏底部显示；紧凑屏通过设置页状态区与页面错误横幅呈现。

## 4. admin-app：页面适配

- 公共外边距按档位：紧凑档 `t.size.screen_pad`，常规档 `t.space.xl`，宽松档 `t.space.xxl`。
- 卡牌页：紧凑档保留手机壳层；常规与宽松档使用控制台。`wide` 仅在宽松档为真；常规档列表宽 280、隐藏 id 列、工具栏上下排布；宽松档列表宽 430。卡牌页判定改读 `RattuneSizeClass`，宽度取 `adaptive_content_width()`。
- 训练页启动抽屉：紧凑档保留底部抽屉；常规/宽松档用居中弹层，内容宽度取 `自适应工作区可用宽度.min(720)`，高度沿用按窗口高度计算的 `form_h`。
- 训练记录页：外边距按档位；详情页左右分栏条件改为 `adaptive_content_width() >= 760.0`，宽屏右侧日志列宽 340；窄工作区使用整页滚动，依次排布概要卡片、完整阶段时间线与固定高度 360 的日志区，日志区内部独立滚动。报告指标卡紧凑档纵向、其余横排。
- 设置页：外边距按档位；表单保持一行一项；iOS 隐藏本机自动拉起与重启服务器。

## 5. 验证

- Rattune：`make check`（含新增集成测试与 `api-index-check`）。
- Civilization：`make admin-check`、`make admin-ios-build`；`python3 scripts/validate_docs.py`。
- 人工/界面测试：`admin/admin-app/tests/view.rs` 覆盖偏好恢复、显式保存、iOS 隐藏本机项、宽窄导航形态与页面布局不溢出。

# 英雄悬停详情高度自适应与被动技能同框图标

状态：已实现

## 1. 边界

- 对局英雄悬停详情（双方英雄卡）面板宽度仍按详情类别取令牌，高度改为随换行后的内容自适应，底部不裁切。
- 双方英雄行的被动技能改为与主动技能同尺寸、同框体的静态图标格：桌面 `shop-icon-size` 56、手机 48，同一 `slot` 样式与 `FrameMaterial` BEVEL 框体。
- 被动技能仍然只读、不可点击、不置灰，不显示费用与次数角标，悬停文案不变。
- 不改技能规则、服务端门控与协议字段；选英雄覆盖层的 `HeroPickDetailLayer` 行为不变。

## 2. 客户端

- `DetailLayer`：
  - 记录当前面板的详情类别 `_hover_kind`，`hide_panel()` 时复位为 `minion`。
  - `_show_detail()` 在面板进入树后先 `reset_size()` 并按当前类别定位，再用 `call_deferred` 调用 `_correct_panel_size()`。
  - 面板不在容器内，首次 `reset_size` 时宽度尚未结算，自动换行文本会按零宽算成数百行（实测面板高 2590、内容实际 361）；`_correct_panel_size()` 在下一帧按换行后的最小尺寸重设并重新定位。
  - `HeroPickDetailLayer` 已覆写 `_correct_panel_size()`，不受影响。
- `GameHeroRow.PassiveSkillChip`：
  - 边长改取 `shop-icon-size`，底板改用 `UITheme.button_style("slot", "normal")`，并挂 `FrameMaterial` BEVEL（关闭引导流光），与 `GameIconButton` 同框。
  - 技能位图与矢量图标的内收比例沿用主动按钮（`0.09` / `0.25`、`0.5`），缺图回退 `passive_skill`。
  - 不接信号、不置灰、不创建费用与次数角标；tooltip 仍为「被动技能：名称 + 效果」。

## 3. 文档

- `docs/current/product/ui/pages/game.md`：双方英雄行描述改为同尺寸同框的被动与主动技能图标；详情层补充高度自适应。
- `docs/current/product/ui/tokens.md`：`hero-meta-row-height` 改为技能排最小高度，`shop-icon-size` 覆盖主动与被动图标。
- `docs/current/product/ui/icons.md`、`docs/current/product/ui/interactions.md`：使用场景与只读描述同步为「被动技能图标」。
- `docs/current/technical/client/textures.md`、`docs/current/technical/client/client.md`：组件、详情层尺寸校正与冒烟断言描述同步。

## 4. 验证

- 失败用例：`ui_smoke_cards` 新增 `_check_hero_detail_panel_height()`，断言面板高度等于内容最小高度加面板内边距（误差 1px）。修复前面板高 2590、内容 361，断言失败。
- `ui_smoke_side`：被动技能断言改为边长等于 `shop-icon-size`、存在 `FrameMaterialHolder`、无费用与次数角标。
- 命令：`make client-smoke SMOKE=side,cards`、`make client-check TESTS=test_client_style,test_client_boundary`、`make data-check-if-changed`。

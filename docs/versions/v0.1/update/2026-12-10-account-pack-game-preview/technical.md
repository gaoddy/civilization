# 账号页资源包对局页预览技术方案

状态：已实施

## 1. 边界

- 只改客户端账号页外观预览弹窗的内容形态与取图入口。
- 不改对局页布局与行为、不改资源包素材与出图、不改外观卡片、切换与持久化。
- 预览不读 `GameStore`、不连服务端、不写 `user://settings.cfg`，所有节点忽略鼠标。

## 2. 按包取图

现有 `GamePackArt.texture()`、`plate_content()`、`plate_style()`、`GameTurnBadge`、`RiverGoldPill`、`GameIconButton`、`RegionOverlay` 都经 `Appearance.hud_asset()` 取**当前选中包**，不能直接用于预览其它包。本轮补齐按包入口，不临时改全局选择：

- `Appearance.pack_bg_asset(pack_id, file_name)`：与既有 `pack_hud_asset` 对称，按包取 `ui/bg/` 文件，缺图回退默认包；`preview_path()` 改为它的分区材质快捷入口。两处共用私有 `_pack_file()`。
- `GamePackArt.texture_for(pack_id, asset)`：按包加载 HUD 贴图，缓存键仍是解析后的路径，切换包不会串图。
- `GamePackArt.plate_content_for(pack_id, asset)` / `plate_content_rect_for(pack_id, asset, plate_rect)`：按包取底板可读内容区并映射到目标矩形；原无 `_for` 的接口委托给它们，行为不变。
- `GamePackArt.draw_plate()` 本身只接收纹理，直接复用；数字字形继续用 `font_at(pack_hud_asset(pack_id, DIGITS_FONT))`。

## 3. 预览组件

新增 `client/pages/account/account_game_preview.gd`（`AccountGamePreview`），只读合成一屏对局页：

- 尺寸取 `ScreenProfile.base_canvas()`，按对局页的页边距、`rail-width`、`stage_metric` 与舞台间距排布；手机档与对局页一致整组贴底。弹窗按 `image_width / 画布宽` 整体缩放，不改变合成内部尺寸。
- 图层顺序：分区底图 → 手牌卷轴 → 8 个座位框 → 商店操作行 → 商店区域提示与 6 个卡位 → 河道（水面、回合、金币、倒计时）→ 棋盘区域提示与 7 个卡位 → 英雄行 → 10 张手牌。
- 卡位用 `Panel`（`raised-flush`）+ `CardFrame` 表达空卡框；座位框用 `Panel` 倒角描边 + `Avatar` + `HpBar`；商店操作行复用 `GameHeroCard` 的售货员占位，图标叠包内 `frame.png`、图标贴图与 `CornerBadge` 费用牌；英雄行用 `GameHeroCard` 占位 + 三枚技能框。卡面、头像与技能图标属于内容资源，不随包切换。
- 河道文案固定为回合 `3`、金币 `10/10`、倒计时 `01:23`；底板文字用该包 `digits.fnt` 与 `plate_text_color_for(pack_id)`。
- 卷轴足迹沿用 `GameHandScroll.SCROLL_RECT`（1280 画布 1164×176），按画布宽缩放后中心对齐手牌组件中心；区域提示沿用 928×158 与卡宽的比例缩放。
- 所有节点 `MOUSE_FILTER_IGNORE`；缺图时不创建对应层，不阻塞其它层。

## 4. 弹窗

- `AccountPackPreview` 移除大图 `TextureRect`、HUD 材质条与数字样本，改为一个裁剪容器内放 `AccountGamePreview` 并整体缩放。
- 整页高度上限比例由 0.46 提高到 0.62，宽度上限仍为视口 84% 与 960；标题、说明与按钮的布局不变。
- 移除大图往返缩放；保留遮罩渐显与面板缩放淡入/收起。
- 文案：`ui.appearance.preview_hud` 替换为 `ui.appearance.preview_page`（zh-Hans「对局页预览」、en「Game page preview」）。

## 5. 影响文件

- 代码：`client/autoload/appearance.gd`、`client/pages/game/game_pack_art.gd`、`client/pages/account/account_game_preview.gd`（新增）、`client/pages/account/account_pack_preview.gd`。
- 测试：`client/tests/ui_smoke_appearance.gd` 增加按包取图断言；`client/tests/ui_smoke_account.gd` 增加预览结构断言；新增 `client/tests/previews/account_game_preview.gd` 供 `make ui-preview` 单独装载。
- 文本：`client/text/zh-Hans.csv`、`client/text/en.csv`。
- 文档：本文、`docs/current/technical/client/textures.md`。

## 6. 验证

- `python3 scripts/validate_textures.py`：新增源码已登记。
- `make client-check`：GDScript 静态检查与客户端边界/样式/i18n 检查通过。
- `make client-smoke SMOKE=appearance,account`：按包解析与预览结构断言通过。
- `make ui-preview-check SETUP=res://tests/previews/account_game_preview.gd FIXTURE=none EXPECT=PreviewSeat=8`：真实窗口装载合成页并自检。
- `make ui-preview PAGE=account`：人工查看弹窗内整页预览与四个包的差异。

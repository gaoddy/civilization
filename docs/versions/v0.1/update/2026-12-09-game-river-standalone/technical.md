# 河道独立成图与河道内文字适配技术方案

状态：已实施

## 1. 边界

- 只改对局页的位置资源包：底图、`river_band.png`、回合/金币/倒计时底板上的文字。
- 不改页面布局、控件矩形、卡牌尺寸、文字内容、交互与其它页面。
- 底板贴图与图标本身不重出，只重出河道条；数字图集做一次单色化与字号归一。

## 2. 底图重出

- 四包 × 桌面/平板/手机共 12 张 `bg_game_surface.png`，16:9、2K 出图，桌面/平板缩放到 1280×720、手机 960×540。
- 相对上一版底图，删除河道/长城/台基带的全部描述，改为「夜空以下一整块连续纸面/石面」；其余构图（夜空比例、四周装饰、卷轴角）不变。
- 夜空：桌面/平板 8%、手机 6%。中国风两包仍用二十八宿，希腊包仍用希腊神话星座。
- 夜空底色按包写入提示词并重新出图，不改旧图：默认靛蓝 `#0a1018`、`china_ink` 墨蓝黑 `#12191d`、`china_palace` 暖褐黑 `#1d100d`、`greece_marble` 爱琴海墨绿 `#0c1a1e`。
- 座位栏框不参与底图生成，出图后按包把 `docs/current/technical/client/seat-frames/<包>.png`（88×700 RGBA）合成回底图：桌面/平板贴 `(16,12)`，手机纵向缩放到 88×530 贴 `(6,6)`；框图层沿用 2026-12-09 生成的四张窄条素材，避免重出底图时丢失。
- 提示词与实测偏差写入 `docs/current/technical/client/image-generation/packs/README.md`。

## 3. 河道条

- 四包各一张 `river_band.png`，1408×96，16:9、2K 出图后按绿幕裁剪。
- 默认包：青绿水带，上下细金线，中段安静。
- `china_ink` / `china_palace`：长城顶部走道，纯平面俯视，上下垛口与两端方形敌楼；保留长城样式，不再用纸带/漆带盖住城墙。
- `greece_marble`：神殿台基带，三段石阶、浅刻回纹与两端俯视柱础。
- 河道条只承担视觉，不烘焙任何文字、图标或 UI；中段为回合/金币/倒计时留出安静区。

## 4. 数字字形统一

- 现有 `digits.png` 自带材质色（暖骨、墨、朱红/金、大理石），与底板文字色叠加后同一行出现两种颜色。
- 数字图集改为单色遮罩：RGB 全部置白，alpha 按亮度保留材质明暗：
  - `shade`：`a' = a * (0.45 + 0.55 * luminance)`，适合浅字深底或深字浅底的正向浮雕；用于默认、`china_palace`、`greece_marble`。
  - `ink`：`a' = a * (0.45 + 0.55 * (1 - luminance))`，适合墨色笔画；用于 `china_ink`。
- 运行时仍用 `font_color` 着色，中文与数字只取一个颜色（`plate_text_color()`）。
- BMFont 字号归一：`size` 与 `lineHeight` 从 176 改为 163，`base` 保持 140。字形墨高从约 0.795em 提到约 0.86em，与中文回退字体一致，解决数字比中文小一圈的问题。
- 变换与 `.fnt` 重写由 `scripts/restyle_pack_digits.py` 完成；`crop_pack_hud_sheet.py` 的数字布局同步使用归一后的 em。

## 5. 底板内容区与文字适配

- 为回合绶带、金币胶囊、倒计时牌各定义一张「包 → 内容区」表，内容区取底板可读中心，避开两端装饰：
  - `turn_plate`：默认 `(0.17,0.16,0.83,0.72)`；`china_ink` `(0.17,0.08,0.83,0.62)`；`china_palace` `(0.17,0.12,0.83,0.62)`；`greece_marble` `(0.17,0.16,0.83,0.72)`。
  - `gold_plate`：四包 `(0.13,0.18,0.87,0.82)`。
  - `countdown_plate`：四包 `(0.10,0.12,0.90,0.88)`。
- 三段绘制的内容区映射：两端按高度等比缩放，中段横向拉伸。给定底板目标高 `H`，内容区宽度 = `map(x1) - map(x0)`，高度 = `(y1-y0) * H`。
- 回合底板：`H = 字号 / (y1-y0)`，`W` 取使内容区宽度等于「文字宽 + 左右内边距」的值；底板的内容区中心对齐河道垂直中心，内容区左沿对齐回合文字左沿。
- 金币胶囊与倒计时牌尺寸不变；字号从令牌字号开始，按底板内容区收小到刚好放下文字与图标，不低于 `font-micro`。
- 回合文字招募/战斗统一 `font-body`（手机 `font-body-sm`），删除战斗的 `font-display`。
- 文字宽度用 `Font.get_string_size(...)` 量取，不再用 full-rect 标签的 `get_minimum_size()`。

## 6. 验证

- `make asset-compress`、`make client-import`：新 PNG 与 `.fnt` 的导入产物更新。
- `python3 scripts/validate_textures.py`：登记册与槽位一致。
- `make client-smoke SMOKE=side`、`SMOKE=combat`、`SMOKE=appearance`：河道结构、文字字号与回退。
- 逐包 `make ui-preview PAGE=game FIXTURE=game` 或本机截图：四包河道条、底图、文字颜色与溢出。
- `make client-check`、`make data-check-if-changed`。

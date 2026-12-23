# 图片生成需求列表

> 状态：已实现
> 范围：客户端全部图片的生成任务。路径相对仓库根；任务文档相对本文件。尺寸、画布与状态以本表为准，页面位置与构图见[图片素材索引](assets.md)，套图 prompt 见[资源包](packs/README.md)。

## 1. 口径

- `成品尺寸`：入库 PNG 的像素尺寸，校验脚本按此比对。
- `出图画布`：提交给模型的画布；程序生成或派生生成写生成方式。`缩放` 写实际比例，新任务优先整数倍。
- `内容位置`：背景图写分区比例或足迹；素材写拼图格位与使用位置。
- `数量`：具体路径固定为 1；含 `<id>`、`<page>` 的模式按匹配文件数校验。
- `状态`：`已生成`、`待生成`、`程序生成`、`派生生成`、`待接入`。
- `套图` 为 `default`、`china_ink`、`china_palace`、`greece_marble` 的行随资源包切换；`四包` 表示同一任务四套包各一份；`content` 行不进资源包（大厅主视觉、应用图标、卡面、头像、技能图标、时代纹样等）。
- 手牌卷轴现有成品为派生裁切；三段出图（左轴 / 纸面 / 右轴）是可选重出路径，左右轴可用不同 prompt。
- 指向箭头与目标框要求醒目：箭头为粗实心并带深色描边，目标框只由四个粗 L 形角标组成、中心与四边中段全透空。2026-12-10 已更新提示词；水墨包已按新 prompt 重出，其余三包成品待重出，覆盖前状态保持 `已生成`。

## 2. 基础与页面背景（默认包）

| 任务 id | 套图 | 成品路径 | 数量 | 平台 | 成品尺寸 | 出图画布 | 缩放 | 内容位置/构图 | 生成方式 | 状态 | 任务文档 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| default-software-bg | default | `client/assets/common/ui/bg/bg_main.png` | 1 | 全平台 | 512×512 | 程序绘制 | 1× | 整屏铺底，中心椭圆提亮，无主体 | 程序生成 | 程序生成 | [software-bg/README.md](packs/default/pages/software-bg/README.md) |
| page-ambient-desktop | default | `client/assets/desktop/ui/bg/bg_<page>.png` | 9 | desktop | 512×512 | 1:1 2K | 等比缩放 | 均匀星点与星座线，任意裁切成立 | AI 出图 | 已生成 | [pages/README.md](packs/default/pages/README.md) |
| page-ambient-pad | default | `client/assets/pad/ui/bg/bg_<page>.png` | 9 | pad | 512×512 | 1:1 2K | 等比缩放 | 同上 | AI 出图 | 已生成 | [pages/README.md](packs/default/pages/README.md) |
| page-ambient-phone | default | `client/assets/phone/ui/bg/bg_<page>.png` | 9 | phone | 512×512 | 1:1 2K | 等比缩放 | 同上 | AI 出图 | 已生成 | [pages/README.md](packs/default/pages/README.md) |
| page-surface-desktop | default | `client/assets/desktop/ui/bg/bg_<page>_surface.png` | 9 | desktop | 1280×720 | 2816×1584 | 2.2× | 分区按 ui-wireframe 实测矩形；见 pages/README | AI 出图 | 已生成 | [pages/README.md](packs/default/pages/README.md) |
| page-surface-pad | default | `client/assets/pad/ui/bg/bg_<page>_surface.png` | 9 | pad | 1280×720 | 2816×1584 | 2.2× | 同上 | AI 出图 | 已生成 | [pages/README.md](packs/default/pages/README.md) |
| page-surface-phone | default | `client/assets/phone/ui/bg/bg_<page>_surface.png` | 2 | phone | 960×540 | 2816×1584 | 2.93× | 仅大厅与对局；其余页面回退 pad | AI 出图 | 已生成 | [pages/README.md](packs/default/pages/README.md) |

## 3. 对局默认包

| 任务 id | 套图 | 成品路径 | 数量 | 平台 | 成品尺寸 | 出图画布 | 缩放 | 内容位置/构图 | 生成方式 | 状态 | 任务文档 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| default-ambient-desktop | default | `client/assets/desktop/ui/bg/bg_game.png` | 1 | desktop | 512×512 | 1:1 2K | 等比缩放 | 天狼星与猎犬座；无主体 | AI 出图 | 已生成 | [pages/README.md](packs/default/pages/README.md) |
| default-ambient-pad | default | `client/assets/pad/ui/bg/bg_game.png` | 1 | pad | 512×512 | 1:1 2K | 等比缩放 | 同上 | AI 出图 | 已生成 | [pages/README.md](packs/default/pages/README.md) |
| default-ambient-phone | default | `client/assets/phone/ui/bg/bg_game.png` | 1 | phone | 512×512 | 1:1 2K | 等比缩放 | 同上 | AI 出图 | 已生成 | [pages/README.md](packs/default/pages/README.md) |
| default-surface-desktop | default | `client/assets/desktop/ui/bg/bg_game_surface.png` | 1 | desktop | 1280×720 | 2816×1584 | 2.2× | 整张连续纸面，四边等宽外缘；无分区线 | AI 出图 | 已生成 | [game/README.md](packs/default/pages/game/README.md) §2 |
| default-surface-pad | default | `client/assets/pad/ui/bg/bg_game_surface.png` | 1 | pad | 1280×720 | 2816×1584 | 2.2× | 四边等宽外缘；与桌面同一张缩放 | AI 出图 | 已生成 | [game/README.md](packs/default/pages/game/README.md) §2 |
| default-surface-phone | default | `client/assets/phone/ui/bg/bg_game_surface.png` | 1 | phone | 960×540 | 2816×1584 | 2.93× | 四边等宽外缘；与桌面同一张缩放 | AI 出图 | 已生成 | [game/README.md](packs/default/pages/game/README.md) §2 |
| default-hand-scroll | default | `client/assets/common/ui/bg/bg_hand_scroll.png` | 1 | 全平台 | 1164×176 | 从分区材质裁出 | 1× | 足迹 `(108,544)–(1272,720)`；三段 左轴 64 / 纸面 1036 / 右轴 64；原处补干净纸面 | 派生生成 | 派生生成 | [game/README.md](packs/default/pages/game/README.md) §3 |
| default-seat-frame | default | `docs/current/technical/client/seat-frames/default.png` | 1 | desktop/pad/phone | 88×700 | 未登记 | 1× | 桌面/平板贴 `(16,12)`；手机纵向缩至 88×530 贴 `(6,6)` | AI 出图 | 已生成 | [game/README.md](packs/default/pages/game/README.md) §2.4 |
| default-hud-icons | default | `client/assets/common/ui/hud/icon_*.png` | 3 | 全平台 | 256×256 | 2×2 拼图 | 裁切后缩放 | 升级/刷新/冻结；纯绿底；图标为不透明方底牌 | 拼图裁切 | 已生成 | [hud/tasks.md](packs/default/hud/tasks.md) |
| default-hud-coin | default | `client/assets/common/ui/hud/coin_icon.png` | 1 | 全平台 | 256×256 | 2×2 拼图 | 裁切后缩放 | 金币图标；纯绿底 | 拼图裁切 | 已生成 | [hud/tasks.md](packs/default/hud/tasks.md) |
| default-hud-plates | default | `client/assets/common/ui/hud/*_plate.png` | 3 | 全平台 | 512×256 | 2×2 拼图 | 裁切后缩放 | 回合/金币/倒计时；中段留安静区 | 拼图裁切 | 已生成 | [hud/tasks.md](packs/default/hud/tasks.md) |
| default-hud-frame | default | `client/assets/common/ui/hud/frame.png` | 1 | 全平台 | 256×256 | 2×2 拼图 | 裁切后缩放 | 中心透明，四周闭合 | 拼图裁切 | 已生成 | [hud/tasks.md](packs/default/hud/tasks.md) |
| default-hud-aim-arrow | default | `client/assets/common/ui/hud/aim_arrow.png` | 1 | 全平台 | 256×128 | 1×2 拼图 | 裁切后缩放 | 粗实心右向箭头，深描边，高对比；纯绿底 | 拼图裁切 | 已生成 | [hud/tasks.md](packs/default/hud/tasks.md) |
| default-hud-aim-frame | default | `client/assets/common/ui/hud/aim_target_frame.png` | 1 | 全平台 | 384×384 | 1×2 拼图 | 裁切后缩放 | 四角粗 L 形角标；中心与边中段透明 | 拼图裁切 | 已生成 | [hud/tasks.md](packs/default/hud/tasks.md) |
| default-hud-aim-line | default | `client/assets/common/ui/hud/aim_guide_line.png` | 1 | 全平台 | 128×40 | 单张 | 抠绿后缩放 | 粗实心横向笔触虚线段，深描边 | 拼图裁切 | 待生成 | [hud/tasks.md](packs/default/hud/tasks.md) §3.1 |
| default-hud-river | default | `client/assets/common/ui/hud/river_band.png` | 1 | 全平台 | 1408×96 | 16:9 2K | 抠绿后收紧 | 横向河道，中段安静 | 拼图裁切 | 已生成 | [hud/tasks.md](packs/default/hud/tasks.md) |
| default-hud-digits | default | `client/assets/common/ui/hud/digits.png` | 1 | 全平台 | 512×528 | 4×3 拼图 | 抠绿后按格裁切 | `0-9`、`.`、`k`；单色遮罩 | 拼图裁切 | 已生成 | [hud/tasks.md](packs/default/hud/tasks.md) |
| default-hud-shop-region | default | `client/assets/common/ui/hud/shop_region.png` | 1 | 全平台 | 928×158 | 3328×632 | 4× → 832×158；再左右各补 48px | 卡区 832 居中；上下 6px 露边；中央透明 | 派生生成 | 已生成 | [game/README.md](packs/default/pages/game/README.md) §2.6 |
| default-hud-board-region | default | `client/assets/common/ui/hud/board_region.png` | 1 | 全平台 | 928×158 | 3328×632 | 4× → 832×158；再左右各补 48px | 卡区 832 居中；上下 6px 露边；中央透明 | 派生生成 | 已生成 | [game/README.md](packs/default/pages/game/README.md) §2.6 |

- `digits.fnt` 与 `digits.png` 同批生成，不入表；字段见[纹理登记册](../textures.md) §1.4。

## 4. 风格资源包

每包与默认包同构：对局 5 张（氛围图三端各 1 张、分区材质 1 张、桌面卷轴 1 张）、HUD 15 张、座位栏框 1 张；三个风格包另有 9 页背景任务（待生成，客户端未接入）。以下三表省略「套图」列，表名即包名。

### 4.1 `china_ink`

| 任务 id | 成品路径 | 数量 | 平台 | 成品尺寸 | 出图画布 | 缩放 | 内容位置/构图 | 生成方式 | 状态 | 任务文档 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| china-ink-software-bg | `client/assets/packs/china_ink/common/ui/bg/bg_main.png` | 1 | 全平台 | 512×512 | 1:1 2K | 等比缩放 | 整屏铺底，均匀星点，无主体 | AI 出图 | 待生成 | [software-bg/README.md](packs/china_ink/pages/software-bg/README.md) |
| china-ink-ambient-desktop | `client/assets/packs/china_ink/desktop/ui/bg/bg_game.png` | 1 | desktop | 512×512 | 1:1 2K | 等比缩放 | 二十八宿，墨蓝黑夜空 | AI 出图 | 已生成 | [master.md](packs/china_ink/master.md) |
| china-ink-ambient-pad | `client/assets/packs/china_ink/pad/ui/bg/bg_game.png` | 1 | pad | 512×512 | 1:1 2K | 等比缩放 | 同上 | AI 出图 | 已生成 | [master.md](packs/china_ink/master.md) |
| china-ink-ambient-phone | `client/assets/packs/china_ink/phone/ui/bg/bg_game.png` | 1 | phone | 512×512 | 1:1 2K | 等比缩放 | 同上 | AI 出图 | 已生成 | [master.md](packs/china_ink/master.md) |
| china-ink-surface-desktop | `client/assets/packs/china_ink/desktop/ui/bg/bg_game_surface.png` | 1 | desktop | 1280×720 | 2816×1584 | 2.2× | 冷灰宣纸，四边等宽外缘 | AI 出图 | 已生成 | [game/README.md](packs/china_ink/pages/game/README.md) §2 |
| china-ink-surface-pad | `client/assets/packs/china_ink/pad/ui/bg/bg_game_surface.png` | 1 | pad | 1280×720 | 2816×1584 | 2.2× | 同上，与桌面同一张缩放 | AI 出图 | 已生成 | [game/README.md](packs/china_ink/pages/game/README.md) §2 |
| china-ink-surface-phone | `client/assets/packs/china_ink/phone/ui/bg/bg_game_surface.png` | 1 | phone | 960×540 | 2816×1584 | 2.93× | 四边等宽外缘；与桌面同一张缩放 | AI 出图 | 已生成 | [game/README.md](packs/china_ink/pages/game/README.md) §2 |
| china-ink-hand-scroll | `client/assets/packs/china_ink/common/ui/bg/bg_hand_scroll.png` | 1 | 全平台 | 1164×176 | 整张 4656×704（1164×176 的 4×） | 4× | 同默认包足迹；中间纸面、两端木质轴头；底部 32px 透空；底图足迹不补面 | AI 出图 | 已生成 | [game/README.md](packs/china_ink/pages/game/README.md) §6.4 |
| china-ink-seat-frame | `docs/current/technical/client/seat-frames/china_ink.png` | 1 | 全平台 | 88×700 | 未登记 | 1× | 同默认包足迹 | AI 出图 | 已生成 | [game/README.md](packs/china_ink/pages/game/README.md) §2.4 |
| china-ink-hud-icons | `client/assets/packs/china_ink/common/ui/hud/icon_*.png` | 3 | 全平台 | 256×256 | 2×2 拼图 | 裁切后缩放 | 纯绿底；图标为不透明方底牌 | 拼图裁切 | 已生成 | [hud/tasks.md](packs/china_ink/hud/tasks.md) |
| china-ink-hud-coin | `client/assets/packs/china_ink/common/ui/hud/coin_icon.png` | 1 | 全平台 | 256×256 | 2×2 拼图 | 裁切后缩放 | 方孔钱 | 拼图裁切 | 已生成 | [hud/tasks.md](packs/china_ink/hud/tasks.md) |
| china-ink-hud-plates | `client/assets/packs/china_ink/common/ui/hud/*_plate.png` | 3 | 全平台 | 512×256 | 2×2 拼图 | 裁切后缩放 | 宣纸与朱砂 | 拼图裁切 | 已生成 | [hud/tasks.md](packs/china_ink/hud/tasks.md) |
| china-ink-hud-frame | `client/assets/packs/china_ink/common/ui/hud/frame.png` | 1 | 全平台 | 256×256 | 2×2 拼图 | 裁切后缩放 | 中心透明 | 拼图裁切 | 已生成 | [hud/tasks.md](packs/china_ink/hud/tasks.md) |
| china-ink-hud-aim-arrow | `client/assets/packs/china_ink/common/ui/hud/aim_arrow.png` | 1 | 全平台 | 256×128 | 1×2 拼图 | 裁切后缩放 | 粗实心朱砂箭头，黑描边 | 拼图裁切 | 已生成 | [hud/tasks.md](packs/china_ink/hud/tasks.md) |
| china-ink-hud-aim-frame | `client/assets/packs/china_ink/common/ui/hud/aim_target_frame.png` | 1 | 全平台 | 384×384 | 1×2 拼图 | 裁切后缩放 | 四角粗 L 形朱砂角标；中心与边中段透明 | 拼图裁切 | 已生成 | [hud/tasks.md](packs/china_ink/hud/tasks.md) |
| china-ink-hud-aim-line | `client/assets/packs/china_ink/common/ui/hud/aim_guide_line.png` | 1 | 全平台 | 128×40 | 单张 | 抠绿后缩放 | 粗实心朱砂笔触虚线段，黑描边 | 拼图裁切 | 已生成 | [hud/tasks.md](packs/china_ink/hud/tasks.md) §3.1 |
| china-ink-hud-river | `client/assets/packs/china_ink/common/ui/hud/river_band.png` | 1 | 全平台 | 1408×96 | 16:9 2K | 抠绿后收紧 | 淡墨水面，可含远山/长城剪影，中段安静 | 拼图裁切 | 已生成 | [hud/tasks.md](packs/china_ink/hud/tasks.md) |
| china-ink-hud-digits | `client/assets/packs/china_ink/common/ui/hud/digits.png` | 1 | 全平台 | 512×528 | 4×3 拼图 | 抠绿后按格裁切 | 单色遮罩 | 拼图裁切 | 已生成 | [hud/tasks.md](packs/china_ink/hud/tasks.md) |
| china-ink-hud-shop-region | `client/assets/packs/china_ink/common/ui/hud/shop_region.png` | 1 | 全平台 | 928×158 | 3328×632 | 4× → 832×158；再左右各补 48px | 卡区 832 居中；上下 6px 露边；中央透明 | 派生生成 | 已生成 | [game/README.md](packs/china_ink/pages/game/README.md) §2.6 |
| china-ink-hud-board-region | `client/assets/packs/china_ink/common/ui/hud/board_region.png` | 1 | 全平台 | 928×158 | 3328×632 | 4× → 832×158；再左右各补 48px | 卡区 832 居中；上下 6px 露边；中央透明 | 派生生成 | 已生成 | [game/README.md](packs/china_ink/pages/game/README.md) §2.6 |
| china-ink-page-ambient | `client/assets/packs/china_ink/*/ui/bg/bg_<page>.png` | 27 | 三端 | 512×512 | 1:1 2K | 等比缩放 | 同默认包分区比例 | AI 出图 | 待生成 | [pages/README.md](packs/china_ink/pages/README.md) |
| china-ink-page-surface-desktop | `client/assets/packs/china_ink/desktop/ui/bg/bg_<page>_surface.png` | 9 | desktop | 1280×720 | 2816×1584 | 2.2× | 同默认包分区比例 | AI 出图 | 待生成 | [pages/README.md](packs/china_ink/pages/README.md) |
| china-ink-page-surface-pad | `client/assets/packs/china_ink/pad/ui/bg/bg_<page>_surface.png` | 9 | pad | 1280×720 | 2816×1584 | 2.2× | 同上 | AI 出图 | 待生成 | [pages/README.md](packs/china_ink/pages/README.md) |
| china-ink-page-surface-phone | `client/assets/packs/china_ink/phone/ui/bg/bg_<page>_surface.png` | 2 | phone | 960×540 | 2816×1584 | 2.93× | 仅大厅与对局 | AI 出图 | 待生成 | [pages/README.md](packs/china_ink/pages/README.md) |

### 4.2 `china_palace`

| 任务 id | 成品路径 | 数量 | 平台 | 成品尺寸 | 出图画布 | 缩放 | 内容位置/构图 | 生成方式 | 状态 | 任务文档 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| china-palace-software-bg | `client/assets/packs/china_palace/common/ui/bg/bg_main.png` | 1 | 全平台 | 512×512 | 1:1 2K | 等比缩放 | 整屏铺底，均匀星点，无主体 | AI 出图 | 待生成 | [software-bg/README.md](packs/china_palace/pages/software-bg/README.md) |
| china-palace-ambient-desktop | `client/assets/packs/china_palace/desktop/ui/bg/bg_game.png` | 1 | desktop | 512×512 | 1:1 2K | 等比缩放 | 二十八宿，暖褐黑夜空 | AI 出图 | 已生成 | [master.md](packs/china_palace/master.md) |
| china-palace-ambient-pad | `client/assets/packs/china_palace/pad/ui/bg/bg_game.png` | 1 | pad | 512×512 | 1:1 2K | 等比缩放 | 同上 | AI 出图 | 已生成 | [master.md](packs/china_palace/master.md) |
| china-palace-ambient-phone | `client/assets/packs/china_palace/phone/ui/bg/bg_game.png` | 1 | phone | 512×512 | 1:1 2K | 等比缩放 | 同上 | AI 出图 | 已生成 | [master.md](packs/china_palace/master.md) |
| china-palace-surface-desktop | `client/assets/packs/china_palace/desktop/ui/bg/bg_game_surface.png` | 1 | desktop | 1280×720 | 2816×1584 | 2.2× | 暖米纸，四边等宽外缘 | AI 出图 | 已生成 | [game/README.md](packs/china_palace/pages/game/README.md) §2 |
| china-palace-surface-pad | `client/assets/packs/china_palace/pad/ui/bg/bg_game_surface.png` | 1 | pad | 1280×720 | 2816×1584 | 2.2× | 同上，与桌面同一张缩放 | AI 出图 | 已生成 | [game/README.md](packs/china_palace/pages/game/README.md) §2 |
| china-palace-surface-phone | `client/assets/packs/china_palace/phone/ui/bg/bg_game_surface.png` | 1 | phone | 960×540 | 2816×1584 | 2.93× | 四边等宽外缘；与桌面同一张缩放 | AI 出图 | 已生成 | [game/README.md](packs/china_palace/pages/game/README.md) §2 |
| china-palace-hand-scroll | `client/assets/packs/china_palace/common/ui/bg/bg_hand_scroll.png` | 1 | 全平台 | 1164×176 | 三段分别出图（64×176 / 1036×176 / 64×176） | 1× | 同默认包足迹；左轴 64 / 纸面 1036 / 右轴 64 | AI 出图 | 已生成 | [game/README.md](packs/china_palace/pages/game/README.md) §3 |
| china-palace-seat-frame | `docs/current/technical/client/seat-frames/china_palace.png` | 1 | 全平台 | 88×700 | 未登记 | 1× | 同默认包足迹 | AI 出图 | 已生成 | [game/README.md](packs/china_palace/pages/game/README.md) §2.4 |
| china-palace-hud-icons | `client/assets/packs/china_palace/common/ui/hud/icon_*.png` | 3 | 全平台 | 256×256 | 1:1 2K 拼图（2048×2048） | 裁切后缩放 | 纯绿底；图标为不透明方底牌 | 拼图裁切 | 已生成 | [hud/tasks.md](packs/china_palace/hud/tasks.md) |
| china-palace-hud-coin | `client/assets/packs/china_palace/common/ui/hud/coin_icon.png` | 1 | 全平台 | 256×256 | 1:1 2K 拼图（2048×2048） | 裁切后缩放 | 方孔钱 | 拼图裁切 | 已生成 | [hud/tasks.md](packs/china_palace/hud/tasks.md) |
| china-palace-hud-plates | `client/assets/packs/china_palace/common/ui/hud/*_plate.png` | 3 | 全平台 | 512×256 | 1:1 2K 拼图（2048×2048） | 裁切后缩放 | 土黄纸与朱红漆 | 拼图裁切 | 已生成 | [hud/tasks.md](packs/china_palace/hud/tasks.md) |
| china-palace-hud-frame | `client/assets/packs/china_palace/common/ui/hud/frame.png` | 1 | 全平台 | 256×256 | 1:1 2K 拼图（2048×2048） | 裁切后缩放 | 中心透明 | 拼图裁切 | 已生成 | [hud/tasks.md](packs/china_palace/hud/tasks.md) |
| china-palace-hud-aim-arrow | `client/assets/packs/china_palace/common/ui/hud/aim_arrow.png` | 1 | 全平台 | 256×128 | 16:9 2K 拼图（2816×1584） | 裁切后缩放 | 粗实心金色箭头，朱红描边 | 拼图裁切 | 已生成 | [hud/tasks.md](packs/china_palace/hud/tasks.md) |
| china-palace-hud-aim-frame | `client/assets/packs/china_palace/common/ui/hud/aim_target_frame.png` | 1 | 全平台 | 384×384 | 16:9 2K 拼图（2816×1584） | 裁切后缩放 | 四角粗 L 形金/朱红角标；中心与边中段透明 | 拼图裁切 | 已生成 | [hud/tasks.md](packs/china_palace/hud/tasks.md) |
| china-palace-hud-aim-line | `client/assets/packs/china_palace/common/ui/hud/aim_guide_line.png` | 1 | 全平台 | 128×40 | 单张 | 抠绿后缩放 | 粗实心金色笔触虚线段，朱红描边 | 拼图裁切 | 待生成 | [hud/tasks.md](packs/china_palace/hud/tasks.md) §3.1 |
| china-palace-hud-river | `client/assets/packs/china_palace/common/ui/hud/river_band.png` | 1 | 全平台 | 1408×96 | 16:9 2K（2816×1584） | 抠绿后收紧 | 汉白玉栏杆御道 | 拼图裁切 | 已生成 | [hud/tasks.md](packs/china_palace/hud/tasks.md) |
| china-palace-hud-digits | `client/assets/packs/china_palace/common/ui/hud/digits.png` | 1 | 全平台 | 512×528 | 1:1 2K 拼图（2048×2048） | 抠绿后按格裁切 | 单色遮罩 | 拼图裁切 | 已生成 | [hud/tasks.md](packs/china_palace/hud/tasks.md) |
| china-palace-hud-shop-region | `client/assets/packs/china_palace/common/ui/hud/shop_region.png` | 1 | 全平台 | 928×158 | 3328×632 | 4× → 832×158；再左右各补 48px | 卡区 832 居中；上下 6px 露边；中央透明 | 派生生成 | 已生成 | [game/README.md](packs/china_palace/pages/game/README.md) §2.6 |
| china-palace-hud-board-region | `client/assets/packs/china_palace/common/ui/hud/board_region.png` | 1 | 全平台 | 928×158 | 3328×632 | 4× → 832×158；再左右各补 48px | 卡区 832 居中；上下 6px 露边；中央透明 | 派生生成 | 已生成 | [game/README.md](packs/china_palace/pages/game/README.md) §2.6 |
| china-palace-page-ambient | `client/assets/packs/china_palace/*/ui/bg/bg_<page>.png` | 27 | 三端 | 512×512 | 1:1 2K | 等比缩放 | 同默认包分区比例 | AI 出图 | 待生成 | [pages/README.md](packs/china_palace/pages/README.md) |
| china-palace-page-surface-desktop | `client/assets/packs/china_palace/desktop/ui/bg/bg_<page>_surface.png` | 9 | desktop | 1280×720 | 2816×1584 | 2.2× | 同默认包分区比例 | AI 出图 | 待生成 | [pages/README.md](packs/china_palace/pages/README.md) |
| china-palace-page-surface-pad | `client/assets/packs/china_palace/pad/ui/bg/bg_<page>_surface.png` | 9 | pad | 1280×720 | 2816×1584 | 2.2× | 同上 | AI 出图 | 待生成 | [pages/README.md](packs/china_palace/pages/README.md) |
| china-palace-page-surface-phone | `client/assets/packs/china_palace/phone/ui/bg/bg_<page>_surface.png` | 2 | phone | 960×540 | 2816×1584 | 2.93× | 仅大厅与对局 | AI 出图 | 待生成 | [pages/README.md](packs/china_palace/pages/README.md) |

### 4.3 `greece_marble`

| 任务 id | 成品路径 | 数量 | 平台 | 成品尺寸 | 出图画布 | 缩放 | 内容位置/构图 | 生成方式 | 状态 | 任务文档 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| greece-software-bg | `client/assets/packs/greece_marble/common/ui/bg/bg_main.png` | 1 | 全平台 | 512×512 | 1:1 2K | 等比缩放 | 整屏铺底，均匀星点，无主体 | AI 出图 | 待生成 | [software-bg/README.md](packs/greece_marble/pages/software-bg/README.md) |
| greece-ambient-desktop | `client/assets/packs/greece_marble/desktop/ui/bg/bg_game.png` | 1 | desktop | 512×512 | 1:1 2K | 等比缩放 | 希腊神话星座，墨绿夜空 | AI 出图 | 已生成 | [master.md](packs/greece_marble/master.md) |
| greece-ambient-pad | `client/assets/packs/greece_marble/pad/ui/bg/bg_game.png` | 1 | pad | 512×512 | 1:1 2K | 等比缩放 | 同上 | AI 出图 | 已生成 | [master.md](packs/greece_marble/master.md) |
| greece-ambient-phone | `client/assets/packs/greece_marble/phone/ui/bg/bg_game.png` | 1 | phone | 512×512 | 1:1 2K | 等比缩放 | 同上 | AI 出图 | 已生成 | [master.md](packs/greece_marble/master.md) |
| greece-surface-desktop | `client/assets/packs/greece_marble/desktop/ui/bg/bg_game_surface.png` | 1 | desktop | 1280×720 | 2816×1584 | 2.2× | 浅灰米大理石，四边等宽外缘 | AI 出图 | 已生成 | [game/README.md](packs/greece_marble/pages/game/README.md) §2 |
| greece-surface-pad | `client/assets/packs/greece_marble/pad/ui/bg/bg_game_surface.png` | 1 | pad | 1280×720 | 2816×1584 | 2.2× | 同上，与桌面同一张缩放 | AI 出图 | 已生成 | [game/README.md](packs/greece_marble/pages/game/README.md) §2 |
| greece-surface-phone | `client/assets/packs/greece_marble/phone/ui/bg/bg_game_surface.png` | 1 | phone | 960×540 | 2816×1584 | 2.93× | 四边等宽外缘；与桌面同一张缩放 | AI 出图 | 已生成 | [game/README.md](packs/greece_marble/pages/game/README.md) §2 |
| greece-hand-scroll | `client/assets/packs/greece_marble/common/ui/bg/bg_hand_scroll.png` | 1 | 全平台 | 1164×176 | 从分区材质裁出 | 1× | 同默认包足迹；三段 左轴 64 / 纸面 1036 / 右轴 64 | 派生生成 | 派生生成 | [game/README.md](packs/greece_marble/pages/game/README.md) §3 |
| greece-seat-frame | `docs/current/technical/client/seat-frames/greece_marble.png` | 1 | 全平台 | 88×700 | 未登记 | 1× | 同默认包足迹 | AI 出图 | 已生成 | [game/README.md](packs/greece_marble/pages/game/README.md) §2.4 |
| greece-hud-icons | `client/assets/packs/greece_marble/common/ui/hud/icon_*.png` | 3 | 全平台 | 256×256 | 2×2 拼图 | 裁切后缩放 | 纯绿底；图标为不透明方底牌 | 拼图裁切 | 已生成 | [hud/tasks.md](packs/greece_marble/hud/tasks.md) |
| greece-hud-coin | `client/assets/packs/greece_marble/common/ui/hud/coin_icon.png` | 1 | 全平台 | 256×256 | 2×2 拼图 | 裁切后缩放 | 方孔钱 | 拼图裁切 | 已生成 | [hud/tasks.md](packs/greece_marble/hud/tasks.md) |
| greece-hud-plates | `client/assets/packs/greece_marble/common/ui/hud/*_plate.png` | 3 | 全平台 | 512×256 | 2×2 拼图 | 裁切后缩放 | 大理石与青铜金 | 拼图裁切 | 已生成 | [hud/tasks.md](packs/greece_marble/hud/tasks.md) |
| greece-hud-frame | `client/assets/packs/greece_marble/common/ui/hud/frame.png` | 1 | 全平台 | 256×256 | 2×2 拼图 | 裁切后缩放 | 中心透明 | 拼图裁切 | 已生成 | [hud/tasks.md](packs/greece_marble/hud/tasks.md) |
| greece-hud-aim-arrow | `client/assets/packs/greece_marble/common/ui/hud/aim_arrow.png` | 1 | 全平台 | 256×128 | 1×2 拼图 | 裁切后缩放 | 粗实心青铜金箭头，深描边 | 拼图裁切 | 已生成 | [hud/tasks.md](packs/greece_marble/hud/tasks.md) |
| greece-hud-aim-frame | `client/assets/packs/greece_marble/common/ui/hud/aim_target_frame.png` | 1 | 全平台 | 384×384 | 1×2 拼图 | 裁切后缩放 | 四角粗 L 形青铜金角标；中心与边中段透明 | 拼图裁切 | 已生成 | [hud/tasks.md](packs/greece_marble/hud/tasks.md) |
| greece-hud-aim-line | `client/assets/packs/greece_marble/common/ui/hud/aim_guide_line.png` | 1 | 全平台 | 128×40 | 单张 | 抠绿后缩放 | 粗实心青铜金笔触虚线段，深描边 | 拼图裁切 | 待生成 | [hud/tasks.md](packs/greece_marble/hud/tasks.md) §3.1 |
| greece-hud-river | `client/assets/packs/greece_marble/common/ui/hud/river_band.png` | 1 | 全平台 | 1408×96 | 16:9 2K | 抠绿后收紧 | 神殿台基带 | 拼图裁切 | 已生成 | [hud/tasks.md](packs/greece_marble/hud/tasks.md) |
| greece-hud-digits | `client/assets/packs/greece_marble/common/ui/hud/digits.png` | 1 | 全平台 | 512×528 | 4×3 拼图 | 抠绿后按格裁切 | 单色遮罩 | 拼图裁切 | 已生成 | [hud/tasks.md](packs/greece_marble/hud/tasks.md) |
| greece-hud-shop-region | `client/assets/packs/greece_marble/common/ui/hud/shop_region.png` | 1 | 全平台 | 928×158 | 3328×632 | 4× → 832×158；再左右各补 48px | 卡区 832 居中；上下 6px 露边；中央透明 | 派生生成 | 已生成 | [game/README.md](packs/greece_marble/pages/game/README.md) §2.6 |
| greece-hud-board-region | `client/assets/packs/greece_marble/common/ui/hud/board_region.png` | 1 | 全平台 | 928×158 | 3328×632 | 4× → 832×158；再左右各补 48px | 卡区 832 居中；上下 6px 露边；中央透明 | 派生生成 | 已生成 | [game/README.md](packs/greece_marble/pages/game/README.md) §2.6 |
| greece-page-ambient | `client/assets/packs/greece_marble/*/ui/bg/bg_<page>.png` | 27 | 三端 | 512×512 | 1:1 2K | 等比缩放 | 同默认包分区比例 | AI 出图 | 待生成 | [pages/README.md](packs/greece_marble/pages/README.md) |
| greece-page-surface-desktop | `client/assets/packs/greece_marble/desktop/ui/bg/bg_<page>_surface.png` | 9 | desktop | 1280×720 | 2816×1584 | 2.2× | 同默认包分区比例 | AI 出图 | 待生成 | [pages/README.md](packs/greece_marble/pages/README.md) |
| greece-page-surface-pad | `client/assets/packs/greece_marble/pad/ui/bg/bg_<page>_surface.png` | 9 | pad | 1280×720 | 2816×1584 | 2.2× | 同上 | AI 出图 | 待生成 | [pages/README.md](packs/greece_marble/pages/README.md) |
| greece-page-surface-phone | `client/assets/packs/greece_marble/phone/ui/bg/bg_<page>_surface.png` | 2 | phone | 960×540 | 2816×1584 | 2.93× | 仅大厅与对局 | AI 出图 | 待生成 | [pages/README.md](packs/greece_marble/pages/README.md) |

## 5. 内容图片

| 任务 id | 套图 | 成品路径 | 数量 | 平台 | 成品尺寸 | 出图画布 | 缩放 | 内容位置/构图 | 生成方式 | 状态 | 任务文档 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| lobby-hall | content | `client/assets/common/ui/lobby/lobby_hall.png` | 1 | desktop/pad/phone | 1600×1000 | 1600×1000 | 1× | 大厅左栏，cover 铺满，主体避开左右各 10% | AI 出图 | 已生成 | [assets.md §2.4](assets.md#24-大厅主视觉) |
| coin-icon | content | `client/assets/common/ui/icons/coin.png` | 1 | 全平台 | 256×256 | 1024×1024 | 4× | 方孔钱，透明背景，12–15px 可辨 | AI 出图 | 已生成 | [assets.md §2.6](assets.md#26-金币图标) |
| app-icon | content | `client/icon.png` | 1 | 全平台 | 1024×1024 | SVG 渲染 | 1× | 断环、盘面与星；80% 安全区 | 程序生成 | 程序生成 | [app-icon.md](content/app-icon.md) |
| boot-splash | content | `client/boot_splash.png` | 1 | 全平台 | 640×360 | SVG 渲染 | 1× | 透明底；断环托星主形 + 「文明战旗」金渐变字标与英文副标 | 程序生成 | 程序生成 | [boot-splash.md](content/boot-splash.md) |
| card-cover | content | `client/assets/common/cards/faces/card_<id>_face.png` | 686 | 全平台 | 448×584 | 448×576 | 宽等比、高重采样 | 正面半身居中；卡面 112:146 | AI 出图 | 已生成 | [card-covers.md](content/card-covers.md) |
| hero-portrait | content | `client/assets/common/characters/portraits/ch_<id>_full.png` | 43 | 全平台 | 1024×1536 | 1024×1536 | 1× | 半身立绘，去水印；运行时不渲染 | AI 出图 | 已生成 | [card-covers.md](content/card-covers.md) |
| seller-portrait | content | `client/assets/common/characters/portraits/seller_full.png` | 1 | 全平台 | 1024×1536 | 1024×1536 | 1× | 商店售货员立绘，派生头像 | AI 出图 | 已生成 | [assets.md §3](assets.md#3-排除项) |
| hero-avatar | content | `client/assets/common/characters/avatars/ch_<id>_ava.png` | 66 | 全平台 | 256×256 | 从立绘或卡面裁切 | 1× | 面部方形裁切 | 派生生成 | 派生生成 | [card-covers.md](content/card-covers.md) |
| seller-avatar | content | `client/assets/common/characters/avatars/seller_ava.png` | 1 | 全平台 | 256×256 | 从售货员立绘裁切 | 1× | 商店售货员头像 | 派生生成 | 派生生成 | [assets.md §3](assets.md#3-排除项) |
| user-avatar | content | `client/assets/common/characters/user_avatars/ua_<id>.png` | 25 | 全平台 | 256×256 | 未登记 | 1× | 账号头像，5×5 选择网格 | 未登记 | 已生成 | [assets.md §3](assets.md#3-排除项) |
| skill-icon | content | `client/assets/common/ui/skill-icons/<id>.png` | 66 | 全平台 | 128×128 | 1024×1024 拼图 | 8× | 3×3 / 2×2 拼版，单主体徽记 | 拼图裁切 | 已生成 | [skill-icons.md](content/skill-icons.md) |
| era-pattern | content | `client/assets/common/patterns/era_<n>_pattern.png` | 7 | 全平台 | 512×512 | 未登记 | 1× | 时代纹样，低对比 | 未登记 | 已生成 | [assets.md §3](assets.md#3-排除项) |
| corner-badges-default | 四包 | `client/assets/common/ui/corner-badges/*.png` | 3 | 全平台 | 256×256 | 4×3 拼图 | 裁切后缩放 | 费用/攻击/生命；中心留空，四包各一套 | 拼图裁切 | 已生成 | [corner-badges.md](content/corner-badges.md) |
| corner-badges-packs | 四包 | `client/assets/packs/*/common/ui/corner-badges/*.png` | 9 | 全平台 | 256×256 | 4×3 拼图 | 裁切后缩放 | 同上，三个风格包 | 拼图裁切 | 已生成 | [corner-badges.md](content/corner-badges.md) |
| corner-eras-default | 四包 | `client/assets/common/ui/corner-badges/eras/*.png` | 7 | 全平台 | 256×256 | 4×4 / 4×3 拼图 | 裁切后缩放 | 七个时代象形；中心为象形，不叠数字 | 拼图裁切 | 已生成 | [corner-badges.md](content/corner-badges.md) |
| corner-eras-packs | 四包 | `client/assets/packs/*/common/ui/corner-badges/eras/*.png` | 21 | 全平台 | 256×256 | 4×4 / 4×3 拼图 | 裁切后缩放 | 同上，三个风格包 | 拼图裁切 | 已生成 | [corner-badges.md](content/corner-badges.md) |

## 6. 排除项

| 图片 | 数量与路径 | 说明文档 |
| --- | --- | --- |
| iOS App Store / Google Play / Steam 商店与渠道图 | 不进入客户端包 | [应用图标](content/app-icon.md) 的渠道表、[Google Play 发布](../../../../requirements/google-play-release.md)、[Steamworks 与商店页](../../../../requirements/steamworks-store.md) |

## 7. 相关文档

- [生成工具与后处理](tools.md)
- [图片素材索引](assets.md)
- [纹理登记册](../textures.md)
- [资源包](packs/README.md)

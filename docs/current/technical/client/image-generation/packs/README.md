# 资源包

> 状态：已实现
> 范围：对局页四套视觉资源包的套图总 prompt、任务 prompt 与共同约定。包清单与客户端切换规则见[决策 0005](../../../../../decisions/0005-board-resource-packs.md)，运行时槽位见[纹理登记册](../../textures.md) §1。

## 1. 四套包

| id | 名称 | 材质方向 | 页面背景 | 目录 |
| --- | --- | --- | --- | --- |
| `default` | 经典 | 暖羊皮纸、靛蓝星图、黄铜金 | 已生成 | [default](default/master.md) |
| `china_ink` | 水墨 | 冷灰宣纸、墨晕、朱砂 | 待生成 | [china_ink](china_ink/master.md) |
| `china_palace` | 宫阙 | 暖米纸、朱红漆、金色回纹 | 待生成 | [china_palace](china_palace/master.md) |
| `greece_marble` | 古希腊 | 浅灰米大理石、青铜金、神殿台基 | 待生成 | [greece_marble](greece_marble/master.md) |

- 四包共用同一套构图与分区比例，只替换材质方言；对局页布局、控件矩形、卡牌尺寸与玩法不随包变化。
- 页面背景当前只有 `default` 落盘；三个风格包的 `pages/` 是待生成任务，客户端尚未接入，接入前不生效。
- 每包目录：`master.md`（套图总 prompt）、`pages/`（每页一个目录 + `software-bg/`，对局页含分区材质与手牌卷轴）、`hud/`（HUD 拼图、河道与数字）。
- 资源包覆盖软件背景与对局页视觉；大厅主视觉、应用图标、卡面、英雄立绘与头像、售货员头像、玩家头像、技能图标与时代纹样不进资源包。软件背景四包各一张，见[决策 0007](../../../../../decisions/0007-software-background-in-pack.md)。

## 2. 共同约定

| 项 | 约定 |
| --- | --- |
| 整页效果图 | 每包开始出图时先出一张对局页整页效果图（招募阶段）：把底图、座位栏框、手牌卷轴、HUD 底板与图标、河道、区域提示等全部组件放进同一屏，作为本包后续组件出图与重出的风格基准，保证同包跨页面材质一致；存 `docs/assets/game-page-style/<包>-reference.png`，四包各一张。参考图是材质语言基准，不是像素与几何验收依据，布局、尺寸与分区仍以[对局页](../../../../product/ui/pages/game.md)与 `make ui-wireframe PAGE=game` 为准 |
| 对局底图 | 每包出 1 张：一整块连续纸面/石面，四边等宽材质外缘（约 2.5% 画幅），外缘与纸面硬边相接、不交融；不画夜空或顶部深色带；三端由同一张缩放，不分别出图；不画河道、长城、台基、分区线或内框。纯绿底出图，抠绿后严格裁剪到目标尺寸 |
| 分区线 | 由 `client/pages/game/game_zone_rules.gd` 按控件矩形绘制，底图不画 |
| 座位栏框 | 独立透明图层 88×700，纯绿底出图后抠像；重出底图后合成：桌面/平板贴 `(16,12)`，手机纵向缩至 88×530 贴 `(6,6)`；图层不进客户端包 |
| 手牌卷轴 | 桌面独立图层 1164×176；左轴 / 纸面 / 右轴三段分别纯绿底出图，严格按 64×176 / 1036×176 / 64×176 裁剪后拼接；平板与手机无卷轴 |
| 商店/棋盘区域提示 | 可选覆盖层：商店与棋盘各 1 张 928×158（7 张牌卡区 832 + 左右各 48px 角饰带，上下各 6px 露边）；只有上下两条 6px 带与左右角饰带内有颜料，中央 146px 卡牌区纯绿抠成透明；三端同一张按卡区 7 张牌宽缩放，运行时由 `GameLaneBackdrop` 在页面常驻显示；抠绿后按 832×158 裁剪，再复制左右 48px 角饰带 |
| HUD | 纯绿底 `#00ff00` 拼图生成后抠图；图标 2×2、装饰 2×2、指向 1×2、河流整张、数字 4×3。金币胶囊可按各包 `hud/tasks.md` §2.2 单独出 512×256；四包的操作图标与方形边框、四件底板可各合成一张 4×4 图一次生成，见 §2.1.1、§2.1.2；底板四边渐变受运行时三段绘制约束：左右渐变只落在 24% 端饰区内，上下渐变不受横向拉伸影响。指向贴图必须醒目：箭头粗实心并带深色描边，目标框只由四个粗 L 形角标组成，中心与四边中段全透空，不得使用连续细框或低对比细线 |
| 尺寸 | 对局背景桌面/平板 1280×720、手机 960×540；氛围图 512×512；HUD 尺寸见[需求列表](../requirements.md)。每条 prompt 必须写明成品宽×高并强调严格按尺寸裁剪 |
| 指向角标动效 | 随包下发 `aim_marks.json`（`<包>/common/ui/hud/`，默认包在 `client/assets/common/ui/hud/`），模式与字段见[决策 0011](../../../../../decisions/0011-pack-aim-mark-animation.md)；本版四包统一 `breath`，差异由周期、明暗区间、缩放幅度与悬停倍率体现；改参数只动 JSON，不动代码 |
| 绿幕 | 全部生成图一律纯绿 `#00ff00` 底；主体完整落在绿幕内，裁切只去绿幕边，不裁主体 |
| 禁止 | 文字、字母、数字、UI 控件、图标、亮部、强对比主体、投影、发光；页面背景不画分区线。渐变只允许出现在金币胶囊底板，且按上一条限制在四边向内渐隐 |

### 2.1 四包合并出图（可选）

两组各 16 张资产都可合成一张 4×4 图一次生成：图标与方形边框见 §2.1.1，四件底板见 §2.1.2。两组行序相同，每行一个包；出图画布 1:1、`quality 2K`（2048×2048），每格 512。seedream 5.5 的像素格式总像素上限为 4,624,220，3072×3072 会被拒绝。图标组与底板组均已于 2026-12-10 按 4×4 图重出（图标组见 §2.1.1，底板组见 §2.1.2；水墨金币单独重出）。

#### 2.1.1 图标与方形边框

四包的升级/刷新/冻结图标与方形边框共 16 张：每行一个包，列序固定为升级、刷新、冻结、边框，抠绿后缩到 256×256 落盘。

| 行 | 包 | 列 1 | 列 2 | 列 3 | 列 4 |
| --- | --- | --- | --- | --- | --- |
| 1 | `default` | `icon_upgrade.png` | `icon_reroll.png` | `icon_freeze.png` | `frame.png` |
| 2 | `china_ink` | 同上 | 同上 | 同上 | 同上 |
| 3 | `china_palace` | 同上 | 同上 | 同上 | 同上 |
| 4 | `greece_marble` | 同上 | 同上 | 同上 | 同上 |

```text
A 4x4 grid sheet of sixteen separate game UI assets on one square canvas, isolated on a flat uniform pure green background (#00ff00) that fills the whole image. The canvas is divided into sixteen equal cells, four columns by four rows, edge to edge, with no border, no gap and no grid line. Each row is one resource pack with its own material dialect; each row contains, left to right, exactly four assets: an upgrade icon plaque, a refresh icon plaque, a freeze icon plaque, and a square button frame. The three icon plaques in every row are fully opaque squares occupying about 82 percent of the cell: a plain flat matte face with a thin rim and a small even corner radius, the icon centered on the face at about 80 percent of the plaque width as a flat solid shape, with no transparency anywhere inside the plaque. The fourth cell in every row is a square frame with a continuous border of even thickness and a completely transparent hollow center.

Row 1, classic pack: flat deep indigo faces (#1b2233) with a thin brass rim; icons flat muted brass #f0c66b with one dark outline. Row 2, ink-wash pack: flat ink-black faces (#12191d) with a thin muted-gold rim; icons flat muted gold with one black ink outline. Row 3, palace pack: flat vermilion lacquer faces (#8c2f24) with a thin gold trim; icons flat warm gold with one dark-red outline. Row 4, Greek marble pack: flat deep bronze faces (#4a3b28) with a thin bronze rim; icons flat pale marble with one bronze outline. Frames: row 1 a flat brass band with a crisp outer edge and a thin inner hairline; row 2 a flat dark wood-toned band with muted-gold hairlines; row 3 a flat gold key-fret band with vermilion corner blocks; row 4 a flat bronze band with a shallow meander pattern.

Shared style: strict flat single-line woodcut printing, plain matte flat color areas, single-weight outlines, at most two flat tones per object, no bevel, no raised or embossed edge, no inner shadow, no drop shadow, no 3D relief, no paper grain, no crackle, no texture noise, no gradient, no glow, no sheen, no highlight. No text, no letters, no numbers, no characters, no seal, no stamp, no logo, no watermark, no extra objects. Icons must read at 24 pixels as flat solid silhouettes. Every plaque face must stay completely opaque and every frame center must stay completely transparent after green-screen removal. Crisp clean cut-out edges against the green background.
```

```sh
python3 scripts/crop_pack_hud_sheet.py --sheet <四包拼图.png> --kind packs --out client/assets
```

- 落点由行内相对目录拼出：第 1 行 `client/assets/common/ui/hud/`，其余三行 `client/assets/packs/<id>/common/ui/hud/`。
- 每格按 alpha 收紧后缩放；方形边框的中心透空区不受影响。
- 只重出单包时仍按各包 `hud/tasks.md` §1.1、§2.4 单独出图。

出图记录：2026-12-10，`doubao-seedream-5.5`，画布 `2048×2048`（每格 512）。首版带立体浮雕与水墨包「墨」字印章，按第二版 prompt（去立体、去印章）重出后采用；task `task-unified-1796855436-18q9vta4`，quote `95e89e5b-b426-467b-b69c-4f634563469f`，client_request_id `cli-5e8bb535-aca0-4cd1-a3c1-367a0ba0b6ec`。

#### 2.1.2 四件底板

四包的回合、金币、倒计时与方形边框共 16 张：每行一个包，列序固定为回合、金币、倒计时、边框。行序与落点同 §2.1.1；前三列收紧后缩到 512×256，第四列缩到 256×256。方形格内前三列是 2:1 横牌，占格宽约 92%、格高约 46%，上下留绿，收紧只去绿边、不拉伸；边框占格约 82%。倒计时牌同时承载结束招募按钮，翻转时叠 15% 主题金（按下 30%、不可用 35% 黑），中段必须保持均匀浅色。

| 行 | 包 | 列 1 | 列 2 | 列 3 | 列 4 |
| --- | --- | --- | --- | --- | --- |
| 1 | `default` | `turn_plate.png` | `gold_plate.png` | `countdown_plate.png` | `frame.png` |
| 2 | `china_ink` | 同上 | 同上 | 同上 | 同上 |
| 3 | `china_palace` | 同上 | 同上 | 同上 | 同上 |
| 4 | `greece_marble` | 同上 | 同上 | 同上 | 同上 |

```text
A 4x4 grid sheet of sixteen separate game UI assets on one square canvas, isolated on a flat uniform pure green background (#00ff00) that fills the whole image. The canvas is divided into sixteen equal cells, four columns by four rows, edge to edge, with no border, no gap and no grid line. Each row is one resource pack with its own material dialect. In every row the first three cells each contain one wide horizontal plate, flat orthographic front view, exact 2:1 aspect ratio, about 92 percent of the cell width and 46 percent of the cell height, vertically centered, with green margin above and below, never stretched to fill the square cell. The fourth cell in every row contains one square button frame with a continuous border and a completely transparent hollow center, about 82 percent of the cell.

Left to right, every row holds exactly: a round-number ribbon plate, a gold-capsule plate, a countdown plate, and a square button frame.

Row 1, classic pack: warm parchment (#cdb488 to #b89a6d), deep indigo, brass. Ribbon: parchment face, thin double brass rule along the top and bottom edges, small flat brass end caps, all ornament inside the outer 24 percent of each end, readable center 66 percent wide by 56 percent tall starting 16 percent from the top. Capsule: brass rim with small mirrored end caps, soft inward gradient of brass #f0c66b and indigo shadow confined to the outer 14 percent of the width and the outer 18 percent of the height, readable center 72 percent wide by 64 percent tall. Countdown: indigo-black chart-leather outer frame with engraved brass acanthus scrollwork and four corner rosettes, parchment face, readable center 80 percent wide by 72 percent tall. Frame: antique brass bevel with a crisp outer edge and a thin inner hairline, fully transparent center.

Row 2, ink-wash pack: cold pale grey xuan paper (#d6d0c2), soft black ink, dark aged wood, muted gold, tiny cinnabar. Ribbon: xuan paper face, thin muted-gold rules, a tiny cinnabar seal at each end, ornament inside the outer 24 percent, readable center 66 percent wide by 48 percent tall starting 10 percent from the top. Capsule: dark aged wood rim with mirrored end caps, soft inward gradient of ink-black #12191d and dark wood confined to the outer 22 percent of the width and the outer 10 percent of the height, readable center 56 percent wide by 80 percent tall. Countdown: stepped ink-black and dark aged wood frame with thin muted-gold hairlines and small cinnabar corner accents, corners notched in two flat steps, xuan paper face with very faint ink-wash clouds, readable center 80 percent wide by 72 percent tall. Frame: dark aged wood with muted-gold hairlines on both edges, one tiny cinnabar seal mark on the border only, fully transparent center.

Row 3, palace pack: warm beige palace paper (#d9c9a8), deep vermilion red lacquer, gold key-fret. Ribbon: beige paper face with thin gold key-fret rules along the top and bottom, a small vermilion seal at each end, ornament inside the outer 24 percent, readable center 66 percent wide by 48 percent tall starting 12 percent from the top. Capsule: deep vermilion lacquer rim with thin gold trim and small mirrored gold end caps, soft inward gradient of vermilion lacquer and gold confined to the outer 12 percent of the width and the outer 18 percent of the height, readable center 76 percent wide by 64 percent tall. Countdown: deep vermilion lacquer frame with thin gold trim, gold floral corner brackets, one small gold knotted ornament centered on the top edge, two small gold pendant drops on the bottom edge, beige paper face, readable center 80 percent wide by 68 percent tall. Frame: gold key-fret band with deep vermilion lacquer corner blocks, fully transparent center.

Row 4, Greek marble pack: pale grey-beige marble (#d9d3c6 to #c6bfae), bronze-gold, shallow carved Greek-key meander. Ribbon: marble face with a carved meander band along the top and bottom edges, bronze trim at both ends, ornament inside the outer 24 percent, readable center 66 percent wide by 56 percent tall starting 16 percent from the top. Capsule: bronze-gold rim with circular fluted column end caps, soft inward gradient of bronze-gold and darker marble confined to the outer 15 percent of the width and the outer 22 percent of the height, readable center 70 percent wide by 53 percent tall. Countdown: pale marble outer frame with a dark band carrying a shallow carved meander, bronze acanthus scroll ornaments at the four corners, marble face with faint veining, readable center 80 percent wide by 72 percent tall. Frame: bronze with a shallow carved meander band running along the middle of the border, fully transparent center.

Shared rules: every readable center stays smooth, even and empty, with no ornament, no dark band, no texture and no gradient; gradients appear only on the capsule plates and stay inside the stated outer margins; ornament stays inside the outer 24 percent of each plate end. Each countdown plate also carries the end-recruit button, so its readable center must stay light and even enough for dark text under a translucent gold overlay. One crisp upper-left highlight, flat two-step shading, quiet low luminance. No text, no letters, no numbers, no watermark, no glow, no drop shadow, no 3D, no extra objects, no bright focal point. Every frame center must stay completely transparent and every plate must stay fully opaque inside its silhouette after green-screen removal. Crisp clean cut-out edges against the green background.
```

```sh
python3 scripts/crop_pack_hud_sheet.py --sheet <四包底板拼图.png> --kind plates --out client/assets
```

- 落点与 §2.1.1 相同；`--kind plates` 的列序由 `LAYOUTS` 固定，不手改名。
- 只重出单包时仍按各包 `hud/tasks.md` §2.1–§2.4 单独出图。

出图记录：2026-12-10，`doubao-seedream-5.5`，`1:1`、`quality 2K`（2048×2048），`output_format png`，结算 1.904 credits（≈$0.028），task `task-unified-1796855259-fq8q5rt7`；四包 16 张一次出图。水墨 `gold_plate.png` 因中段深木色覆盖可读区（中心亮度约 45，`ink-1000` 文字不可读）单独重出：`2048x1024`，1.088 credits（≈$0.016），task `task-unified-1796855432-9m2zoela`，抠绿收紧后缩到 512×256。其余 15 格中心亮度 148–186，可直接使用。

## 3. 已知偏差

- 四包合并图 2026-12-10 实出的升级图标是单向上箭头（带短杆），刷新图标是逆时针环，与 `hud/tasks.md` §1.1 主体句里的双 chevron 描述不同；语义不变，重出时写 `two stacked chevrons` 或按单箭头更新文案。
- 四包合并图 2026-12-10 实出仍有轻微斜边高光与边缘阴影，未完全达到「strict flat」；可接受，要更扁需继续压低 prompt 中的方牌厚度描述。

- 默认、古希腊两包现有对局底图仍为无外缘版本；宫阙包已于 2026-12-10 第五轮按 2.5% 外缘重出，水墨包于 2026-12-10 重出四边外缘版。
- 希腊包手机底图仍带一圈很淡的回纹角框与底部残垣；重出时按 `only the outer rim, no corner ornament` 确认四角与外缘，残框不再允许。
- 宫阙包四角回纹作角饰保留（[0008](../../../../../decisions/0008-game-page-outer-rim.md) 允许），顶部宫殿剪影沿内缘成一条低带，均为本轮接受的方言装饰。
- 河道条在源图中约占画面高度 22–24%（提示词要求 1/8），裁剪脚本按 alpha 收紧后仍纵向压缩；运行时河道高 44px，不影响可读性。
- 水墨包 `turn_plate.png` 与 `gold_plate.png` 的底板在源图中只占一条窄带，四周透明边与 1–3px 边缘线让 `trim_alpha` 未能收紧；2026-12-23 已按主内容区重裁并缩放到 512×256，可见底板铺满控件高度（回合与状态块同高 44，金币取河道高度的 2/3）。重出后同样要检查可见底板是否铺满登记尺寸。
- `china_ink` 的河道条不再强制长城：默认淡墨水面 + 两端远山雾，长城可保留。2026-12-10 已按 [hud/tasks.md](china_ink/hud/tasks.md) §4 的新 prompt 重出，成品两端为低对比城垛剪影、中段为安静水面；城垛/敌楼在源图中的位置不固定，缩放后不影响文字区。
- `china_ink` 底图外缘由图生图加厚后裁到 70px（2816 画布），1280 下实测 33–34px；内缘有 1px 低对比亮线（绢裱唇边），属材质细节。
- 2026-12-10 按整页参考图重做 `china_ink` 对局页组件：分区材质、座位栏框、手牌卷轴、HUD 底板/图标/指向、河道与区域提示；记录见 [pages/game/README.md](china_ink/pages/game/README.md) §6 与 [hud/tasks.md](china_ink/hud/tasks.md) §7。其余三包沿用旧资产。
- 2026-12-10 按视觉重心二次修正：手牌卷轴改为一张完整卷轴（中间纸面、两端实体木轴头、纸上下带纤维与墨迹纹理），不再用 28px 细轴头；HUD 底板与图标重出为低对比、细暗金线、极小朱砂，回合绶带去掉了两端卷轴头。小组件退后，卡牌与棋盘保持主角。记录见 [pages/game/README.md](china_ink/pages/game/README.md) §6.4 与 [hud/tasks.md](china_ink/hud/tasks.md) §7.3。
- 2026-12-10 卷轴恢复中间宣纸层：中间纸面、两端木轴头，底部 32px 透空；底图足迹不补面、不烘焙外缘，页面纸面/底边外缘原样透出。
- 2026-12-10 水墨河道做纸面衔接后处理：保留水面比纸面略亮 15–20 的差异化，高光压缩 45%、轻微暖化、上下 12px / 左右 18px 羽化，并在上下边缘加断续干笔细线与稀疏朱红点线（约 14% 断口、7px 点距、两端 45px 淡出）；山影、波纹与朱砂保留，边界像画出来的细线而不是矩形硬边。处理见 [hud/tasks.md](china_ink/hud/tasks.md) §4.1。
- `china_palace` 的河道条是汉白玉栏杆御道，两端朱红漆端块在源图中的位置不固定，缩放后位置会变化，不影响文字区。
- 数字图集已单色化：RGB 置白，亮度转为 alpha 浮雕，颜色统一由 `plate_text_color()` 给出；需要材质色时在重出前决定。
- 宫阙包 2026-12-10 第五轮外缘实测四边约 33px（2.6%），比目标 2.5% 略厚；外缘与纸面的过渡 8px 是硬边，但内缘仍有一条 1px 亮线（木材唇边），属材质细节。
- 宫阙包手牌卷轴 2026-12-10 改为整条出图拆分；Nano Banana 请求 6:1 实际输出 16:9，拆分时按列亮度裁轴，纸面中段横向缩放，接缝需逐次检查。
- 四包金币 prompt 已于 2026-12-10 调整：胶囊底板改四边主题色向内渐隐，金币图标按包方言区分（默认黄铜星图钱、水墨墨线钱、宫阙回纹钱、古希腊猫头鹰月桂）。`gold_plate.png` 已随四包 4×4 底板图重出；水墨 `coin_icon.png` 已于 2026-12-10 随单包 4×3 合并图重出，其余三包仍是旧图。

## 4. 相关文档

- [图片生成](../README.md)
- [生成工具与后处理](../tools.md)
- [需求列表](../requirements.md)
- [纹理登记册](../../textures.md)

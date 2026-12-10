# 技能指向角标按资源包动效技术方案

状态：已实施

## 1. 边界

- 只改瞄准层候选角标与命中悬停角标的明暗、缩放与节奏，参数按资源包读取。
- 不改对局页布局、控件矩形、命中判定、提交路径、引导线、沿弧线流动光点、来源环、非候选区压暗、提示文案与音效。
- 不引入多帧序列贴图：出图无法保证帧间轮廓与材质一致；本版只做程序化动画，贴图仍是每包一张 `aim_target_frame.png`。
- 不做按包新增特效贴图；四包差异由参数表的周期、明暗区间、缩放幅度与悬停倍率表达。

## 2. 参数表与解析

- 文件：`aim_marks.json`，默认包 `client/assets/common/ui/hud/aim_marks.json`，风格包 `client/assets/packs/<id>/common/ui/hud/aim_marks.json`。
- 解析入口：`AimMarkStyle.for_pack(pack_id)` 经 `Appearance.pack_hud_asset()` 取路径，缺包、缺文件回退默认包，最后回退 `AimMarkStyle.defaults()`；结果按解析路径缓存。
- Godot 把 `.json` 当资源加载：`ResourceLoader.exists()` 与 `load()` 均可用，返回 `JSON` 资源；导出按 `all_resources` 收集，不需要给 `client/export_presets.cfg` 加 `include_filter`。已用 `--export-pack "macOS"` 验证四个文件都在包内。
- 字段：`version`、`mode`（`static` / `breath` / `sequence` / `sweep`）、`period`、`alpha_min`、`alpha_max`、`scale_min`、`scale_max`、`stagger`、`width`、`direction`、`hover_scale`、`hover_alpha`。
- 校验：非字典、未知模式、非数值与越界值逐项回退默认值并夹紧区间；`alpha_min > alpha_max`、`scale_min > scale_max` 时取上限，不出现常暗或反向缩放。
- 默认值复刻接入前观感：静态、透明度 0.62、不缩放、悬停 1.14。

## 3. 动画模型

- 时钟沿用瞄准层 `_time`，进入瞄准后逐帧累加；不读系统时间，无头冒烟可按固定时刻断言。
- 四角顺序固定为左上、右上、右下、左下，`sequence` 与 `sweep` 都按该顺序推进。
- `weights(style, time)` 返回 0..1 的四角权重：
  - `static`：四角恒为 0.5；
  - `breath`：四角同相位 `0.5 + 0.5 * sin(2πt / period)`；
  - `sequence`：第 i 角相位 `t / period - i * stagger`，`pow(0.5 + 0.5 * cos(2πphase), 1 / width)`，逐角点亮；
  - `sweep`：第 i 角相位 `t / period - direction * i * 0.25`，权重抬底 0.15，形成沿边扫光。
- 单角透明度 `lerp(alpha_min, alpha_max, weight)`，缩放 `lerp(scale_min, scale_max, weight)`，缩放乘在角标边长上。
- 悬停：命中卡不参与逐角权重，统一按 `hover_alpha` 与 `hover_scale`，并叠加 `aim-pulse` 节奏的呼吸；呼吸周期取参数表 `period`。

## 4. 绘制改造

- 新增 `client/pages/game/aim_mark_style.gd`（`class_name AimMarkStyle`）：参数解析、四角权重、透明度与缩放计算，以及 `draw_corners()`（取包贴图四角）与 `draw_fallback_corners()`（缺贴图时画线）。
- `GameAimLayer` 进入 `SKILL` / `PENDING` / `DRAG` 时解析当前包参数到 `_style`；候选角标改调 `AimMarkStyle.draw_corners()`，悬停角标改 `hovered = true`；删除原 `_draw_corner_marks()` 与 `CORNER_SOURCE_RATIO`，常量迁入新模块。
- 贴图仍取 `GamePackArt.texture(GamePackArt.AIM_TARGET_FRAME)`；模块化后账号页预览与对局页共用同一绘制入口。
- 新增 `client/tests/previews/aim_mark_lab.gd`：真实对局页上并排三种模式（呼吸 / 顺序点亮 / 扫光），同一张包贴图、同一时钟，左卡悬停、右卡候选；用 `CIVILIZATION_PACK` 切包查看方言。

## 5. 影响文件

- 代码：`client/pages/game/aim_mark_style.gd`（新增）、`client/pages/game/game_aim_layer.gd`。
- 参数：`client/assets/common/ui/hud/aim_marks.json`（新增）、`client/assets/packs/{china_ink,china_palace,greece_marble}/common/ui/hud/aim_marks.json`（新增）。
- 测试：`client/tests/ui_smoke_appearance.gd`（HUD 文件清单与参数解析断言）、`client/tests/previews/aim_mark_lab.gd`（新增）。
- 文档：本文、[需求](../../../../../requirements/ui-aim-mark-pack-animation.md)、[决策 0011](../../../../../decisions/0011-pack-aim-mark-animation.md)、[纹理登记册](../../../../current/technical/client/textures.md)、[资源包 README](../../../../current/technical/client/image-generation/packs/README.md)。

## 6. 验证

- `make client-smoke SMOKE=appearance`：四包 JSON 均可解析，缺字段与越界值回退，三种模式权重不同且同一时刻可复现。
- `make ui-preview-check SETUP=res://tests/previews/aim_mark_lab.gd FIXTURE=game`：真实窗口装载三种方向并自检通过。
- `make ui-preview SETUP=res://tests/previews/aim_mark_lab.gd FIXTURE=game`：人工查看三种方向；`CIVILIZATION_PACK=<id>` 切包看方言。
- `python3 scripts/validate_textures.py`：新增源码登记齐全。
- `--export-pack "macOS"` 产物内可见四个 `aim_marks.json`，确认随包分发且无需导出过滤。

# 资源包可携带按包动画参数，首个用途是技能指向角标

> 状态：2026-12-10 已实现——四包 `aim_marks.json` 与 `AimMarkStyle` 已接入，三种方向的对比预览见 `client/tests/previews/aim_mark_lab.gd`。

## 决策

资源包除了贴图，还可以携带**按包动画参数**，以 JSON 放在包内 HUD 目录：默认包 `client/assets/common/ui/hud/aim_marks.json`，风格包 `client/assets/packs/<id>/common/ui/hud/aim_marks.json`。客户端只读这些参数，不按包 id 在代码里写死动效。

首个用途是技能指向的候选卡四角角标：

- 候选态四角持续呼吸；命中悬停态在候选基础上放大提亮并随同一周期呼吸。
- 参数描述周期、明暗区间、缩放幅度、四角推进顺序、扫光方向与悬停倍率；模式固定为 `static` / `breath` / `sequence` / `sweep` 四种，由参数选择。
- 本版四个包统一用 `breath`，差异只由周期、明暗区间、缩放幅度与悬停倍率体现；不新增按包贴图。
- 缺文件、坏 JSON、未知模式、缺字段与越界值都回退默认参数（复刻接入前的静态观感），不影响选目标流程。
- 改动范围只到角标本身：布局、控件矩形、命中判定、引导线、来源环、压暗与提示文案都不变；资源包切换仍在下一次进入对局页生效。

## 原因

- 资源包化之后，四包差异只剩静态贴图；选目标时的动势都一样，玩家感受不到「包」的存在。把节奏交给参数表，包与包之间除了材质还能有呼吸快慢与明暗幅度的区别。
- 参数放进包目录，新增包只需提供同名 JSON，不必改客户端代码；这与既有「贴图按文件名解析、缺图回退默认包」的机制一致。
- 不做多帧序列：AI 出图无法保证帧间轮廓与材质一致，逐帧合成会漂移；程序化动画不依赖出图，且时钟由瞄准层推进，无头冒烟可以按固定时刻断言。
- 不做服务端下发参数：本版资源包仍是本地随包分发，参数与贴图同一来源，接入服务端清单属于付费包阶段。

## 排除的替代方案

- 在 `GameAimLayer` 里按包 id 写死四组动画常量：每新增一包都要改代码与测试，包目录也不再是视觉的唯一来源。
- 每包出 8–12 帧角标序列：出图侧无法保证帧间一致，包体积、导入、登记与逐帧断言成本都增加，收益仅是动画形态更自由。
- 把动效纳入主题系统（全局令牌）：主题只有深色一套且跨页面，角标动效属于对局页资源包，混进主题会扩大影响面。
- 服务端下发参数：需要账号、清单与缓存链路，与本轮「随包本地分发」不符。

## 执行

- 参数表字段：`version`、`mode`、`period`、`alpha_min`、`alpha_max`、`scale_min`、`scale_max`、`stagger`、`width`、`direction`、`hover_scale`、`hover_alpha`。
- 解析与绘制：`client/pages/game/aim_mark_style.gd`（`AimMarkStyle`）；瞄准层进入技能、待选与拖拽模式时按当前包解析一次。
- Godot 把 `.json` 当资源：`ResourceLoader.exists()` 与 `load()` 均可用，导出按 `all_resources` 收集，不需要改 `export_presets.cfg` 的导出过滤；已用 `--export-pack` 验证四个文件都在包内。
- 四包本版参数见各自 `aim_marks.json`；对比预览用 `make ui-preview SETUP=res://tests/previews/aim_mark_lab.gd FIXTURE=game`，`CIVILIZATION_PACK=<id>` 切包查看。
- 验收：四包分别触发技能、战吼、随从技能与效果牌拖拽，角标持续呼吸且四包肉眼可区分；删除某包 JSON 后仍可正常瞄准并使用默认参数。

## 相关文档

- [对局页视觉做成资源包](0005-board-resource-packs.md)
- [技能指向角标改为按资源包动效](../requirements/ui-aim-mark-pack-animation.md)
- [技术方案](../versions/v0.1/update/2026-12-10-aim-mark-pack-animation/technical.md)
- [资源包](../current/technical/client/image-generation/packs/README.md)
- [纹理登记册](../current/technical/client/textures.md)

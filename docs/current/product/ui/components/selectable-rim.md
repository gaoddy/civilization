# 可选外圈

> 状态：已实现
> 入口：`SelectableRim`（`client/ui/base/selectable_rim.gd`）
> 页面取色入口：`GameSelectableRim`（`client/pages/game/game_selectable_rim.gd`）

## 用途

给任意可点或可触达控件在内容外侧留出一圈空隙，并在空隙里表达可选、悬停与目标态：

- 可选：外圈细描边低幅呼吸；
- 悬停：外圈提亮并沿边走一道流光；
- 目标：外圈压暗，四角角标按资源包参数呼吸；目标命中时角标放大提亮。

本组件只做视觉层，不参与布局、不拦截输入，也不读取业务状态；内容内缩与状态由调用方给出。

## 接口

| 属性 / 方法 | 类型 | 说明 |
| --- | --- | --- |
| `attach(host, opts)` | `SelectableRim` | 给宿主挂外圈；重复调用返回已有实例 |
| `attach_panel(host, opts)` | `SelectableRim` | 挂外圈并把 `PanelContainer` 内容按空隙内缩 |
| `inset_panel(host, gutter)` | `void` | 只内缩面板内容，不挂外圈 |
| `inset_child(child, gutter)` | `void` | 自由布局子控件按空隙内缩（按钮图标格） |
| `set_available(value)` | `void` | 可选态；由「可拖拽 / 可购买 / 可发动 / 可点」汇总 |
| `set_target(value)` | `void` | 目标态；瞄准候选由 `GameAimLayer` 设置 |
| `set_target_hovered(value)` | `void` | 目标命中态；瞄准层接管指针时使用 |
| `gutter` | `float` | 内容内缩量与描边落点，取 `selectable-gutter`（三端同一值） |
| `color` | `Color` | 外圈颜色；对局页由 `GameSelectableRim` 取资源包线色 |
| `radius` | `float` | 内容圆角；外圈圆角为内容圆角加半个空隙 |
| `mark_texture` / `mark_style` | `Texture2D` / `Dictionary` | 目标四角贴图与按包参数，复用 `AimMarkStyle` |

## 状态

| 状态 | 表现 |
| --- | --- |
| 可选 | 2px 外圈，透明度在 0.36–0.58 之间以 `selectable-pulse` 呼吸 |
| 悬停 | 2.5px 外圈提亮到 0.82，并沿周长走一道 `selectable-flow` 流光 |
| 目标 | 外圈压暗到 0.30，四角角标按 `AimMarkStyle` 参数呼吸；边长 `selectable-mark-size` |
| 目标命中 | 同一组角标按悬停倍率放大提亮，忽略逐角权重 |
| 均未命中 | 不绘制、不逐帧处理 |

- 目标态优先于可选态：瞄准期间候选只显示四角角标，不叠加可选呼吸。
- 外圈与角标都画在宿主矩形内侧的空隙中；宿主自身尺寸与卡行布局不变。
- 宿主新增子节点后外圈自动提到最上层；外圈本身忽略鼠标，点击、拖拽与瞄准命中区不受影响。

## 内容内缩

- 卡片与面板：调用 `attach_panel()`，在现有 `StyleBoxFlat` 的内容边距上叠加空隙；卡面、头像等内容随之向内收，外框占位不变。外圈层铺满宿主矩形，空隙与内容区都在它的绘制范围内。
- 目标态下 `attach_panel()` 会把宿主面板底色与描边临时置为透明（内容边距不变），空隙透出页面背景，只留外圈描边与四角角标；退出目标态还原原样式。四角角标贴图只含金色 L 线条，线条下层透明。
- 按钮：先调用 `inset_child()` 把图标格向内收，再调用 `attach()`；文字按钮不额外内缩，胶囊自身内边距即空隙。
- 已内缩的控件（如 `AvatarFrame` 通过 `set_gutter()`、`HeroPickCard` 通过底板内容边距）只调用 `attach()`，不重复内缩。

## 使用者

- 对局页商店卡、棋盘随从卡、手牌卡：可拖拽 / 可购买时呼吸，瞄准候选时显示四角角标。
- 英雄主动技能、随从主动技能角标、商店升级 / 刷新 / 冻结：可用时呼吸。
- 结束招募、右上工具组、首次对局引导按钮、发现 / 进化候选、选英雄确认按钮：可用时呼吸。
- 选英雄候选卡：选中态由外圈四角角标承担，`SelectableBox` 使用 `Outline.NONE`。
- 座位项、售货员与双方英雄卡、被动技能格：只读可触达，悬停时提亮外圈。

## 禁用场景

- 不承载选项数据、业务规则与数据请求。
- 不为不可点也不可触达的纯展示元素挂外圈。
- 不新增纹理：目标角标复用资源包 `aim_target_frame.png`，缺图回退程序化 L 形线。

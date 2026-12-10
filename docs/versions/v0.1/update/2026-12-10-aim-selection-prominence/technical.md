# 战吼与技能选目标贴图醒目技术方案

状态：方案未实施

## 1. 边界

- 只改客户端瞄准层 `GameAimLayer` 的绘制与四包指向贴图，不改交互、候选计算、提交路径与页面布局。
- 不改其它 HUD 贴图、卡牌、商店与手牌；不新增资源包。
- 目标框贴图从整框语义改为四角角标语义，槽位与文件名不变。

## 2. 贴图

- 沿用槽位：`aim_arrow.png` 256×128、`aim_target_frame.png` 384×384，四包各一份，路径与回退规则不变。
- 新增槽位 `aim_guide_line.png` 128×40：单个横向笔触虚线段，沿弧线重复贴图；四包各一份，缺图回退默认包，再缺回退代码虚线。
- 四包按各包 `hud/tasks.md` §3 的新 prompt 重出：箭头为粗实心并带深色描边；目标框只保留四个粗 L 形角标，中心与四边中段全透空。
- `aim_target_frame.png` 的绘制不再整张拉伸到卡面：按四角分别取贴图的角区，画成固定边长的角标，避免非正方形卡面把角标拉变形。
- 缺图时保留现有代码绘制的四角线，但加粗并区分候选与选中态。

## 3. 令牌

在 `client/ui/theme.gd` 的瞄准令牌组新增或调整：整数边长取 `UITheme.stage_metric`，手机列对应 `<name>-compact`；小数令牌取 `UITheme.factor`，四档同值。

| 令牌 | 桌面 | 手机 | 用途 |
| --- | --- | --- | --- |
| `aim-mark-size` | 30 | 24 | 单个角标绘制方形的边长；角标贴图按此边长绘制，不随卡面拉伸 |
| `aim-mark-inset` | 3 | 3 | 角标到卡边的内缩距离，沿用现值 |
| `aim-candidate-alpha` | 0.62 | 0.62 | 候选态角标透明度 |
| `aim-selected-scale` | 1.14 | 1.14 | 选中态角标相对候选态的放大倍数 |
| `aim-arrow-length` | 44 | 36 | 箭头沿切线方向的长度 |
| `aim-dash` / `aim-gap` | 26 / 12 | 26 / 12 | 引导线段长度与间隔，由 10 / 6 提高 |
| `aim-arc-width` | 3.5 | 3.5 | 虚线弧与角标的线宽，由 2.5 提高 |
| `aim-arc-underlay` | 0.34 | 0.34 | 弧线深色底衬透明度，底衬宽度为线宽的 3 倍 |
| `aim-source-radius` | 14 | 14 | 来源圆环半径，由 12 提高 |
| `aim-cross` / `aim-cross-width` | 8 / 3 | 8 / 3 | 无效落点叉号半边长与线宽 |

- 颜色仍取 `GamePackArt.aim_line_color()` 与 `aim_select_color()`；贴图本身自带方言色，底衬与描边用 `color-bg`。

## 4. 绘制

- `_draw_candidate_marks()`：
  - 有 `aim_target_frame.png` 时，对每张候选卡的四个角分别 `draw_texture_rect_region`，目标矩形边长 `aim-mark-size`、贴齐卡角并内缩 `aim-mark-inset`；不画整框。
  - 候选态透明度 `aim-candidate-alpha`，不呼吸。
  - 无贴图时按 `aim-mark-size` 画四条加粗 L 形线，线宽 `aim-arc-width * 1.6`。
- `_draw_hover_outline()`：
  - 选中态绘制同一组角标，透明度 1.0，边长乘 `aim-selected-scale`，按 `aim-pulse` 呼吸。
  - 在角标内侧补一层 `aim_select_color()` 的低透明度洗色与内描边，保证选中态与候选态的明暗差。
- `_draw_arrow_head()`：按 `aim-arrow-length` 缩放箭头贴图并沿切线旋转；无效落点用 `color-text-muted` 调制贴图，仍画叉号。
- `_draw_dashed_curve()`：先用 `color-bg` 以 `aim-arc-underlay` 画整条底衬；有 `aim_guide_line.png` 时按 `aim-dash` / `aim-gap` 沿弧线重复贴图，每段按切线旋转、高度取源图比例；缺图时画方言色虚线。虚线长度由 10 提到 26、间隔由 6 提到 12。
- `_draw_source_ring()`：按 `aim-source-radius` 加粗，保留外圈淡光；不参与命中判定。
- 只在本层 `_draw()` 内绘制，不建子节点；瞄准期间仍逐帧 `queue_redraw()`。

## 5. 影响文件

- 代码：`client/pages/game/game_aim_layer.gd`、`client/ui/theme.gd`。
- 素材：四包 `aim_arrow.png` 与 `aim_target_frame.png` 及导入产物。
- 校验与测试：`client/tests/ui_smoke.gd` 的候选角标、命中与无效落点断言；必要时补角标边长与透明度断言。
- 文档：`docs/current/product/ui/components/aim-layer.md`、`docs/current/product/ui/tokens.md`、`docs/current/technical/client/textures.md`、`docs/current/technical/client/image-generation/{assets.md,requirements.md,packs/*/hud/tasks.md}`。

## 6. 验证

- `python3 scripts/validate_image_requirements.py`、`python3 scripts/validate_textures.py`：贴图尺寸与登记一致。
- `make data-check-textures`：纹理登记与生成任务通过。
- `make client-check`：静态边界与样式检查。
- `make client-smoke TESTS=ui_smoke`：战吼待选、技能瞄准、拖拽瞄准与无效落点用例通过。
- `make ui-preview PAGE=game FIXTURE=game` 与 `DEVICE=phone`，四包逐包目视：角标、箭头、弧线与选中态醒目且不遮挡卡面内容。
- `make ui-preview-check PAGE=game FIXTURE=game EXPECT=RecruitGoldTile=1`：页面结构未变。

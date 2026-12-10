# 手机与平板对局页手牌卷轴技术方案

状态：已实施

## 1. 边界

- 只改客户端对局页手牌卷轴层的素材位置、挂载条件与足迹换算。
- 不改卷轴贴图内容、展开动画参数、手牌卡尺寸与手牌行布局，不改河道、HUD、其它页面与服务端。
- 不新增资源包，不新增图片出图。

## 2. 素材位置

- 卷轴素材从平台目录移到包的 `common/`，与 HUD 贴图同一归属，随所有导出预设打包：
  - 默认包 `client/assets/desktop/ui/bg/bg_hand_scroll.png` → `client/assets/common/ui/bg/bg_hand_scroll.png`
  - 风格包 `client/assets/packs/<id>/desktop/ui/bg/bg_hand_scroll.png` → `client/assets/packs/<id>/common/ui/bg/bg_hand_scroll.png`
- 原因：手机与平板导出预设排除 `assets/desktop/*` 与 `assets/packs/*/desktop/*`，留在桌面目录的素材不会进移动包。
- 解析不改：`Appearance._find_in()` 的平台回退序列已包含 `common`（phone 为 `phone→pad→common`，tablet 为 `pad→common`，desktop 为 `desktop→common`），移动后三档都命中 `common`，风格包缺图仍回退默认包。

## 3. 挂载

- `client/pages/game/game.gd::_mount_hand_scroll()` 去掉桌面档位门槛，三档都创建 `GameHandScroll` 并挂到 `PageBody` 索引 1（分区材质之上、安全区内容之下）。
- 缺图时 `GameHandScroll._ready()` 仍 `queue_free()`，页面不留空层。

## 4. 尺寸换算与定位

- `client/pages/game/game_hand_scroll.gd` 以设计画布宽 1280 为基准做等比缩放：`scale = ScreenProfile.base_canvas().x / 1280.0`。
- 尺寸：`SCROLL_RECT.size`（1280×720 下的 1164×176）乘 `scale`；手机 960×540 得到 873×132，平板与桌面不变。
- 位置：页面在排版完成后调用 `GameHandScroll.center_at()`，把卷轴中心放到手牌组件 `HandStrip` 的中心；`_hand_row.resized` 触发时重算。`SCROLL_RECT.position` 只作为排版前的初值。
- 卷轴大于组件时居中溢出，不裁切；手机档卷轴底边与右边会超出 16:9 内容框。
- 轴宽 `AXIS_WIDTH` 64 乘同一 `scale`（手机 48），`_draw()` 的三段切分与展开过程因此在各档一致。
- 卷轴贴图本身不缩放：仍按控件矩形整张绘制，比例随尺寸变化。

## 5. 影响文件

- 代码：`client/pages/game/game.gd`、`client/pages/game/game_hand_scroll.gd`。
- 素材：4 张 `bg_hand_scroll.png` 及其 `.import` 移动。
- 校验：`scripts/validate_image_requirements.py` 的期望路径改为 `common`；`client/tests/ui_smoke_appearance.gd` 三档断言改为 `common`；`client/tests/ui_smoke.gd` 增加手机档位建页断言（卷轴存在、足迹按比例、贴图非空）。
- 文档：`docs/current/technical/client/textures.md`、`docs/current/product/ui/pages/game.md`、`docs/current/technical/client/image-generation/{assets.md,requirements.md,packs/*/pages/game/README.md}`、`docs/decisions/0005-board-resource-packs.md`。

## 6. 验证

- `make asset-compress`、`make client-import`：移动后的贴图重新导入。
- `make client-smoke SMOKE=appearance`：三档解析断言。
- `make client-smoke SMOKE=`: 手机档位对局页卷轴存在、尺寸与中心对齐断言（`ui_smoke`）。
- `python3 scripts/validate_image_requirements.py`、`python3 scripts/validate_textures.py`。
- `make ui-preview PAGE=game FIXTURE=game DEVICE=phone` 与默认桌面档位逐包目视：卷轴在三档都显示、覆盖整条手牌、无残影。
- `make client-check`。

# default 软件背景

> 状态：已实现
> 范围：默认包软件背景。所有页面共用，铺满整个视口；由 `scripts/gen_ui_assets.py` 确定性生成。

## 参数

| 项 | 取值 |
| --- | --- |
| 平台 | 全平台 |
| 成品尺寸 | 512×512 |
| 出图画布 | 程序绘制 |
| 内容位置 | 整屏铺底，中心椭圆提亮，无主体 |
| 绿幕/拼图 | 纯绿 `#00ff00` 底出图，抠绿后严格按目标尺寸裁剪 |
| 成品路径 | `client/assets/common/ui/bg/bg_main.png` |
| 后处理 | 重跑 `python3 scripts/gen_ui_assets.py`；`make asset-compress`、`make client-import` |
| 状态 | 程序生成 |

构图与颜色常量见[素材索引 §2.1](../../../../assets.md#21-软件背景)。

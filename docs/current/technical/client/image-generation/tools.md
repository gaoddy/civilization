# 生成工具与后处理

> 状态：已实现
> 范围：AI 出图入口、模型与参数、拼图裁切、水印处理、压缩导入与校验命令。任务清单与尺寸见[图片生成需求列表](requirements.md)；每套资源包的 prompt 见[资源包](packs/README.md)。

## 1. EvoLink CLI

图片由 EvoLink CLI 生成，命令与计费规则以 `evolink-cli` 技能为准；仓库不复制其完整规则。常用入口：

```sh
# 检查安装与登录状态
command -v evolink >/dev/null 2>&1 && evolink --version
evolink auth status --json
evolink balance --json

# 查模型与价格
evolink models search --type image --query "seedream" --json
evolink models show doubao-seedream-5.5 --json

# 估算与提交（先估算，确认后提交）
evolink estimate --model doubao-seedream-5.5 --input-file /absolute/input.json --json
evolink generate image --quote QUOTE_ID --confirm --json

# 取回结果
evolink tasks wait TASK_ID --json
evolink download TASK_ID --output /absolute/output.png --json
```

- 每个付费任务先 `estimate` 并取得用户确认；未确认不提交。批次任务用 `--inputs-file` 一次估算、一次确认。
- 输入 JSON 至少包含 `prompt`、`size`、`quality`、`background`、`output_format`、`n`；具体字段以 `models show` 为准。
- 任务 id、quote id 与 client request id 记入任务文档的「出图记录」；提交结果不确定时用 `tasks resume --quote` 恢复，不重新生成。

## 2. 模型与画布

| 任务族 | 模型 | 画布 | 成品 | 缩放 | 记录 |
| --- | --- | --- | --- | --- | --- |
| 页面氛围图 | `doubao-seedream-5.5` | `1:1`、`quality=2K` | 512×512 | 等比缩放 | 2026-11-27 |
| 软件背景（风格包） | `doubao-seedream-5.5` | `1:1`、`quality=2K` | 512×512 | 等比缩放 | 待生成 |
| 页面结构框架 | `doubao-seedream-5.5` | `16:9`、`quality=2K` | 1280×720 / 960×540 | 2816×1584 → 1280×720（2.2×）；→ 960×540（2.93×） | 2026-11-27 |
| 对局底图 | `doubao-seedream-5.5` | `16:9`、`quality=2K` | 1280×720 / 960×540 | 同上 | 2026-12-09 |
| 资源包 HUD 拼图 | `doubao-seedream-5.5` | `1:1`、`quality=2K`（2048×2048） | 见需求列表 | 裁切后按登记尺寸缩放 | 2026-12-10 |
| 单包 HUD 合并图 | `doubao-seedream-5.5` | `2048×1536`（4×3，每格 512×512） | 见需求列表 | 按 `--kind hud-combo` 裁切后缩放 | 2026-12-10 |
| 座位栏框 | `doubao-seedream-5.5` | `352×2800`（88×700 的 4×） | 88×700 | 抠绿收紧后缩放 | 2026-12-10 |
| 回合底板（单独出图） | `doubao-seedream-5.5` | `3072×1536`（2:1 像素格式，按 3K 档计费） | 512×256 | 抠绿按 alpha 收紧后缩放到 512×256 | 2026-12-10 |
| 指向拼图 | `doubao-seedream-5.5` | `16:9`、`quality=2K`（2816×1584） | 256×128 / 384×384 | 按左右两半裁切后缩放 | 2026-12-10 |
| 河流长条 | `doubao-seedream-5.5` | `16:9`、`quality=2K`（2816×1584） | 1408×96 | 抠绿后按 alpha 收紧 | 2026-12-10 |
| 商店/棋盘区域覆盖层 | `doubao-seedream-5.5` | `3328×632`（832×158 的 4×，约 5.27:1） | 928×158 | 抠绿后按固定画布缩放到 832×158，再复制左右 48px 角饰带 | 2026-12-10 |
| 数字图集 | `doubao-seedream-5.5` | `1:1`、`quality=2K`（2048×2048）方形拼图 | 512×528 | 抠绿后按格裁切 | 2026-12-10 |
| 手牌卷轴（整条） | `gemini-nano-banana-3` | `aspect_ratio 6:1`（实际 16:9）、`resolution 2K` | 1164×176 | 抠绿后按轴/纸拆分重拼 | 2026-12-10 |
| 水墨对局页整套贴图（参考图） | `gemini-3.1-flash-image-preview` | 按任务 1:1 / 16:9 / 4:3 / 8:1 / 4:1、`quality 2K` | 见需求列表 | 绿幕抠图 / 缩放 / 裁切 | 2026-12-10 |
| 手牌卷轴（三段） | `doubao-seedream-5.5` | 轴 `640×1760`、纸面 `3108×528`，`background=opaque` | 左轴/右轴 64×176、纸面 1036×176 | 抠绿后按目标尺寸裁剪；纸面横向缩放并匹配底图亮度 | 2026-12-10 |
| 手牌卷轴（整张） | `doubao-seedream-5.5` | `4656×704`（1164×176 的 4×），`background=opaque` | 1164×176 | 抠绿收紧后缩放；底部复制分区材质外缘 | 2026-12-10 |
| 大厅主视觉 | 未登记 | 1600×1000 | 1600×1000 | 1× | 2026-11-27 |
| 金币图标 | `gpt-image-2.5-flare` | 1024×1024 | 256×256 | 4×（整数倍） | 2026-12-09 |
| 卡面 | 未登记（生成器带水印） | 448×576 | 448×584 | 宽等比、高重采样 | 2026-11-27 |
| 英雄立绘 | 未登记（生成器带水印） | 1024×1536 | 1024×1536 | 1× | 2026-11-27 |
| 技能图标 | 未登记 | 1024×1024 拼图 | 128×128 | 8×（整数倍） | 2026-12-09 |

- 模型未登记的历史素材按「未登记」保留，不反推模型。重出时先 `models search/show` 选支持目标画布的模型，并把模型、画布与费用写回任务文档。
- 新任务的出图画布优先取成品尺寸的整数倍；模型不支持精确画布时，在需求列表的「缩放」列登记实际比例。

## 3. 绿幕与裁切

| 拼图 | 格数 | 用途 | 裁切 |
| --- | --- | --- | --- |
| HUD 图标 | 2×2 | 金币、升级、刷新、冻结 | `crop_pack_hud_sheet.py --kind icons` |
| HUD 装饰 | 2×2 | 回合绶带、金币胶囊、倒计时牌、边框 | `--kind chrome` |
| 指向 | 1×2 | 箭头、目标框 | `--kind aim` |
| 河流 | 整张 | 河道长条 | `--kind river` |
| 数字 | 4×3 | `0-9`、`.`、`k` | `--kind digits` |
| 四包图标与边框 | 4×4 | 四包升级/刷新/冻结与方形边框 | `--kind packs --out client/assets` |
| 单包 HUD 合并图 | 4×3 | 底板 4 + 图标/金币 4 + 指向 2（后两格留空） | `--kind hud-combo` |
| 技能图标 | 3×3 / 2×2 | 英雄技能 | 按行数均分 |

- 全部生成图一律纯绿底 `#00ff00`，包括页面背景与对局底图；主体完整落在绿幕内。`scripts/crop_pack_hud_sheet.py` 按绿通道主导度 `g - max(r, b)` 抠 alpha（容差 10–48），不要求像素值为纯绿。
- 每条 prompt 必须写明目标成品宽×高（例如 `exactly 1280 pixels wide and 720 pixels tall`），并包含 `crop strictly to this exact pixel size without scaling or distortion`。
- 出图后先抠绿收紧，再严格按目标尺寸裁剪；禁止缩放变形。模型不支持目标比例时用整数倍画布出图，再按目标尺寸裁剪。
- 数字图集不按 4×3 等分格位直裁：`--kind digits` 按整行提取字形后统一归一（字高 124、墨迹下沿基线 149、128×176 格内水平居中），消除生成模型的行间基线漂移、字高差异与越格字形。
- 座位栏框与手牌卷轴是独立透明图层，不随底图重出。

## 4. 后处理

```sh
# 缩放到成品尺寸（不裁切）
sips -z <高> <宽> <源图> --out <成品>

# HUD 拼图裁切与抠绿
python3 scripts/crop_pack_hud_sheet.py --sheet <拼图.png> --kind icons --out <目录>

# 数字图集单色化与 BMFont 字号归一
python3 scripts/restyle_pack_digits.py --atlas <digits.png> --mode shade

# 卡面/立绘去水印、派生头像与卡面
python3 scripts/process_assets.py --covers output/effect-covers/generated \
  --faces client/assets/common/cards/faces \
  --manifest client/assets/common/asset_manifest.json

# 程序生成的软件背景
python3 scripts/gen_ui_assets.py
```

- 成品覆盖后执行 `make asset-compress` 与 `make client-import`；`.import`/`.md5` 由压缩工具生成，不手改。
- 卡面与立绘生成器会在右下角加水印，`prompt` 中的 `no watermark` 不能阻止；水印框与采样行见[卡面](content/card-covers.md) §4。
- 页面结构框架重出后用 `make ui-wireframe PAGE=<页面>` 的实测矩形核对分区，偏差超过约 2% 时重出或调整 prompt。

## 5. 校验

```sh
python3 scripts/validate_image_requirements.py   # 需求列表与文件/尺寸/链接
python3 scripts/validate_textures.py             # 运行时槽位与登记册
make data-check-textures                         # 合并门禁分组
make client-smoke SMOKE=cards                    # 页面背景与纹理解析
```

- 需求列表校验失败时按报错修正表格、文件或尺寸，不放宽校验。
- 新增或删除图片时同一任务内更新需求列表、任务文档与索引。

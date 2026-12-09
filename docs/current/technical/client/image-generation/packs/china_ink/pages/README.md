# china_ink 页面背景

> 状态：待生成
> 范围：水墨包 9 页两层背景的生成任务。客户端当前只在对局页按包切换，页面背景接入前本任务不生效；接入范围见[决策 0005](../../../../../../../decisions/0005-board-resource-packs.md)。

## 参数

| 项 | 取值 |
| --- | --- |
| 平台 | desktop / pad / phone |
| 成品尺寸 | 氛围图 512×512；结构框架桌面/平板 1280×720，手机大厅与对局 960×540 |
| 出图画布 | 氛围图 `1:1`、`quality=2K`；结构框架 `16:9`、`quality=2K`（2816×1584） |
| 内容位置 | 与默认包同一分区比例，见 [default pages §3](../../default/pages/README.md) |
| 绿幕/拼图 | 不用绿幕，整张出图 |
| 成品路径 | `client/assets/packs/china_ink/{desktop,pad,phone}/ui/bg/bg_<page>.png` 与 `bg_<page>_surface.png` |
| 后处理 | `sips -z` 不裁切；`make asset-compress`、`make client-import` |
| 状态 | 待生成 |

## 1. 生成方式

以[默认包页面任务](../../default/pages/README.md)的模板与 9 页 `{hint}` / `{layout}` 为结构基线，开头拼接[套图总 prompt](../master.md) §3，并按 §2 替换材质词；分区比例、尺寸与筛选规则不变。

- 对局页的 `bg_game.png` 与 `bg_game_surface.png` 已随资源包落盘；本任务只补其余 8 个页面，手机结构框架只补大厅。

## 2. 材质替换

| 默认包 | 本包 |
| --- | --- |
| Deep indigo navy nautical chart paper (#0a1524 to #122a42) | cold pale grey xuan paper #d6d0c2 with soft black ink wash |
| faint engraved latitude and longitude grid | faint ink brush grid and wash blooms |
| thin muted cyan and antique gold hairlines | thin muted gold and cinnabar hairlines |
| subtle watercolor staining, aged paper texture | ink wash blooms, fibrous xuan paper texture |
| tiny constellation dots and small engraved compass motifs | the twenty-eight Chinese lunar mansions, faint ink-wash mountains, a small cinnabar seal |

外层氛围图模板同步替换为：

```text
Seamless ambient texture, square, outermost background layer of a dark strategy game, Chinese ink-wash dialect. Deep ink-blue black vellum (#0b1116 to #12191d) with very faint ink wash blooms and fine xuan-paper grain. Only tiny scattered dim gold star specks and extremely subtle lunar-mansion hairlines at very low contrast, evenly distributed across the ENTIRE surface. Theme hint, very faint: {hint}. Absolutely no compass rose, no border, no frame, no emblem, no large object, no horizon, no directional structure, no corner decorations, no bright spots, no focal point, no vignette. Uniform brightness and detail everywhere so any crop from any position looks the same. No text, no letters, no symbols.
```

`{hint}` 取默认包同页母题，按水墨风格弱化；对局页改用二十八宿。

## 3. 软件背景

| 项 | 取值 |
| --- | --- |
| 平台 | 全平台 |
| 成品尺寸 | 512×512 |
| 出图画布 | `1:1`、`quality=2K` |
| 内容位置 | 整屏铺底，任意裁切成立；无主体、无边框 |
| 绿幕/拼图 | 不用绿幕，整张出图 |
| 成品路径 | `client/assets/packs/china_ink/common/ui/bg/bg_main.png` |
| 后处理 | `sips -z 512 512`；`make asset-compress`、`make client-import` |
| 状态 | 待生成；客户端按包解析待接入 |

提示词沿用 §2 的外层氛围图模板，成品改为 512×512；本包只改材质词。

## 4. 验收

- 与默认包同页线框叠加，分区边界偏差不超过约 2%。
- 墨色不压卡牌与白字；画面无主体、无边框、无强对比。
- 三端为独立出图，不通过缩放其他档位替代。

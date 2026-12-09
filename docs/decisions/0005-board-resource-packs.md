# 对局页视觉做成资源包，免费包本地切换，付费包只规划

## 决策

对局页的全部视觉层（氛围图 `bg_game.png` 与分区材质 `bg_game_surface.png`，桌面/平板/手机三端各一套）收敛为「资源包」。现有视觉是默认包 `default`，路径不变；新增两个中国风包 `china_ink`（宣纸水墨）与 `china_palace`（朱砂宫阙），与默认包一起免费，在账号页「外观」区块切换，选择存本机 `user://settings.cfg` 的 `[appearance] board_pack`，下一次进入对局页生效。中国风包沿用默认包的分区比例，但把分区带从河道改成平视长城带。后续付费资源包只做规划：不在本轮实现购买、服务端校验与下载。

资源包只是视觉外壳：不改变对局页布局、控件矩形、卡牌尺寸与玩法；卡面、头像、技能图标属于内容资源，不随包切换。

## 原因

对局页的视觉全部合并在两张背景图里，座位栏围框、手牌卷轴等外饰也已合成进分区材质，包化只需要替换文件而不必拆分控件。把默认视觉显式建模成包，后续新增包只增加一组图与一条清单项，不必改动页面代码。免费包先验证切换、持久化、分包与登记链路；付费包依赖账号、服务端清单下发、购买校验与下载，超出本轮范围，先写清前置依赖避免机制设计返工。

免费与付费只影响获取方式，不改变资源包的内容结构与解析路径，付费包接入时不需要重做客户端表现层。

## 排除的替代方案

- 在页面代码里按包 id 写死多组 `res://` 路径：每新增一包都要改页面与测试，且资源包清单无法被账号页遍历。
- 本轮就做服务端下发包清单与下载：需要账号、鉴权、对象存储与本地缓存策略，与本轮「免费切换」目标无关；付费规划中已列前置依赖。
- 把资源包做成完整主题（含颜色令牌、字体、图标）：当前只有深色一套主题，资源包范围限定在对局页背景，避免与主题系统混在一起。
- 只包化氛围图、保留分区材质固定：外饰与材质正是不同资源包的差异所在，只换氛围图看不出切换效果。

## 执行

- 清单与解析：`client/autoload/appearance.gd`（autoload `Appearance`），`PACKS` 顺序即账号页展示顺序，当前为 `default`、`china_ink`、`china_palace`；`game_asset()` 先查当前包、缺图回退默认包；包目录为 `client/assets/packs/<id>/<平台>/ui/bg/`。
- 出图：两包各 6 张（氛围图 + 三端分区材质），提示词与长城带约定见 [page-background-prompts §3.2](../current/technical/client/page-background-prompts.md)。
- 页面接入：`PageBackgrounds` 对 `page == "game"` 走 `Appearance.game_asset()`，其余 8 个页面固定读默认目录。
- 账号页：`AccountAppearanceSection` 展示缩略图、名称、免费标记与选中态；切换只调用 `Appearance.select()`。
- 分包：`client/export_presets.cfg` 的桌面预设排除 `assets/packs/*/phone/*` 与 `assets/packs/*/pad/*`，移动预设排除 `assets/packs/*/desktop/*`。
- 付费规划：见[商业化需求](../requirements/commercialization.md)与[版本路线](../version-roadmap.md)；实现时新增服务端包清单、购买校验与下载，客户端保持同一解析入口。

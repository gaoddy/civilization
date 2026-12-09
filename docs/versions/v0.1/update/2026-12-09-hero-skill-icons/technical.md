# 英雄技能图标技术方案

状态：已实现

## 1. 边界

- 为 32 位英雄引用的 66 个英雄技能各生成一张专属位图图标。
- 只替换英雄行主动技能按钮、被动技能标记与英雄详情技能列表的图标表现；不改技能规则、费用、次数、可用性与瞄准流程。
- 商店、刷新、升时代、冻结等通用图标继续使用 `Icons` 矢量绘制。

## 2. 资源

- 路径：`client/assets/common/ui/skill-icons/<skill_id>.png`，128×128、不透明 RGB。
- 文件名即技能 id，与 `docs/current/product/content/entities/skills/<id>.md` 一一对应。
- 生成清单：`scripts/skill_icon_prompts.json`，记录每个技能的主体与背景配色，以及九宫格分组。
- 风格、prompt 模板与裁切流程见[技能图标生成](../../../../current/technical/client/image-generation/content/skill-icons.md)。
- 压缩与导入走现有 `make asset-compress` 与 `make client-import`，产物为 BC7/ASTC、不开 mipmap。

## 3. 客户端

- 新增 `client/ui/base/skill_icons.gd`（`SkillIcons`）：
  - `path_for(skill_id)` 拼 `res://assets/common/ui/skill-icons/<id>.png`，空 id 或含路径分隔符返回空串；
  - `texture(skill_id)` 经 `UIArt.texture` 加载并按路径缓存，缺图也缓存；
  - `has_icon(skill_id)` 供调用方决定是否留图标位；
  - `draw(canvas, skill_id, rect)` 返回是否绘制。
- 新增 `client/ui/base/skill_icon.gd`（`SkillIcon extends Control`）：方形技能图标控件，有图铺图，缺图回退 `Icons` 的 `hero_power` / `passive_skill`。
- `GameIconButton` 增加 `skill_id`；有图时按按钮边长内收 9% 铺满，缺图回退原矢量图标。禁用仍由整枚 `modulate` 压暗，激活仍由边框换色，不对位图换色。
- `GameHeroRow`：主动技能按钮与 `PassiveSkillChip` 在创建时写入 `skill_id`；被动格有图时铺图，缺图回退通用被动图标。
- `SkillList`：标题行在技能名前插入 `SkillIcon`（边长 `skill-icon-size`，24），仅在该技能有位图时创建。
- `CardDB.skill_info()` 返回值补 `id`，供技能列表取图。
- `UITheme.SCENARIO` 增加 `skill-icon-size: 24`。

## 4. 文档

- `docs/current/product/ui/icons.md`：新增「英雄技能图标」一节，明确位图是唯一一类非矢量图标。
- `docs/current/technical/client/textures.md`：登记技能图标槽位、`SkillIcons` / `SkillIcon` 组件与替换流程。
- `docs/current/technical/client/image-generation/content/skill-icons.md`：新增生成规范。
- `docs/current/product/ui/pages/game.md`、`components/gallery-detail.md`、`technical/client/image-generation/assets.md`：同步图标表现与资源索引。

## 5. 验证

- `python3 scripts/validate_textures.py`：技能图标源码、资源占位与槽位均已登记。
- `make data-check-if-changed`：文档、内容、生成数据与纹理登记通过。
- `make client-check`：客户端静态检查通过。
- `make client-smoke TESTS=ui_smoke_cards`：技能列表图标、66 个技能全部有图、未知技能回退通过。
- `make client-smoke TESTS=ui_smoke_side`：英雄行主动/被动技能节点结构不变。
- `make ui-preview-check PAGE=game FIXTURE=game FOCUS=PlayersPanel`：对局页正常装载。

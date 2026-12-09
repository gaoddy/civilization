待确认

# 弱势玩法归属英雄设计

## 背景

英雄候选按本局启用的 5 个玩法过滤：英雄任一条 `play:` 命中本局玩法才进入候选。判断供给要分两个口径：**可入选**（任一条 `play:` 命中）决定选英雄阶段能否出现，**专属**（只挂一个 `play:`）决定这个玩法有没有自己的面孔。

当前 32 张英雄卡里，只有病毒与植物界的专属英雄达到 2 张；鸟纲、头足纲、鱼纲、昆虫纲、水螅纲 5 个玩法 0 专属，爬行纲 1 专属；真菌界、细菌域、原生生物界各 0 可入选。也就是说，13 个玩法里有 9 个没有足够的本命英雄，其中 3 个完全没有可入选英雄。

| 玩法 | 现有可入选 | 现有专属 | 本设计新增 | 设计后可入选 | 设计后专属 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 哺乳纲 | 20 | 12 | 0 | 20 | 12 |
| 机械 | 9 | 5 | 0 | 9 | 5 |
| 鸟纲 | 6 | 0 | 2 | 8 | 2 |
| 爬行纲 | 6 | 1 | 0 | 6 | 1 |
| 头足纲 | 5 | 0 | 2 | 7 | 2 |
| 鱼纲 | 4 | 0 | 2 | 6 | 2 |
| 昆虫纲 | 4 | 0 | 2 | 6 | 2 |
| 水螅纲 | 4 | 0 | 2 | 6 | 2 |
| 病毒 | 2 | 2 | 2 | 4 | 4 |
| 植物界 | 2 | 2 | 2 | 4 | 4 |
| 真菌界 | 0 | 0 | 3 | 3 | 3 |
| 细菌域 | 0 | 0 | 1 | 1 | 1 |
| 原生生物界 | 0 | 0 | 1 | 1 | 1 |

本设计以补英雄与同名随从为主，同时允许对现有真菌、细菌、原生生物卡做必要调整；不通过「每局必带哺乳纲/机械」这类强制玩法规则来掩盖供给缺口。第二批把用户点名的鸟纲、头足纲、鱼纲、昆虫纲、水螅纲、病毒、植物界各补到 2 位专属英雄；细菌域与原生生物界上一批各 1 位，是否补到 2 位见 Q007。

## 目标

- 13 个玩法都至少有 1 张专属英雄卡；真菌界、细菌域、原生生物界补齐可入选英雄。
- 用户点名的 7 个玩法（鸟纲、头足纲、鱼纲、昆虫纲、水螅纲、病毒、植物界）各补到 2 张专属英雄卡。
- 每位英雄都配同 id、同名的随从卡，符合[卡牌规范](../../../../current/product/content/spec/card.md) §2.1。
- 新英雄全部是具名卡 A 档的科学家，沿用「回合开始时获得一张自身玩法效果牌」的英雄特性。
- 数值只允许用现有机制表达，不新增关键词、不新增结算原语。
- 英雄池从 32 张扩到 51 张（第一批 5 张 + 第二批 14 张）。
- 存量卡与技能可以作为调整对象，但本轮只出设计，不改数据。

## 设计原则

1. **先补归属，再谈厚度。** 第一批先让真菌/细菌/原生生物有英雄；第二批让每个玩法至少 1 位本命，并把点名的 7 个玩法各补到 2 位。不用强制配牌规则改写对局生成。
2. **英雄技能只做主动或被动。** 不登记战吼、护盾、亡语等随从战场关键词；赋予目标的关键词不计入英雄自身。
3. **同 id 同名随从是必配项。** 英雄与随从分属两个池，`name` 与 `categories` 完全一致，`skills` 各自维护。
4. **真菌走亡语/复生，细菌走传染，原生生物走成长/吞噬。** 三者与现有玩法机制词汇保持一致，不跨色借牌。
5. **不改变现有 32 张英雄。** 新卡是增量，不重排、不改名、不替换。
6. **存量优先复用。** 新英雄与随从优先复用现有技能与结算原语；只有玩法限定或身份需要时才新增技能。存量卡只做必要调整，不借机重做整个卡池。
7. **本命 = 只挂该玩法。** 第二批 14 位英雄的 `categories` 只写一个 `play:`，确保在任何含该玩法的对局里都算归属，而不是靠多玩法共享凑数。

## 第一批：真菌界、细菌域、原生生物界

以下 5 位全部按「新增」设计。若只取其中一位真菌英雄，真菌界仍有归属；若三位全上，真菌界一次补齐三种风格。

### 1. 罗伯特·胡克（robert-hooke，真菌界）

```yaml
id: robert-hooke
name: 罗伯特·胡克
categories: [play:fungus]
skills: [hooke-micrographia, hooke-cell-aura]
introduction: 英国自然哲学家，1665 年出版《显微图谱》，首次描绘霉菌与细胞结构，并创造了「细胞」一词，开启微观世界的研究。
```

| 技能 | 类型 | 费用 / 次数 | 效果 |
| --- | --- | --- | --- |
| `hooke-micrographia` 显微术 | 主动 | 1 金 / 1 次 | 使一个友方真菌界随从获得一次成长，并使其获得嘲讽直到本回合结束 |
| `hooke-cell-aura` 细胞命名 | 被动光环 | — | 你的真菌界随从获得 +0/+1 |

**同名随从**：`robert-hooke`，4 星，封建，4/7，真菌界，`taxon: hominidae`，`subtype: microbiology`；技能复用 `battlecry-friendly-fungus-growth-once`（菌落）与 `keyword-taunt`（搦战）：战吼，使一个友方真菌界随从获得一次成长；嘲讽。技能名沿用存量文案，不再新增「显微图谱」；若必须保留专名，见 Q004。

**平衡边界**：英雄 1 金单体成长，附带一回合嘲讽，按关键词折算约 2.5 点，与 1 金主动技能同档；随从 4/7 加嘲讽与一次成长合计约 13.5，落在 4 星参考白板 13 附近。

### 2. 戴芳澜（dai-fanglan，真菌界）

```yaml
id: dai-fanglan
name: 戴芳澜
categories: [play:fungus]
skills: [dai-fungus-archive, dai-fungus-taxonomy]
introduction: 中国真菌学奠基人，二十世纪三十年代创建真菌学研究室，主编《中国真菌总汇》，系统整理中国真菌资源与分类。
```

| 技能 | 类型 | 费用 / 次数 | 效果 |
| --- | --- | --- | --- |
| `dai-fungus-archive` 菌种保藏 | 主动 | 2 金 / 1 次 | 发现一张真菌界随从 |
| `dai-fungus-taxonomy` 分类学 | 被动光环 | — | 你的真菌界随从获得 +1 攻击力 |

**同名随从**：`dai-fanglan`，5 星，现代，5/9，真菌界，`taxon: hominidae`，`subtype: mycology`；技能「菌种志」：战吼，使一个友方真菌界随从获得三次成长。

**平衡边界**：发现按 3 金属性价值设计，2 金是现有发现类主动技能的档位（达尔文、达·芬奇、高德纳）；随从 5/9 加三次成长合计 20，高于 5 星参考白板 18 两点，低于 5 星设计上限 22。

### 3. 皮耶罗·安东尼奥·米凯利（micheli，真菌界）

```yaml
id: micheli
name: 皮耶罗·安东尼奥·米凯利
categories: [play:fungus]
skills: [micheli-inoculation, micheli-mycelium-aura]
introduction: 意大利植物学家，1729 年在《植物新属》中首次系统描述真菌的孢子与繁殖方式，被后世称为真菌学之父。
```

| 技能 | 类型 | 费用 / 次数 | 效果 |
| --- | --- | --- | --- |
| `micheli-inoculation` 孢子接种 | 主动 | 2 金 / 1 次 | 使一个友方随从获得复生 |
| `micheli-mycelium-aura` 菌丝屏障 | 被动光环 | — | 你的真菌界随从获得嘲讽 |

**同名随从**：`micheli`，4 星，工业，4/8，真菌界，`taxon: hominidae`，`subtype: mycology`；技能「孢子繁殖」：战吼，使一个友方真菌界随从获得复生。

**平衡边界**：复生按 3 点折算，2 金主动与效果牌「有丝分裂」同价；随从 4/8 加复生合计 15，高于 4 星参考白板 2 点，属于可接受区间。嘲讽光环只改变攻击选目标，不增加身材。

### 4. 罗伯特·科赫（robert-koch，细菌域）

```yaml
id: robert-koch
name: 罗伯特·科赫
categories: [play:bacteria]
skills: [koch-postulates, koch-pathogen]
introduction: 德国细菌学家，分离出炭疽杆菌与结核杆菌，提出判断病原体的科赫法则，1905 年获诺贝尔生理学或医学奖。
```

| 技能 | 类型 | 费用 / 次数 | 效果 |
| --- | --- | --- | --- |
| `koch-postulates` 科赫法则 | 主动 | 2 金 / 1 次 | 使敌方攻击力最高的随从获得 2 层传染 |
| `koch-pathogen` 病原分离 | 被动 | — | 战斗开始时，使敌方最左侧随从获得 1 层传染 |

**同名随从**：`robert-koch`，4 星，工业，4/7，细菌域，`taxon: hominidae`，`subtype: microbiology`；技能「病原鉴定」：战斗开始时，使敌方最左侧随从获得 2 层传染。

**平衡边界**：2 层传染约 4 点，2 金主动与「瘟疫使者」的群体 4 层相比是单体定向、可控性更高；随从 4/7 加 2 层传染合计 15，落在 4 星参考白板附近。被动与巴斯德同层数，但巴斯德固定最左侧、科赫打攻击力最高，二者不重复。

### 5. 安东尼·范·列文虎克（leeuwenhoek，原生生物界）

```yaml
id: leeuwenhoek
name: 安东尼·范·列文虎克
categories: [play:protozoa]
skills: [leeuwenhoek-microscope, leeuwenhoek-animalcules]
introduction: 荷兰显微镜学家，1670 年代用自制显微镜首次观察到原生生物与细菌，被后世视为微生物学的先驱。
```

| 技能 | 类型 | 费用 / 次数 | 效果 |
| --- | --- | --- | --- |
| `leeuwenhoek-microscope` 显微观察 | 主动 | 1 金 / 1 次 | 使一个友方原生生物界随从获得一次成长 |
| `leeuwenhoek-animalcules` 微小动物 | 被动光环 | — | 你的原生生物界随从获得 +1 攻击力 |

**同名随从**：`leeuwenhoek`，3 星，封建，3/6，原生生物界，`taxon: hominidae`，`subtype: microbiology`；技能 `battlecry-friendly-protozoa-growth-once`（包囊）与 `deathrattle-friendly-protozoa-growth-once`（接合）：战吼，使一个友方原生生物界随从获得一次成长；亡语，使一个友方原生生物界随从获得一次成长。两个技能都复用现有技能，但有序元组与草履虫的单技能签名不同，不触发具名卡签名重复。

**平衡边界**：英雄 1 金单体成长，与弗莱明、鲁班同档；光环 +1 攻击只放大原生生物界的进攻面，不补生命。随从 3/6 加战吼、亡语各一次成长合计 13，正好等于 3 星设计上限 13。

## 第二批：其余七个玩法

以下 14 位全部新增，每个玩法 2 位：1 位负责该玩法的核心机制，1 位负责第二种风格。14 位的 `categories` 都只挂单一 `play:`，同名随从与英雄同 id、同 categories。只组合现有机制，不新增关键词或结算原语；主动技能统一为 1 金或 2 金、每回合 1 次。

### 1. 鱼纲（fish）

| 英雄 | 风格 | 主动技能 | 被动技能 | 同名随从 |
| --- | --- | --- | --- | --- |
| **彼得·阿特迪** `peter-artedi` | 节奏/分类 | `artedi-ichthyology` 鱼类学基础，1 金/1 次：使一个友方鱼纲随从获得一次成长并获得无视嘲讽直到回合结束 | `artedi-fin-aura` 你的鱼纲随从获得 +0/+1 | 4 星封建 5/7，`battlecry-friendly-fish-growth-once` + `keyword-ignore-taunt` |
| **西尔维娅·厄尔** `sylvia-earle` | 深海/质量 | `earle-deep-sea` 深海探索，2 金/1 次：使一个友方鱼纲随从获得 +2/+2 并获得无视嘲讽直到回合结束 | `earle-ocean-aura` 你的鱼纲随从获得 +1 攻击力 | 5 星现代 6/9，`battlecry-friendly-fish-growth-once` + `keyword-windfury` |

平衡：阿特迪 5/7 加成长与无视嘲讽约 16，4 星参考白板 13；厄尔 6/9 加成长与风怒约 20，5 星参考白板 18。两位都在参考白板加 4 的常见区间内。

### 2. 昆虫纲（insect）

| 英雄 | 风格 | 主动技能 | 被动技能 | 同名随从 |
| --- | --- | --- | --- | --- |
| **玛丽亚·西比拉·梅里安** `maria-sibylla-merian` | 变态/铺场 | `merian-metamorphosis` 变态发育，1 金/1 次：使一个友方昆虫纲随从获得 +1/+1 和繁衍 1 | `merian-illustration-aura` 你的昆虫纲随从获得 +0/+1 | 3 星封建 3/4，`battlecry-other-insect-growth-once` + `deathrattle-summon-1-worker-bee` |
| **爱德华·O·威尔逊** `e-o-wilson` | 超个体/群体 | `wilson-superorganism` 超个体，2 金/1 次：使你的昆虫纲随从获得 +1/+1 | `wilson-pheromone-aura` 你的昆虫纲随从获得 +1 攻击力 | 5 星现代 5/9，`wilson-colony-growth` + `keyword-breed-1` |

平衡：梅里安 3/4 加「其他昆虫全体成长一次」与召唤 1/1 约 13，正好是 3 星参考白板加 4；威尔逊 5/9 加同款全体成长与繁衍 1 约 18，等于 5 星参考白板。威尔逊使用同效果但专属命名的战吼，避免 5 星昆虫纲效果签名重复；铺场收益随昆虫数量放大，但 3 星、5 星阶段的场面宽度有限，仍落在参考区间内。

### 3. 水螅纲（cnidarian）

| 英雄 | 风格 | 主动技能 | 被动技能 | 同名随从 |
| --- | --- | --- | --- | --- |
| **亚伯拉罕·特兰布莱** `abraham-trembley` | 再生/复生 | `trembley-regeneration` 再生实验，2 金/1 次：使一个友方水螅纲随从获得复生和 +0/+1 | `trembley-hydra-aura` 你的水螅纲随从获得 +0/+1 | 4 星封建 4/5，`keyword-reborn` + `trembley-budding` |
| **利比·海曼** `libbie-hyman` | 分类/护甲 | `hyman-invertebrate` 无脊椎动物学，1 金/1 次：使一个友方水螅纲随从获得 +2/+2 | `hyman-taxonomy-aura` 你的水螅纲随从获得 +1 攻击力 | 4 星现代 4/8，`keyword-armor-1` + `deathrattle-friendly-cnidarian-growth-once` |

平衡：特兰布莱 4/5 加复生与亡语成长约 14，略高于 4 星参考白板 13，用于补偿复生需要先站场才触发的口径；海曼 4/8 加减伤 1 与亡语成长约 16。复生按 3 点、减伤 1 按 2 点折算。

### 4. 鸟纲（bird）

| 英雄 | 风格 | 主动技能 | 被动技能 | 同名随从 |
| --- | --- | --- | --- | --- |
| **尼古拉斯·廷伯根** `niko-tinbergen` | 行为/风怒 | `tinbergen-instinct` 本能行为，1 金/1 次：使一个友方鸟纲随从获得风怒直到回合结束 | `tinbergen-behavior-aura` 你的鸟纲随从获得 +1 攻击力 | 4 星现代 4/7，`battlecry-friendly-bird-growth-once` + `keyword-windfury` |
| **恩斯特·迈尔** `ernst-mayr` | 物种/质量 | `mayr-speciation` 物种形成，1 金/1 次：使一个友方鸟纲随从获得 +2/+2 | `mayr-isolation-aura` 你的鸟纲随从获得 +0/+1 | 5 星现代 6/9，`battlecry-friendly-bird-growth-once` + `keyword-reborn` |

平衡：廷伯根 4/7 加成长与风怒约 16；迈尔 6/9 加成长与复生约 20。风怒与复生按 3 点折算。

### 5. 头足纲（cephalopod）

| 英雄 | 风格 | 主动技能 | 被动技能 | 同名随从 |
| --- | --- | --- | --- | --- |
| **J. Z. 杨** `jz-young` | 神经/潜行 | `young-neuroanatomy` 神经解剖，1 金/1 次：使一个友方头足纲随从获得潜行和 +1 攻击力直到回合结束 | `young-ganglion-aura` 你的头足纲随从获得 +1 攻击力 | 4 星现代 5/7，`keyword-stealth` + `jz-young-mimic` |
| **珍妮弗·马瑟** `jennifer-mather` | 认知/伪装 | `mather-cognition` 认知实验，2 金/1 次：使一个友方头足纲随从获得 +1/+1 和潜行直到回合结束 | `mather-camouflage-aura` 你的头足纲随从获得 +0/+1 | 5 星现代 6/9，`mimic-1` + `keyword-poison` |

平衡：杨 5/7 加潜行与拟态 1 约 17；马瑟 6/9 加拟态 1 与剧毒约 20。潜行按 3 点、剧毒按 3 点、拟态 1 按 2 点折算。

### 6. 病毒（virus）

| 英雄 | 风格 | 主动技能 | 被动技能 | 同名随从 |
| --- | --- | --- | --- | --- |
| **德米特里·伊万诺夫斯基** `dmitri-ivanovsky` | 传染/入口 | `ivanovsky-tmv` 烟叶花叶病，1 金/1 次：使一个随机敌方随从获得 2 层传染 | `combatstart-random-enemy-contagion-1` 战斗开始时，使一个随机敌方随从获得 1 层传染 | 3 星工业 3/6，`keyword-contagion` + `ivanovsky-filterable-agent` |
| **温德尔·斯坦利** `wendell-stanley` | 结晶/质量 | `stanley-crystallization` 病毒结晶，2 金/1 次：使一个友方病毒随从获得 +2/+2 和 1 层传染 | `stanley-protein-aura` 你的病毒随从获得 +0/+1 | 4 星现代 5/7，`keyword-contagion` + `battlecry-friendly-virus-plus-1-attack` |

平衡：伊万诺夫斯基 3/6 加传染与随机传染 1 约 13；斯坦利 5/7 加传染与 +1 攻击约 16。传染按 2 点折算。伊万诺夫斯基的被动直接复用 `combatstart-random-enemy-contagion-1`，与巴斯德的固定最左侧被动区分；同名随从使用同效果但专属命名的战斗开始技能，避免 3 星病毒效果签名重复。

### 7. 植物界（plant）

| 英雄 | 风格 | 主动技能 | 被动技能 | 同名随从 |
| --- | --- | --- | --- | --- |
| **泰奥弗拉斯托斯** `theophrastus` | 植物志/播种 | `theophrastus-botany` 植物志，1 金/1 次：使一个友方植物界随从获得播种和 +0/+2 | `theophrastus-plant-aura` 你的植物界随从获得 +0/+1 | 4 星古典 5/7，`keyword-sow` + `battlecry-friendly-plant-kingdom-growth-once` |
| **芭芭拉·麦克林托克** `barbara-mcclintock` | 转座/繁衍 | `mcclintock-transposon` 转座子，2 金/1 次：使一个友方植物界随从获得 +2/+2 和繁衍 1 | `mcclintock-genome-aura` 你的植物界随从获得 +1 攻击力 | 5 星现代 6/9，`keyword-breed-1` + `battlecry-plant-growth-twice` |

平衡：泰奥弗拉斯托斯 5/7 加播种与成长约 16；麦克林托克 6/9 加繁衍 1 与两次成长约 21。播种与繁衍按 2 点折算。

### 签名与复用核查

- 14 张同名随从的技能元组都与现有具名科学家随从不同；`penicillium`、`ostrich`、`hiv` 等非具名卡的同技能组合不触发具名卡签名冲突。
- 随从技能优先复用：鱼/鸟用 `battlecry-friendly-*-growth-once`，昆虫用 `battlecry-other-insect-growth-once`，水螅用 `deathrattle-friendly-cnidarian-growth-once`，病毒用 `keyword-contagion` 与随机传染，植物用 `keyword-sow`、`keyword-breed-1` 与 `battlecry-plant-growth-twice`。
- 新技能主要是 14 个主动技能与 13 个被动光环；主动技只组合现有 `growth`、`modify_stats`、`grant_keyword` 等 op，不新增结算原语。

## 存量调整

本轮仍不改数据。以下调整与新增英雄同批评估，全部只组合现有结算原语，不新增关键词、不新增 op；标「示意」的数值是设计参考，不是定稿。

### 1. 群体传染包的成本倒挂（P0，需先选路线）

这 5 张效果牌同属「群体伤害 + 传染」一条曲线，但费用与强度不匹配，`plague-spread` 还违反 4 费星级规则。病毒与细菌共用这条曲线；只改细菌两张会让病毒卡继续在同费上压制，所以同批列出。

| 卡 | 玩法 | 星 | 费 | 现效果 | 问题 |
| --- | --- | --- | --- | --- | --- |
| `contagion-outbreak` 传染爆发 | 病毒 | 5 | 3 | 全体 6 伤 + 3 层传染 | 3 金档群伤已越线 |
| `contagion-chain` 传染连锁 | 病毒 | 6 | 3 | 全体 4 伤 + 4 层传染 | 3 金档强度偏高 |
| `plague-doctor` 瘟疫医生 | 细菌 | 6 | 3 | 全体 8 伤 + 8 层传染 | 3 金档明显越线，同费严格压过 `contagion-outbreak` |
| `plague-bomb` 瘟疫炸弹 | 病毒 | 6 | 3 | 全体 10 伤 + 5 层传染 | 超过 4 金「全体 5 伤」上限 |
| `plague-spread` 瘟疫扩散 | 细菌 | 5 | 4 | 全体 3 伤 | 4 费却只有 3 伤；4 费只允许 6–7 星 |

**路线 A（推荐）**：按 [`economy-and-numbers.md`](../../../../current/product/systems/economy-and-numbers.md) §6 压回现有费用档。示意值：

| 卡 | 星 | 费 | 示意效果 | 定位 |
| --- | --- | --- | --- | --- |
| `contagion-outbreak` | 5 | 2 | 全体 3 伤 + 1 层传染 | 低费起手 |
| `contagion-chain` | 6 | 3 | 全体 3 伤 + 3 层传染 | 均衡铺染 |
| `plague-doctor` | 6 | 3 | 全体 2 伤 + 5 层传染 | 叠染 |
| `plague-bomb` | 6 | 3 | 全体 4 伤 + 2 层传染 | 爆发 |
| `plague-spread` | 6 | 4 | 全体 5 伤 + 1 层传染 | 4 费上限 |

调整后每张卡在同一费用内都有独立定位，没有严格支配；`plague-spread` 回到 4 费 6 星。示意值只保证不再严格支配，不保证逐张落在 §6 上限内；最终数值以模拟器与 `balance-report` 为准。

**路线 B**：新增 5 金效果牌档，保留 3 金高伤卡，把 `plague-spread` 升到 5 金重做。需要修改 §6 的费用表，属于产品规则变更，影响所有玩法的效果牌预算；本轮不推荐。

### 2. `purify` 补护甲压制（P1）

`purify`（净化，3 金 7 星，真菌/细菌）只在战斗开始时移除攻击力最高敌方随从的成长，面对护甲流没有作用。

建议同一目标上先移除护甲（本场战斗），再移除全部成长：

- 扩展现有技能 `combatstart-remove-top-attack-enemy-growth`，不新增技能 id。
- 复用现有 `RemoveKeyword`（`keyword: armor`，`duration: combat`），不新增 op。
- 顺序不能反：先移除成长会降低攻击力，可能让 `top_attack` 改选目标。
- `keyword_set` 会排除被压制的关键词，`armor_value` 随之归零，护甲在本场战斗内失效。
- 费用与星级不变；改后 `purify` 同时是成长与护甲的 tech 牌，补上审计里的「护甲没有敌方关键词移除」缺口。

### 3. `antibiotic` 去掉细菌限定（P2）

`antibiotic`（抗生素，1 金 2 星）当前只能使一个友方**细菌域**随从获得减伤 2 直到回合结束。建议目标改为「一个友方随从」。

1 金 2 减伤约合 4 属性，仍在 1 金档内；减伤 ≥ 攻击时可使剧毒主伤害归零，是对剧毒的低星可用答案。卡仍只会在启用细菌域的对局出现，不是全玩法中立 tech；这是玩法池模型的边界，本轮不改。

### 4. 给原生生物成长线与真菌复生线各一个中盘载体（P2）

新英雄的主动技能能直接给目标，但两条线在 2–4 星缺少对应载体。建议各调整一张同费卡，不新增卡牌：

| 卡 | 星 | 身材 | 现技能 | 建议 | 理由 |
| --- | --- | --- | --- | --- | --- |
| `euglena` 眼虫 | 3 | 3/6 | 攻击光环 + 亡语召唤 1/1 | 攻击光环 + 亡语使一个友方原生生物界随从获得两次成长 | 给列文虎克的成长线一个 3 星载体；召唤 1/1 与成长两次同属召唤/小效果档，单卡价值基本持平 |
| `shiitake` 香菇 | 4 | 4/5 | 分解 + 使目标 -2 攻击 | 分解 + 复生；身材 4/5 | 给米凯利的复生线一个中盘载体；复生是真菌的核心身份，-2 攻击是通用减益；4/5 + 分解 + 复生合计 13，等于 4 星参考白板；复生最小星级为 4，因此从 3 星上移到 4 星 |

香菇复用现有 `keyword-reborn`；眼虫新增 1 个亡语成长两次技能（复用现有 `growth` op，不新增结算原语）。只改这两张卡的技能列表。

### 5. 胡克随从优先复用存量技能（P1）

胡克同名随从原设计新增「显微图谱」，它和 `penicillium` 的 `battlecry-friendly-fungus-growth-once` 同效果。技能签名唯一性只约束具名卡，`penicillium` 不是具名卡；但新增一个同效果技能没有收益。建议改为：

- `battlecry-friendly-fungus-growth-once`（显示名「菌落」）
- `keyword-taunt`（显示名「搦战」）

签名（成长 + 嘲讽）与现有具名卡不重复；4/7 + 嘲讽 + 一次成长合计约 13.5，仍在 4 星参考白板 13 附近。代价是卡面技能名从「显微图谱」变成「菌落」；若必须保留专名，则保留新技能，技能总数 +1（见 Q004）。

### 6. 已核查但本轮不改（P3）

- **`primordial-fungus` 归植物界、`tuberculosis` 归病毒**：两张卡的文档都在「风险」里写明这是玩法分类而非生物学分类，属于有意设计，不作为错置调整。
- **三张 4 星 2/8「+5/+5」光环**（`fungus-aura`、`bacteria-aura`、`primordial-aura`）：同构循环，保留。新英雄的 +0/+1、+1 攻击光环会与 `fungus-aura` 叠加，落地后看模拟数据再决定是否降到 +4/+4。
- **三张 5 星 6/12 国王**（`fungus-king`、`bacteria-king`、`primordial-king`）：同构循环，保留；新英雄不替代它们。
- **友方传染净化**：`RemoveKeyword` 只压制关键词，`apply_contagion` 仍按 `contagion` 字段每回合扣血，不清已叠层数；`RemoveGrowth` 也不碰传染。真净化需要新 op，超出本轮边界，`purify` 不改成传染净化。
- **繁衍不可移除**：`remove_growth` 只清成长，`breed` 是独立字段；要移除繁衍需要新 op，本轮不做。
- **全玩法中立 tech 卡**：卡池按本局启用玩法过滤，中立 tech 需要新的分类模型，本轮不做。

### 7. 落地校验

- 改动卡：5 张群体传染效果牌 + `purify` + `antibiotic` + `euglena` + `shiitake`，共 9 张；同步实体文档、`cards.json`、`skills.json`、`client-content.json` 与 `client/text/{zh-Hans,en}.csv`。
- `purify` 扩展现有技能（新增一条 `RemoveKeyword(armor, combat)` 效果，保留 `RemoveGrowth`），新增模板 `combatstart-remove-top-attack-keyword`，不新增技能 id；`antibiotic` 改为通用护甲授予；`euglena` 新增 1 个亡语成长两次技能；其余卡只改技能参数或复用现有技能。
- 跑 `make data-check`；`make balance-report` 只作参考，不阻断。
- 数值改动触及模拟器基线时跑 `make sim-determinism`。

## 实现前置

本轮只写设计，不改数据。真正落地时需要同步：

- 19 份英雄实体文档与 19 份同名随从实体文档，含「## 科普背书」七项与「## 出处」。
- 第一批 13 个新技能（10 个英雄技能 + 3 个随从技能）与 4 个复用技能；复用项：胡克随从 `battlecry-friendly-fungus-growth-once`、`keyword-taunt`；列文虎克随从 `battlecry-friendly-protozoa-growth-once`、`deathrattle-friendly-protozoa-growth-once`。
- 第二批 14 个主动技能全为新技能；14 个被动里 1 个复用 `combatstart-random-enemy-contagion-1`，其余 13 个为新技能（现有 `aura-other-*` 光环的文案带「其他」，不适合作英雄被动）。14 组随从技能全部复用现有技能，不新增随从技能。
- 合计新技能 45 个、复用 5 个（第一批 4 个 + 伊万诺夫斯基被动 1 个）；其中 4 个是同效果但专属命名的具名卡技能（`jz-young-mimic`、`wilson-colony-growth`、`ivanovsky-filterable-agent`、`trembley-budding`），用于满足效果签名唯一性。新技能补 `name`、`template` 与文案。
- `Discover` 原语增加可选 `playstyle` 字段（`pool=playstyle,playstyle=<玩法>`）；戴芳澜的「菌种保藏」用它只发现真菌界随从。这是现有原语的参数扩展，不新增 op。
- 存量调整另计：9 张现有卡（群体传染 5 张、`purify`、`antibiotic`、`euglena`、`shiitake`），其中 `purify` 扩展现有技能，`euglena` 新增 1 个亡语成长两次技能；其余只改参数或复用现有技能。
- `spec/named-cards.md` 登记 19 位具名卡 A 档，并保证技能签名不与现有具名卡重复。
- 校验口径：英雄卡 32 张改为 51 张；英雄索引、数据总览与卡牌/技能规范中的数量同步更新。若 Q007 决定给细菌域、原生生物界、爬行纲各补 1 位，则改为 54 张。
- `client/text/zh-Hans.csv` 由 `scripts/gen_text.py` 重新生成并提交。

## 排除项

- 不修改现有 32 张英雄卡；存量随从与效果牌只做「存量调整」里的提案，本轮不改数据。
- 第二批 14 位英雄不附带这 7 个玩法的存量卡数值调整；如后续要平衡，另开批次。
- 不新增关键词、不新增结算原语、不新增强制玩法规则。
- 不把「每局必带哺乳纲/机械」写进规则；本设计只补英雄供给，存量调整也不引入强制玩法规则。
- 不处理 v0.2 卡池增量里本文件未列出的其余随从与效果牌。

## 待确认事项

| 编号 | 事项 | 影响 | 提出日期 |
| --- | --- | --- | --- |
| Q001 | 归属版本：随 v0.2 卡池增量落地，还是在 v0.1 内补 | 影响版本路线图的冻结条款与卡池数量 | 2026-12-09 |
| Q002 | 真菌界三位是否全部上线，还是先取一位、其余留库存 | 影响英雄池数量（49 或 51）与开发量 | 2026-12-09 |
| Q003 | 新英雄是否全部标记科学家特性 | 影响回合开始效果牌的发牌池；真菌界只有 6 张效果牌 | 2026-12-09 |
| Q004 | 存量调整与本批英雄同批落地，还是拆成独立平衡批次；胡克随从用复用的「菌落」还是保留「显微图谱」专名 | 影响实现批次、验证范围、合并顺序与技能总数 | 2026-12-09 |
| Q005 | 群体传染包按路线 A 压回 §6，还是新增 5 金效果牌档（路线 B） | 影响 `economy-and-numbers.md` §6 与所有玩法的效果牌预算 | 2026-12-09 |
| Q006 | 19 位新英雄是否全部进 v0.2 首发池，还是按玩法分批上线 | 影响英雄池 51、开发量、版本路线图与商店体验 | 2026-12-09 |
| Q007 | 细菌域、原生生物界目前各 1 位专属，爬行纲 1 位专属；是否各补第 2 位 | 影响英雄池 51 或 54，以及是否真正做到「每个玩法 2 位专属」 | 2026-12-09 |

## 实现记录（2026-12-09）

本轮数据已按本文件的默认方案落地，`make data-check` 通过。最终数量：随从 503 张、效果牌 149 张、技能 582 个、英雄卡 51 张；新增 8 个模板、45 个技能（含 4 个专属命名的同效果具名卡技能）、19 位英雄与 19 张同名随从。

落地时按硬规则做了以下偏离，均已在实体文档与上方对应章节同步：

- **香菇**：复生最小星级为 4，从 3 星 3/6 上移到 4 星 4/5，仍为「分解 + 复生」。
- **特兰布莱**：复生最小星级为 4，从 3 星 3/5 上移到 4 星 4/5；亡语改用 `trembley-budding`（芽体增生，效果同 `deathrattle-friendly-cnidarian-growth-once`），避免与海曼在 4 星水螅纲形成同效果签名。
- **J. Z. 杨**：同名随从战吼改用 `jz-young-mimic`（拟态记忆，效果同 `mimic-1`），避免与 argonaut 同签名。
- **威尔逊**：同名随从战吼改用 `wilson-colony-growth`（蚁群协作，效果同 `battlecry-other-insect-growth-once`），避免与蜻蜓同签名。
- **伊万诺夫斯基**：英雄主动改为「随机敌方随从」；同名随从战斗开始技能改用 `ivanovsky-filterable-agent`（滤过因子，效果同 `combatstart-random-enemy-contagion-1`），避免与 plague-of-athens 同签名。
- **净化**：`RemoveKeyword` 不支持层数，新增模板 `combatstart-remove-top-attack-keyword`；`antibiotic` 改为对任意友方随从授予 2 点护甲直到回合结束。
- **`Discover`**：原语已支持可选 `playstyle` 精确过滤；戴芳澜的真菌发现与其余发现技均按玩法筛选。
- **真菌学子类标签**：`dai-fanglan`、`micheli` 的属性表改用中文「真菌学」，英文文案同步补 `Mycology`。

Q001–Q007 仍未关闭，但不影响本轮数据落地。

## 关联文档

- [卡牌规范](../../../../current/product/content/spec/card.md) §2.1「英雄卡」
- [英雄卡索引](../../../../current/product/content/entities/heroes/README.md)
- [具名卡清单](../../../../current/product/content/spec/named-cards.md)
- [v0.2 卡池增量](../../../../requirements/content-v02-card-pool.md)
- [内容素材库存](../../../../content-backlog/inventory.md)

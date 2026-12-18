# 英雄卡索引

本文索引 55 张英雄卡（v0.1 的 32 张与 v0.2 新增的 23 张），一行一张；字段规范与校验规则见[卡牌规范](../../spec/card.md) §2.1。英雄卡位于 `content/entities/heroes/`，只用于开局选英雄，不进商店、牌池、三连与发现。每张英雄卡与 `content/entities/cards/` 中同 id、同名的随从卡共享 `name` 与 `categories`，两卡分属英雄池与随从池；技能各自维护，英雄技能只能为主动或被动，不登记战吼、护盾等自身战场关键词。「玩法」为英雄的全部玩法归属，按固定玩法顺序用「、」分隔；「技能」为英雄引用的技能 id；每张英雄卡另有 40–80 字 `introduction`，正文 `## 简介` 与之一致。

本索引的 55 张英雄都来自具名卡清单 A 档，全部带「科学家」特性：每回合开始时获得一张自身玩法的效果牌，规则见[核心规则](../../../rules/core-rules.md) §4.5。

| 英雄 | 玩法 | 技能 |
| --- | --- | --- |
| [亚伯拉罕·特兰布莱](abraham-trembley.md) | 水螅纲 | trembley-regeneration；trembley-hydra-aura |
| [亚当·斯密](adam-smith.md) | 哺乳纲 | division-of-labor；wealth-of-nations |
| [芭芭拉·麦克林托克](barbara-mcclintock.md) | 植物界 | mcclintock-transposon；mcclintock-genome-aura |
| [贝多芬](beethoven.md) | 哺乳纲 | human-growth-twice；destiny-symphony |
| [戴芳澜](dai-fanglan.md) | 真菌界 | dai-fungus-archive；dai-fungus-taxonomy |
| [达尔文](darwin.md) | 哺乳纲、鸟纲、爬行纲、鱼纲、昆虫纲、头足纲、水螅纲 | aura-biology-plus-1-plus-1；evolution-discovery；natural-selection |
| [达·芬奇](davinci.md) | 哺乳纲、头足纲 | universal-manuscript；universal-genius |
| [德米特里·伊万诺夫斯基](dmitri-ivanovsky.md) | 病毒 | ivanovsky-tmv；combatstart-random-enemy-contagion-1 |
| [爱德华·O·威尔逊](e-o-wilson.md) | 昆虫纲 | wilson-superorganism；wilson-pheromone-aura |
| [爱迪生](edison.md) | 机械 | invention-factory；invention-spark |
| [爱因斯坦](einstein.md) | 哺乳纲、鸟纲 | mass-energy-equivalence；light-speed-strike；time-dilation |
| [恩斯特·迈尔](ernst-mayr.md) | 鸟纲 | mayr-speciation；mayr-isolation-aura |
| [法拉第](faraday.md) | 爬行纲、机械 | faraday-cage；electromagnetic-induction |
| [费迪南德·布卢姆](ferdinand-blum.md) | 哺乳纲、细菌域 | blum-banish；blum-aura |
| [弗莱明](fleming.md) | 病毒 | virus-growth-once；antibiotic-spread |
| [伽利略](galileo.md) | 哺乳纲 | observation；telescope-observation |
| [高斯](gauss.md) | 哺乳纲 | activate-friendly-growth-twice；normal-distribution |
| [爱德华·詹纳](jenner.md) | 细菌域 | jenner-herd-immunity；jenner-vaccination |
| [珍妮弗·马瑟](jennifer-mather.md) | 头足纲 | mather-cognition；mather-camouflage-aura |
| [J. Z. 杨](jz-young.md) | 头足纲 | young-neuroanatomy；young-ganglion-aura |
| [高德纳](knuth.md) | 机械 | efficient-algorithm；algorithm-optimization |
| [拉马克](lamarck.md) | 哺乳纲、鸟纲、爬行纲、鱼纲、昆虫纲、头足纲、水螅纲 | biology-evolve；use-and-disuse |
| [拉瓦锡](lavoisier.md) | 爬行纲 | aura-other-plus-0-plus-1；mass-conservation |
| [安东尼·范·列文虎克](leeuwenhoek.md) | 原生生物界 | leeuwenhoek-microscope；leeuwenhoek-animalcules |
| [利比·海曼](libbie-hyman.md) | 水螅纲 | hyman-invertebrate；hyman-taxonomy-aura |
| [林奈](linnaeus.md) | 哺乳纲、鸟纲、爬行纲、鱼纲、昆虫纲、头足纲、水螅纲 | binomial-nomenclature；taxonomy-order |
| [李时珍](lisshi.md) | 植物界 | materia-medica；herbal-remedy |
| [鲁班](luban.md) | 机械 | mechanism-art；mechanical-trap |
| [鲁迅](luxun.md) | 哺乳纲 | shout；awakening |
| [玛丽亚·西比拉·梅里安](maria-sibylla-merian.md) | 昆虫纲 | merian-metamorphosis；merian-illustration-aura |
| [玛丽·居里](marie-curie.md) | 哺乳纲、机械 | radium；radiation；polonium |
| [孟德尔](mendel.md) | 植物界 | heredity；dominant-trait |
| [皮耶罗·安东尼奥·米凯利](micheli.md) | 真菌界 | micheli-inoculation；micheli-mycelium-aura |
| [摩尔根](morgan.md) | 哺乳纲、鸟纲、爬行纲、鱼纲、昆虫纲、头足纲、水螅纲 | aura-biology-plus-0-plus-1；chromosome-map |
| [墨子](mozi.md) | 哺乳纲 | enemy-random-cannot-attack；universal-love |
| [尼古拉斯·廷伯根](niko-tinbergen.md) | 鸟纲 | tinbergen-instinct；tinbergen-behavior-aura |
| [诺尔-诺依曼](noelle-neumann.md) | 哺乳纲 | noelle-neumann-silence；noelle-neumann-pacify |
| [巴斯德](pasteur.md) | 病毒 | microbiology；antibiotic-aura |
| [彼得·阿特迪](peter-artedi.md) | 鱼纲 | artedi-ichthyology；artedi-fin-aura |
| [屈原](quyuan.md) | 哺乳纲 | shout；lament |
| [罗伯特·胡克](robert-hooke.md) | 真菌界 | hooke-micrographia；hooke-cell-aura |
| [罗伯特·科赫](robert-koch.md) | 细菌域 | koch-postulates；koch-pathogen |
| [卢瑟福](rutherford.md) | 哺乳纲、机械 | combat-random-enemy-damage-3；nuclear-split |
| [莎士比亚](shakespeare.md) | 哺乳纲 | sonnet；copy-script |
| [沈括](shenkuo.md) | 哺乳纲 | observation；dream-pool-essays |
| [司马迁](simaqian.md) | 哺乳纲 | aura-all-plus-0-plus-1；historical-record |
| [史蒂芬孙](stephenson.md) | 机械 | aura-other-mech-plus-1-plus-1；steam-engine |
| [朱棣文](steven-chu.md) | 机械 | chu-laser-cooling；chu-slow |
| [西尔维娅·厄尔](sylvia-earle.md) | 鱼纲 | earle-deep-sea；earle-ocean-aura |
| [特斯拉](tesla.md) | 鸟纲、机械 | alternating-current；wardenclyffe |
| [泰奥弗拉斯托斯](theophrastus.md) | 植物界 | theophrastus-botany；theophrastus-plant-aura |
| [温德尔·斯坦利](wendell-stanley.md) | 病毒 | stanley-crystallization；stanley-protein-aura |
| [莱特兄弟](wright-brothers.md) | 机械 | combat-optimal-attack；first-flight |
| [张仲景](zhangzhongjing.md) | 哺乳纲 | cold-damage-treatise；treatise-fever |
| [郑和](zhenghe.md) | 哺乳纲 | free-refresh；seven-voyages；navigation-master |

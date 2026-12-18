# 产品需求总表

本文登记全部产品需求的状态、实现版本与待定夺数量，并索引每个需求文档；需求规则以需求文档为准，本表不复述正文。

## 分类代码

| 维度 | 代码 | 名称 | 说明 |
| --- | --- | --- | --- |
| 类型 | PLAT | 平台与发行 | 端适配、账号接入、商店与渠道发行 |
| 类型 | CONT | 内容 | 卡池、素材、音效与文案的增补 |
| 类型 | SYS | 玩法与系统 | 对局玩法、对局模式与局外系统 |
| 类型 | SOC | 社交与商业化 | 好友、小队与付费 |
| 类型 | BAL | 平衡与质量 | 平衡目标、模拟与质量复验 |
| 类型 | ENG | 工程能力 | 持久化、容量、压测与稳定性采集 |
| 类型 | DOC | 文档 | 产品文档补全与索引维护 |
| 类型 | OPS | 发行运营 | 演示、渠道活动与宣发 |
| 模块 | CLI | 客户端 | 客户端页面、交互与本地表现 |
| 模块 | SRV | 服务端 | 房间、匹配、账号与线上服务 |
| 模块 | RULE | 规则与平衡 | 规则引擎、对局结算、模拟与平衡参数 |
| 模块 | DATA | 内容数据 | 卡牌、素材、音效、剧情与内容生产工具 |
| 模块 | REL | 发行与商店 | 签名、公证、商店配置与分发产物 |
| 模块 | ACCT | 账号与社交 | 登录、好友、小队与社交关系 |
| 模块 | SHOP | 商业化 | 付费项、定价与外观售卖 |
| 模块 | DOCS | 文档 | `docs/` 下的产品与技术文档及索引 |
| 模块 | OPER | 运营 | 演示、活动、宣发与渠道合作 |

编号格式为 `R-<类型代码>-<模块代码>-<序号>`，序号按建立顺序全局递增、不复用。

## 需求总表

| 编号 | 需求 | 状态 | 实现版本 | 待定夺 | 需求文档 |
| --- | --- | --- | --- | --- | --- |
| `R-PLAT-SRV-001` | prod 服务端上线 | 实施中 | 待定 | 1 项 | [platform-prod-deploy.md](platform-prod-deploy.md) |
| `R-PLAT-CLI-002` | Android 真机验收 | 实施中 | 待定 | 无 | [android-device-acceptance.md](android-device-acceptance.md) |
| `R-PLAT-CLI-003` | Android 的 godotsteam 扩展处理 | 待确认 | 待定 | 1 项 | [android-godotsteam-extension.md](android-godotsteam-extension.md) |
| `R-PLAT-SRV-004` | 生产短信通道 | 待确认 | 待定 | 1 项 | [production-sms-channel.md](production-sms-channel.md) |
| `R-PLAT-REL-005` | Steamworks 后台与商店页 | 待确认 | 待定 | 1 项 | [steamworks-store.md](steamworks-store.md) |
| `R-PLAT-REL-006` | Steam 成就真实同步验收 | 实施中 | 待定 | 无 | [steam-achievement-sync.md](steam-achievement-sync.md) |
| `R-PLAT-REL-007` | Apple 签名与公证 | 待确认 | 待定 | 1 项 | [apple-signing-notarization.md](apple-signing-notarization.md) |
| `R-PLAT-REL-008` | Google Play 发布配置 | 待确认 | 待定 | 无 | [google-play-release.md](google-play-release.md) |
| `R-PLAT-REL-009` | Windows 构建与 Steam depot | 待确认 | 待定 | 1 项 | [windows-build-steam-depot.md](windows-build-steam-depot.md) |
| `R-PLAT-SRV-010` | 上线数据记录与查看 | 实施中 | v0.2 | 1 项 | [launch-telemetry.md](launch-telemetry.md) |
| `R-CONT-DATA-011` | v0.2 卡池增量 | 已确认 | 待定 | 1 项 | [content-v02-card-pool.md](content-v02-card-pool.md) |
| `R-CONT-DATA-012` | v0.3 卡池增量 | 已确认 | 待定 | 1 项 | [content-v03-card-pool.md](content-v03-card-pool.md) |
| `R-CONT-DATA-013` | v0.4 卡池增量 | 已确认 | 待定 | 1 项 | [content-v04-card-pool.md](content-v04-card-pool.md) |
| `R-CONT-DATA-014` | 素材库存 152 张精选卡落地 | 待确认 | 待定 | 1 项 | [content-inventory-152-cards.md](content-inventory-152-cards.md) |
| `R-CONT-DATA-015` | 诺奖一人一卡全量名册 | 待确认 | 待定 | 1 项 | [content-nobel-laureates-cards.md](content-nobel-laureates-cards.md) |
| `R-CONT-DATA-016` | 未采用素材再评估 | 待确认 | 待定 | 1 项 | [content-unused-material-review.md](content-unused-material-review.md) |
| `R-CONT-DATA-017` | 逐卡音效 | 已确认 | 待定 | 1 项 | [content-per-card-sfx.md](content-per-card-sfx.md) |
| `R-CONT-DATA-018` | 内容多语言 | 待确认 | 待定 | 1 项 | [content-multilingual.md](content-multilingual.md) |
| `R-SYS-RULE-019` | 场景默认开启 | 已确认 | 待定 | 无 | [system-scenarios-default-on.md](system-scenarios-default-on.md) |
| `R-SYS-RULE-020` | 大决战模式 | 已确认 | 待定 | 无 | [system-showdown-mode.md](system-showdown-mode.md) |
| `R-SYS-RULE-021` | 英雄坐镇 | 已确认 | 待定 | 无 | [system-hero-in-residence.md](system-hero-in-residence.md) |
| `R-SYS-RULE-022` | 陨落与遗嘱 | 已确认 | 待定 | 无 | [system-fall-and-testament.md](system-fall-and-testament.md) |
| `R-SYS-SRV-023` | 赛季 | 待确认 | v0.3 | 1 项 | [system-season.md](system-season.md) |
| `R-SYS-DATA-024` | 剧情模式第一章 | 已确认 | 待定 | 1 项 | [system-story-chapter-one.md](system-story-chapter-one.md) |
| `R-SYS-DATA-025` | 关卡编辑器与剧情文本 | 待确认 | 待定 | 1 项 | [system-level-editor.md](system-level-editor.md) |
| `R-SYS-SRV-026` | 观战与赛事 | 已确认 | v0.2 | 3 项 | [system-spectating-events.md](system-spectating-events.md) |
| `R-SYS-SRV-027` | 每日种子局与排行榜 | 待确认 | 待定 | 1 项 | [system-daily-seed-leaderboard.md](system-daily-seed-leaderboard.md) |
| `R-SYS-RULE-028` | 单人模式与难度递进 | 待确认 | 待定 | 1 项 | [system-single-player-difficulty.md](system-single-player-difficulty.md) |
| `R-SYS-SRV-029` | 局外解锁与教学局 | 待确认 | 待定 | 1 项 | [system-meta-unlock-tutorial.md](system-meta-unlock-tutorial.md) |
| `R-SYS-RULE-030` | 连续 run | 待确认 | 待定 | 1 项 | [system-continuous-run.md](system-continuous-run.md) |
| `R-SYS-SRV-031` | 违规与消极比赛处理 | 待确认 | 待定 | 1 项 | [system-misconduct-handling.md](system-misconduct-handling.md) |
| `R-SOC-ACCT-032` | 好友榜与好友小队 | 已确认 | 待定 | 1 项 | [social-friends-rank-squad.md](social-friends-rank-squad.md) |
| `R-SOC-SHOP-033` | 商业化 | 待确认 | 待定 | 3 项 | [commercialization.md](commercialization.md) |
| `R-BAL-RULE-036` | 单局 20–30 分钟目标验证 | 已确认 | 待定 | 无 | [balance-match-duration.md](balance-match-duration.md) |
| `R-BAL-RULE-039` | 天梯积分与段位校准 | 待确认 | v0.2 | 1 项 | [balance-ranked-calibration.md](balance-ranked-calibration.md) |
| `R-BAL-SRV-040` | 已修复缺陷的环境复验 | 实施中 | v0.2 | 无 | [balance-fixed-defect-recheck.md](balance-fixed-defect-recheck.md) |
| `R-ENG-SRV-041` | 房间、对局状态、意图日志与遥测持久化 | 待确认 | 待定 | 1 项 | [engineering-state-persistence.md](engineering-state-persistence.md) |
| `R-ENG-SRV-042` | 多副本、多区部署与容量 | 待确认 | 待定 | 1 项 | [engineering-multi-replica-capacity.md](engineering-multi-replica-capacity.md) |
| `R-ENG-SRV-043` | 远端 `wss://` 压测 | 已确认 | 待定 | 无 | [engineering-remote-wss-loadtest.md](engineering-remote-wss-loadtest.md) |
| `R-ENG-CLI-044` | 客户端崩溃率采集 | 已确认 | v0.2 | 无 | [engineering-client-crash-rate.md](engineering-client-crash-rate.md) |
| `R-DOC-DOCS-045` | v0.3 扩展项产品文档 | 已确认 | 待定 | 无 | [docs-v03-product-docs.md](docs-v03-product-docs.md) |
| `R-DOC-DOCS-046` | 第四版版本文档 | 已确认 | 待定 | 无 | [docs-v04-version-docs.md](docs-v04-version-docs.md) |
| `R-DOC-DOCS-047` | 登录页文档 | 已确认 | 待定 | 无 | [docs-login-page.md](docs-login-page.md) |
| `R-OPS-OPER-048` | Demo | 待确认 | 待定 | 1 项 | [ops-demo.md](ops-demo.md) |
| `R-SOC-ACCT-049` | 玩家头像 | 已确认 | v0.1 | 无 | [user-avatar.md](user-avatar.md) |
| `R-OPS-OPER-049` | Steam 新品节 | 待确认 | 待定 | 1 项 | [ops-steam-next-fest.md](ops-steam-next-fest.md) |
| `R-OPS-OPER-050` | 愿望单 | 待确认 | 待定 | 1 项 | [ops-wishlist.md](ops-wishlist.md) |
| `R-OPS-OPER-051` | 宣发账号 | 待确认 | 待定 | 1 项 | [ops-marketing-accounts.md](ops-marketing-accounts.md) |
| `R-OPS-OPER-052` | 家长 / 教育渠道与 Apple Arcade | 待确认 | 待定 | 1 项 | [ops-education-apple-arcade.md](ops-education-apple-arcade.md) |
| `R-SYS-CLI-053` | 建房后进入房间等待页 | 已实现 | v0.2 | 无 | [system-room-create-navigation.md](system-room-create-navigation.md) |
| `R-SOC-ACCT-054` | 账号页入口与展示名改名 | 已实现 | v0.2 | 无 | [account-display-name.md](account-display-name.md) |
| `R-PLAT-REL-055` | TestFlight 内测分发 | 已确认 | v0.2 | 无 | [testflight-distribution.md](testflight-distribution.md) |
| `R-CONT-DATA-056` | 具名卡题材贴合与独特性强化 | 实施中 | v0.1 | 1 项 | [named-card-identity.md](named-card-identity.md) |
| `R-CONT-DATA-057` | 嘲讽缺口补齐与敌方效果牌结算 | 已确认 | v0.1 | 无 | [taunt-mechanics-gaps.md](taunt-mechanics-gaps.md) |
| `R-BAL-RULE-058` | 升时代费用回合递减 | 已实现 | v0.1 | 无 | [era-upgrade-cost-decay.md](era-upgrade-cost-decay.md) |
| `R-BAL-RULE-059` | 升时代不重抽与首次刷新收费 | 已实现 | v0.1 | 无 | [upgrade-no-reroll-paid-first-reroll.md](upgrade-no-reroll-paid-first-reroll.md) |
| `R-SYS-RULE-060` | 科学家回合开始获得效果牌 | 已实现 | v0.1 | 无 | [scientist-turn-start-effect-card.md](scientist-turn-start-effect-card.md) |
| `R-SYS-RULE-061` | 进击机制与随从进击技能 | 已实现 | v0.1 | 无 | [attack-trigger.md](attack-trigger.md) |
| `R-ENG-SRV-062` | AI 训练迁移到单台 NVIDIA DGX Spark | 待确认 | v0.2 | 2 项 | [ai-train-dgx-spark.md](ai-train-dgx-spark.md) |
| `R-SYS-RULE-063` | 招募阶段召唤物参与三连 | 已确认 | v0.1 | 无 | [derivative-triple-merge.md](derivative-triple-merge.md) |
| `R-SYS-RULE-064` | 金币结算顺序与窃取目标 | 已确认 | v0.1 | 无 | [gold-economy-settlement.md](gold-economy-settlement.md) |
| `R-SYS-RULE-065` | 选英雄阶段时长 | 已实现 | v0.2 | 无 | [system-hero-pick-duration.md](system-hero-pick-duration.md) |
| `R-PLAT-CLI-066` | 界面多语言与语言切换 | 已实现 | v0.1 | 无 | [ui-language-switch.md](ui-language-switch.md) |
| `R-SYS-RULE-067` | 战吼目标约束与动态成长 | 已确认 | v0.1 | 无 | [battlecry-and-growth.md](battlecry-and-growth.md) |
| `R-SYS-CLI-068` | 技能指向角标按资源包动效 | 已实现 | v0.1 | 无 | [ui-aim-mark-pack-animation.md](ui-aim-mark-pack-animation.md) |
| `R-SYS-RULE-069` | 商店刷新协同关系策略 | 已确认 | v0.1 | 无 | [system-shop-synergy-strategy.md](system-shop-synergy-strategy.md) |
| `R-SYS-RULE-070` | 瘟疫链式传播 | 待确认 | v0.1 | 无 | [plague-chain.md](plague-chain.md) |
| `R-SYS-RULE-071` | 吸收机制与属性来源明细 | 已实现 | v0.2 | 无 | [absorb-mechanic.md](absorb-mechanic.md) |
| `R-SOC-ACCT-072` | 玩家建议收集 | 已实现 | v0.2 | 无 | [player-suggestions.md](player-suggestions.md) |
| `R-ENG-SRV-073` | AI 训练管理与对局报告增强 | 待确认 | v0.2 | 无 | [ai-train-dashboard.md](ai-train-dashboard.md) |
| `R-ENG-SRV-074` | 文明战旗管理平台 | 已实现 | v0.2 | 无 | [admin-platform.md](admin-platform.md) |
| `R-ENG-SRV-075` | 训练可执行阶段选择 | 已实现 | v0.2 | 无 | [train-stage-selection.md](train-stage-selection.md) |
| `R-BAL-DATA-076` | 卡牌与英雄启用开关 | 已实现 | v0.1 | 无 | [card-hero-enabled.md](card-hero-enabled.md) |
| `R-ENG-SRV-077` | 训练任务执行管理 | 已实现 | v0.2 | 无 | [train-job-manager.md](train-job-manager.md) |
| `R-SOC-ACCT-078` | 手机号密码注册与登录 | 已实现 | v0.2 | 无 | [phone-password-auth.md](phone-password-auth.md) |

## 相关文档

- [版本路线与风险](../version-roadmap.md)
- [版本总览](../versions/README.md)
- [内容素材库](../content-backlog/README.md)
- [销量预测](../sales-forecast.md)
- [决策记录：AI 补位与托管](../decisions/0001-ai-bot-fill-and-no-takeover.md)

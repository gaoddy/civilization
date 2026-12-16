# v0.2

> 状态：开发中

本文是 v0.2 的版本入口，描述版本主题、相对 v0.1 的能力增量与文档导航；不重复已实现的 v0.1 产品基线。

## 主题

在 v0.1 的桌面端与 iOS 房间制对局之上加入自动匹配与天梯，并保留 Android 端适配；服务端上线、发行与商店配置、成就真实验收与卡池增量待定。

## 相对 v0.1 的增量

| 内容 | 范围 |
| --- | --- |
| Android 端适配 | Android 手机与平板横屏适配；缩放、触控、安全区、返回键与键盘规则沿用 iOS；APK 侧载与 Google Play AAB 并存；真机验收与 godotsteam 扩展处理待定，见[Android 端适配](product/ui/android-adaptation.md) |
| 发行渠道与账号 | macOS Steam 国际版构建、Steam 自动登录、手机号绑定、Steam 成就同步与 Steam 好友邀请；契约与适配已实现，见[当前发行渠道与账号](../../current/product/accounts-and-distribution.md) |
| 成就 | 6 个局内成就接入运行时；触发、奖励、Steam 下发与账号级解锁已实现；真实 Steamworks 票据下的验收待定 |
| 自动匹配 | 8 人凑齐即成局，按积分优先选人，积分差不阻止成局；房间局仍不计分 |
| 天梯 | 会战自动匹配局计分，动态积分差、8 段位与全服榜；房间局仍不计分 |
| 吸收机制 | 专属关键词「吸收」与「完全吸收」参数，覆盖战斗死亡、击杀与招募离场；属性来源明细按技能分组；16 张现有卡追加吸收技能，见[需求文档](../../requirements/absorb-mechanic.md) |
| 内部 AI 观战与回放 | 线上 AI 对局观战（macOS 与 iOS）与训练对局回放（仅 macOS，粘贴回放编号打开）；仅内部构建或本地开关可用，不进入正式玩家包，见[需求文档](../../requirements/system-spectating-events.md) |

## 待定项

以下需求的实现版本在[需求总表](../../requirements/README.md)中为「待定」，不计入当前版本：

- 服务端上线 `R-PLAT-SRV-001`、生产短信通道 `R-PLAT-SRV-004`
- Steamworks 后台与商店页 `R-PLAT-REL-005`、Steam 成就真实同步验收 `R-PLAT-REL-006`
- Apple 签名与公证 `R-PLAT-REL-007`、Google Play 发布配置 `R-PLAT-REL-008`
- Android 真机验收 `R-PLAT-CLI-002`、Android 的 godotsteam 扩展处理 `R-PLAT-CLI-003`
- v0.2 卡池增量 `R-CONT-DATA-011`

## 文档导航

- 产品增量：[product/README.md](product/README.md)
- 技术增量：[客户端技术基线](technical/architecture/client-stack.md)、[房间等待区与对局内选英雄](technical/room-waiting-and-hero-pick.md)、[自动匹配与天梯](technical/ranked-matchmaking.md)、[成就运行时](technical/achievements-runtime.md)、[AI 训练管理与对局报告增强](update/2026-12-11-ai-train-dashboard/technical.md)、[文明战旗管理平台](update/2026-12-11-admin-platform/technical.md)、[训练续跑模式](update/2026-12-13-training-resume-mode/technical.md)、[训练产物按阶段复用](update/2026-12-15-train-artifact-reuse/technical.md)、[训练产物按卡表指纹分层](update/2026-12-15-train-catalog-fingerprint/technical.md)、[训练可执行阶段选择](update/2026-12-15-train-stage-selection/technical.md)、[增强规则型势函数](update/2026-12-15-enhanced-shaping/technical.md)、[训练任务执行管理](update/2026-12-17-train-job-manager/technical.md)、[Steam 接入技术现状](../../current/technical/steam-integration.md)、[服务端部署与接入](../../current/technical/deployment/README.md)
- Steam 上线操作：[Steam 上线操作清单](technical/steam-onboarding.md)
- 未确认事项：[open-questions.md](open-questions.md)
- 跨版本路线：[版本路线与风险](../../version-roadmap.md)

## 数据与校验

卡牌与技能实体文档以已实现产品状态（`docs/current/product/content/`）为唯一数据源；6 个成就实体文档随本版本位于 `product/content/achievements/`。两类数据均由 `python3 scripts/validate_docs.py` 校验。

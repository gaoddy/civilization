# 战斗开场与开头动作被服务端开战时刻截断跳过

状态：已修复待验证

## 现象与复现

- 进入战斗阶段时，约七成情况看不到「战斗开始 / VS」开场画面，打斗一上来就从中间开始，开头 1–3 条动作已被落地。
- 现象与网络、设备无关，只取决于服务端下发 `startedAt` 的毫秒分位；毫秒分位越大越容易触发。
- 用例：`startedAt` 取当前时刻前 1 秒时，旧实现首帧就把动作播放进度对到 960ms；取前 10 秒时直接跳到结束态。

## 影响范围

- 客户端战斗演示的起播点与开场画面；不涉及规则结算、动作序列内容与网络协议语义。
- 同根因的旁支：所有 `phaseDeadline` 倒计时都按整秒解析，最多提前 1 秒到点。

## 根因

- 所在层：`client/ui/format.gd` 的 `unix_from_rfc3339`。
- 服务端 `startedAt` 是 `chrono::DateTime<Utc>`，serde 默认 `SecondsFormat::AutoSi`，毫秒非零时输出 `...:00.412Z`。
- 客户端解析时把 `.` 之后全部截掉，只保留整秒；`GameCombatView._start_combat` 用
  `now − 整秒(startedAt)` 当已播时长，实际等于「真实延迟 + 0–999ms 的小数误差」。
- 该值同时决定开场门槛（`elapsed < PACE_MS`，320ms）与 `CombatPlayback.seek()` 的起播点：
  小数误差超过门槛就既不放开场、又把开头动作直接落成结果。
- 缺失的校验：冒烟用例的 `startedAt` 全部用整秒，从未覆盖带毫秒的输入。

## 修复方案

- `client/ui/format.gd`：保留 RFC3339 的小数秒再与整秒相加，倒计时与起播点都不再有截断误差。
- `client/pages/game/game_combat_view.gd` 与 `client/pages/game/combat_playback.gd`：战斗演示不再读取任何服务端时间，装载即从第一帧播放并显示开场（见同批需求记录）。
- 协议移除 `CombatResult.startedAt`；服务端不再记录与下发开战时刻。

## 验证方式

- 失败用例（修复前失败、修复后通过）：
  - `_check_combat_ignores_started_at`：`startedAt` 取 1 秒前，开场可见且首条动作未预应用。
  - `_check_combat_replays_from_start`：重连进入战斗时从第一帧播放，召唤与阵亡都不预先落地。
  - `_check_unix_from_rfc3339_keeps_fraction`：`.412Z` 与 `.123456Z` 的小数秒被保留。
- 回归：`make client-smoke` 全部场景；`cargo test -p room-service --test filter --test game --test reconnect`。
- 既有无关失败（均在 `develop` 上复现）：`ui_smoke_cards` 的 `_check_hero_skill_list`（「无名称技能不应渲染技能名标题」）与 `ui_smoke_side` 的 `_check_minion_ability_badges`（「无主动技能的随从不应有角标」）。

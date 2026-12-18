# 完整对局训练默认没有外部锚点，自博弈策略族共同漂移

状态：已修复待验证

## 现象与复现

- run-20261217-154646 的 `train-games.jsonl` 中 `heuristic_seats` 全为空，7 个对手座位全部来自联盟与自身快照；四个快照评测与训练末段（约第 900–1000 局起）策略族一起退化到只买不出。

## 影响范围

- 八人完整对局训练默认配置；`--heuristic-seats 0` 仍可显式关闭。

## 根因

- 所在层：`server/crates/ai-train/src/train_full_game.rs` 的 `FullGameConfig` 默认值与 `main.rs` CLI 默认值。
- 机制：`heuristic_seats` 默认 0，训练对局里没有任何固定外部锚点，PFSP 联盟只从当前策略与自身快照中选对手，缺少参照时策略族共同向低出牌量漂移。

## 修复方案

- `FullGameConfig::default().heuristic_seats` 与 CLI 缺省值都改为 1，默认至少保留一个启发式对手座位；`make train-full-game` 不传 `HEURISTIC_SEATS` 时也走 1，显式 `HEURISTIC_SEATS=0` 仍可关闭。
- 文档参数表同步改为默认 1。

## 验证方式

- `train_full_game::tests::default_config_keeps_one_heuristic_anchor_seat`。
- `train_full_game::tests::heuristic_seats_are_deterministic_and_exclude_learner`、`heuristic_seats_do_not_consume_league_rng`。
- `make ai-test`。

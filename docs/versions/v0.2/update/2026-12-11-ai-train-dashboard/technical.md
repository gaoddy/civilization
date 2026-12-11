# AI 训练管理与对局报告增强技术方案

状态：已实现

> 路径说明：本方案记录的 `train/hub-server` 与 `train/hub-app` 已在[文明战旗管理平台](../2026-12-11-admin-platform/technical.md)中迁到 `admin/admin-server` 与 `admin/admin-app`；训练接口与行为不变。
关联需求：[R-ENG-SRV-073 AI 训练管理与对局报告增强](../../../../requirements/ai-train-dashboard.md)

## 1. 边界

- 在项目根目录 `train/` 下新增独立 Rust workspace：`train/Cargo.toml`，成员为 `hub-server` 与 `hub-app`。
- 服务端 `train/hub-server`：训练编排、进程管理、数据采集、统计、报告生成与 REST API；支持 macOS 与 Linux，当前与后续训练服务器（Linux）共用同一套代码。
- 进度报告由服务端生成，接口返回结构化报告，同时落盘 `report.md`；客户端不计算统计、不生成报告文件。
- 客户端 `train/hub-app`：Rune 桌面应用，仅 macOS，只负责界面与操作。
- 客户端界面只使用 `/Users/gaoddy/Projects/Rattune/crates/rattune` 的组件与令牌；缺少的组件先在 Rattune 仓库补齐并测试，不在 `hub-app` 内拼控件样式或另建令牌。
- `train/` 现有的 Python 训练包保持原位，与两个 Rust crate 并列；Rust workspace 不影响 uv/ruff/ty/pytest。
- 训练不再经过 `make`、`scripts/ai_chain.sh`、`scripts/ai_chain_launch.sh`。服务端直接启动 `ai-train` 子命令，阶段顺序、跳过与停止由 Rust 控制。
- 新增评测与训练逐局明细采集；新增按英雄名次与冠军阵容的统计。
- 删除 `scripts/ai_chain_report.py`、`scripts/ai_chain_report.html`、三个 `scripts/ai_chain*.sh` 与 `train/report.py`；删除 `make/ai.mk` 的 `ai-all`、`ai-chain*`、`ai-chain-report*`、`ai-run-report*` 目标。
- 保留 `ai-eval`、`ai-curves`、`ai-sweep`、`ai-profile` 等单阶段调试目标；它们不参与管理流程。
- 不改训练算法、验收门槛、权重格式、观测与动作编码。

## 2. 现状与替换关系

| 能力 | 现状 | 目标 |
| --- | --- | --- |
| 全链编排 | `make ai-all` 顺序调用各阶段 | 服务端内置阶段表，直接 spawn `ai-train` |
| 后台投递 | tmux / launchd + shell 脚本 | 服务端常驻，训练子进程独立会话 |
| 状态 | 解析日志 `[stage]` 正则 + 完成标记文件 | 每阶段写 `stages/<key>.json`，日志只作展示 |
| 重启 | 无断点续跑，整链重跑 | 按阶段产物与状态记录跳过已完成阶段 |
| 报告 | Python 生成 HTML/Markdown | 服务端聚合数据，客户端展示与生成 Markdown |
| 对局数据 | 只有聚合指标 | 逐局记录 8 座位英雄、名次与冠军终局阵容 |

`ai-train` 已具备直接驱动 Python 的能力：棋盘估值通过 `bridge::python_interpreter()` 启动 `python -m train.board_value`（`main.rs` 的 `train-board-value`），PPO 更新通过 `train.worker`。行为克隆目前只有 Python 入口，需要新增 Rust 子命令。

## 3. 架构

```text
客户端 train/hub-app (Rune app, macOS)
   │  HTTP + token（本机或训练服务器地址）
   ▼
服务端 train/hub-server (axum, macOS/Linux, 常驻)
├── orchestrator：阶段表 + 产物校验 + 断点续跑
├── process：spawn ai-train / 进程组 / 停止 / 存活探测
├── data：run-meta、stages、metrics、eval-games、train-games
├── stats：英雄名次、冠军阵容（按 mtime/size 缓存）
├── report：结构化报告与 report.md
└── api：本地 REST
        │ spawn
        ▼
ai-train <stage> ──spawn──> python worker (train.*)
```

- 服务端用 `tokio::process::Command` 启动 `ai-train`，子进程置于独立进程组与会话，stdout/stderr 重定向到 `output/logs/<分支>/<run_id>.log`。
- `ai-train` 二进制固定取 `<repo_root>/server/target/release/ai-train`，不跨 checkout：`ai-train` 的默认路径与 Python 解释器按编译期仓库根解析，跨 checkout 会写错目录。缺失时阻止启动并提示构建命令，不由服务端触发构建。
- 服务端二进制为 `<repo_root>/train/target/release/hub-server`，客户端为 `<repo_root>/train/target/release/hub-app`；`train/` 是独立 workspace，构建产物与 `server/target` 分开。
- 启动前检查 `<repo_root>/output/ai-venv/bin/python`；缺失时由服务端执行 `uv sync --project <repo_root>/train --frozen`（`UV_PROJECT_ENVIRONMENT=<repo_root>/output/ai-venv`），失败则阻止启动。`uv` 不在 PATH 时提示安装。
- 训练子进程独立于客户端与服务端：任一端退出后训练继续；服务端重启后从 `run-meta.json` 恢复 PID 监控。
- `repo_root` 可配置，分支取该仓库当前 git 分支，不接受手填；同一分支存在活动 run 时拒绝新启动，同一 RUN_ID 不允许并发。

### 3.1 服务端 crate

```text
train/
  Cargo.toml            # 独立 Rust workspace 根
  hub-server/
    Cargo.toml          # crate `hub-server`
    src/main.rs         # serve / run 子命令
    src/lib.rs
    src/model.rs        # run-meta、stage、对局明细的数据结构
    src/run_dir.rs      # 仓库/分支/run 路径解析与产物校验
    src/stages.rs       # 阶段表与命令拼装
    src/orchestrator.rs # 启动、停止、断点续跑
    src/process.rs      # 进程组、信号、ps 探测
    src/stats.rs        # 英雄与冠军阵容聚合
    src/log_tail.rs     # 日志尾部读取
    src/report.rs       # report.md 生成
    src/api.rs          # axum 路由、认证、错误响应
    tests/
```

- 依赖：`axum` 0.8、`tokio`、`serde`、`serde_json`、`chrono`、`libc`；版本与 `room-service` 手动对齐。
- 不依赖 `ai-train` 库，只通过子进程调用二进制；服务端崩溃不影响训练进程。
- `train/` 是独立 workspace：`train/Cargo.lock` 与 `train/target/` 不复用 `server/`；`[workspace.lints]` 从 `server/Cargo.toml` 复制，`cargo fmt`/`clippy` 在 `train/` 下单独执行。
- `ohmyrust` 审查范围增加 `train/hub-server`；`train/target/` 加入 `.gitignore`。

### 3.2 客户端 crate

```text
train/
  hub-app/
    Cargo.toml        # crate `hub-app`
    src/main.rs       # Rune 入口
    src/lib.rs        # start() 与 app 装配
    src/api.rs        # 服务端 HTTP 客户端
    src/state.rs      # app 状态、轮询、选中 run
    src/view/
      mod.rs
      runs.rs         # run 列表与启动表单
      detail.rs       # 阶段、进程、日志
      report.rs       # 指标、英雄、冠军
      charts.rs       # Rune canvas(Shape) 折线图
    tests/
```

- 依赖：`rune`（git rev 与 `card-viewer` 一致）、`rattune`（绝对路径 `/Users/gaoddy/Projects/Rattune/crates/rattune`）、`serde`、`serde_json`、`reqwest`（blocking）。
- 与 `hub-server` 同属 `train/` workspace，共享 `train/Cargo.lock`；`[patch.crates-io]` 的 Rune rev 固定在 `train/Cargo.toml`。
- `ohmyrust` 审查范围增加 `train/hub-app`。
- Rune rev 必须与 `card-viewer`、Rattune 三方一致；Rattune 仓库 `docs/current/technical/rattune.md` 的「使用方」一节同步补充 `hub-app`，属跨仓库改动。
- 组件约束：`hub-app` 只使用 `rattune` 的组件、布局与令牌；不得直接使用 Rune 控件拼样式、不得在 `hub-app` 内定义颜色/间距/圆角等令牌。`rune` 仅保留 app 入口、`Cx`、状态与基础 `El` 组合能力。
- 缺少的组件（预计包括折线图容器、表格/列表、日志面板、确认对话框）先在 Rattune 仓库新增、补组件测试并通过 `make check`，再在 `hub-app` 中使用；不得先在 `hub-app` 里写临时控件。

### 3.3 部署位置、服务发现与认证

- 服务端监听地址由 `--bind` 配置，缺省 `127.0.0.1:8790`；端口占用时失败并提示，不静默换端口。
- 绑定非回环地址时必须显式提供 `--token`（或配置文件中的 token），否则拒绝启动；回环地址也校验 token，只是本机客户端可自动读取。
- token 首次启动时生成 32 位十六进制并写入 `output/train-hub/token`（权限 `0600`），后续复用。
- 启动后写 `output/train-hub/endpoint.json`：`schema`、`bind`、`port`、`token`、`pid`、`started_at`。该文件只对本机有意义。
- 服务端单实例：`output/train-hub/server.lock` 文件锁；已有实例时新进程直接退出。
- 客户端设置 `server_url` 与 `token`：
  - 本机（地址为 `127.0.0.1`/`localhost`）：未填 token 时读 `endpoint.json`；连接失败且服务端未运行时，可自动拉起 `train/target/release/hub-server serve`（可在设置中关闭）。
  - 远程（训练服务器）：手动填写地址与 token，不读 endpoint、不自动拉起；连接失败只提示检查地址、token 与网络。
- 远程连接只面向受控网络或 SSH 隧道；服务端不提供 TLS 与多用户权限。
- 所有请求带 `Authorization: Bearer <token>`；写操作另校验 `Content-Type: application/json`。

## 4. 数据定义

### 4.1 目录布局

```text
output/ai-runs/<分支>/<run_id>/
  run-meta.json                  # 启动参数与进程标识
  stages/<key>.json              # 每阶段状态与产物校验
  board-value/
    pairs.jsonl
    obs.bin
    board-value.json
    deploy.safetensors
  demos-<n>.bin
  behavior-cloning/
    behavior-cloning.json
    deploy.safetensors
  recruit/
    manifest.json
    eval.json
    deploy.safetensors
    run/
  full-game/
    run/metrics.jsonl
    run/checkpoint.safetensors
    eval.json
    eval-games.jsonl             # 新增：最终评测逐局明细
    train-games.jsonl            # 新增：训练逐局明细
    snapshots/<更新次数>/deploy.safetensors
    snapshots/eval.json
    snapshots/eval-games.jsonl   # 新增：快照评选逐局明细
    best/deploy.safetensors
    deploy.safetensors
  report.md
output/logs/<分支>/<run_id>.log
output/train-hub/endpoint.json   # 仅服务端本机使用
output/train-hub/server.lock     # 服务端单实例锁
output/train-hub/token           # 访问令牌，0600
```

- 路径与现有产物兼容；新增文件不改变已有文件格式。
- `run-meta.json`、`stages/` 与两个明细文件由本次改动引入；旧 run 没有这些文件，只读展示，不支持断点续跑。

### 4.2 `run-meta.json`

由服务端在启动时原子写入（临时文件后重命名）。

```json
{
  "schema": 1,
  "run_id": "s15-2026-12-11",
  "branch": "develop",
  "created_at": "2026-12-11 14:30:00",
  "commit": "67bce3e5",
  "repo_root": "/Users/gaoddy/Projects/Civilization",
  "ai_train_bin": "server/target/release/ai-train",
  "pid": 4242,
  "pgid": 4242,
  "log": "output/logs/develop/s15-2026-12-11.log",
  "restart_count": 0,
  "last_restart_at": null,
  "params": {
    "seed": 0,
    "games": 8000,
    "demo_episodes": 1000,
    "demo_shard_episodes": 250,
    "behavior_cloning_epochs": 20,
    "episodes": 5000,
    "full_game_episodes": 3000,
    "batch_episodes": 8,
    "recruit_eval_seeds": 200,
    "seeds": 2000,
    "anchors": ["heuristic", "weak"],
    "snapshot_eval_seeds": 300,
    "ablate_features": false
  }
}
```

- `params` 是重启的唯一参数来源；客户端启动表单与服务端 `run --config` 都落成同一结构。
- 未知或额外参数不允许写入，避免重启时行为漂移。

### 4.3 `stages/<key>.json`

阶段状态由编排器写入，不依赖日志解析。

```json
{
  "schema": 1,
  "stage": "full-game",
  "status": "done",
  "attempt": 1,
  "started_at": "2026-12-11 15:10:00",
  "ended_at": "2026-12-11 16:40:00",
  "exit_code": 0,
  "artifacts": {
    "ok": true,
    "missing": []
  },
  "note": null
}
```

- `status`：`pending`、`running`、`done`、`failed`、`skipped`、`cancelled`。
- `skipped` 只用于行为克隆门槛判为跳过的分支。
- 阶段开始时写 `running`；退出后写 `done` 或 `failed`；停止写 `cancelled`。
- 产物校验在阶段完成后与读取时各执行一次；校验失败视为未完成。

### 4.4 对局明细 `eval-games.jsonl` / `train-games.jsonl`

每局一行 JSON，追加写入；阶段重跑前清空。主线程串行写，读取端跳过最后一行不完整记录。

通用座位记录：

| 字段 | 类型 | 说明 |
| --- | --- | --- |
| `seat` | `u8` | 座位 0–7 |
| `role` | `string` | `learner`、`anchor`、`heuristic`、`league` |
| `hero_id` | `string?` | 英雄卡 id；选英雄前中断时为 `null` |
| `placement` | `u8?` | 名次 1–8；截断局为 `null` |
| `era` | `u8` | 终局时代 1–7 |
| `hp` | `i32` | 终局生命 |
| `eliminated` | `bool` | 是否已淘汰 |
| `board` | `BoardMinion[]` | 终局棋盘，按位置顺序；空棋盘为空数组 |
| `economy` | `SeatEconomy` | 本座位整局经济与操作摘要 |

`BoardMinion`：

| 字段 | 类型 | 说明 |
| --- | --- | --- |
| `position` | `u8` | 棋盘位置，0 为最左；顺序即阵型 |
| `card_id` | `string` | 随从卡 id |
| `golden` | `bool` | 是否金色 |
| `attack` | `i32` | 当前攻击（`MinionStats.attack.current`） |
| `health` | `i32` | 当前生命（`MinionStats.health.current`） |
| `keywords` | `string[]` | `KeywordSet::names()`，排序后写入，保证可复现 |

`SeatEconomy`：

| 字段 | 类型 | 说明 |
| --- | --- | --- |
| `gold_earned` | `u32` | 各回合 `turn_gold_total` 累计 |
| `gold_spent` | `u32` | 各回合 `gold_spent_this_turn` 累计 |
| `final_gold` | `u8` | 终局剩余金币 |
| `rerolls` | `u16` | `Reroll` 成功次数 |
| `buys` | `u16` | `Buy` 成功次数 |
| `sells` | `u16` | `Sell` 成功次数 |
| `cards_played` | `u16` | `PlayCard` 成功次数 |
| `era_upgrades` | `u8` | `Upgrade` 成功次数 |
| `era_upgrade_turns` | `u8[]` | 每次升时代发生的回合 |
| `hero_power_uses` | `u16` | `HeroPower` 成功次数 |
| `minion_ability_uses` | `u16` | `MinionAbility` 成功次数 |
| `damage_dealt` | `i32` | 终局 `PlayerState.damage_dealt` |

评测明细行：

```json
{
  "schema": 1,
  "source": "eval",
  "run_id": "s15-2026-12-11",
  "checkpoint": "full-game/deploy.safetensors",
  "anchor": "heuristic",
  "seed": 2000001,
  "learner_seat": 0,
  "truncated": false,
  "turn": 18,
  "champion_seat": 3,
  "seats": [
    {
      "seat": 0,
      "role": "learner",
      "hero_id": "adam-smith",
      "placement": 4,
      "era": 7,
      "hp": 0,
      "eliminated": true,
      "board": [
        {"position": 0, "card_id": "abu-bakr", "golden": false, "attack": 12, "health": 20, "keywords": ["reborn", "taunt"]}
      ],
      "economy": {
        "gold_earned": 120,
        "gold_spent": 118,
        "final_gold": 2,
        "rerolls": 31,
        "buys": 42,
        "sells": 5,
        "cards_played": 3,
        "era_upgrades": 6,
        "era_upgrade_turns": [4, 6, 8, 10, 12, 14],
        "hero_power_uses": 3,
        "minion_ability_uses": 7,
        "damage_dealt": 24
      }
    },
    {
      "seat": 1,
      "role": "anchor",
      "hero_id": "charles-darwin",
      "placement": 2,
      "era": 7,
      "hp": 0,
      "eliminated": true,
      "board": [],
      "economy": {"gold_earned": 110, "gold_spent": 104, "final_gold": 6, "rerolls": 20, "buys": 35, "sells": 2, "cards_played": 1, "era_upgrades": 6, "era_upgrade_turns": [4, 6, 8, 10, 12, 14], "hero_power_uses": 0, "minion_ability_uses": 1, "damage_dealt": 18}
    }
  ]
}
```

训练明细行在评测行基础上增加：

| 字段 | 类型 | 说明 |
| --- | --- | --- |
| `source` | `string` | 固定 `train` |
| `episode_index` | `usize` | 训练局序号 |
| `complete` | `bool` | 是否跑完；与 `truncated` 互斥 |
| `heuristic_seats` | `u8[]` | 本局固定启发式座位 |

- 截断局仍写一行：`truncated: true`、`placement: null`、`champion_seat: null`；每座位仍写 `board` 与已累计的 `economy`。
- 冠军座位为 `placement == 1` 的座位号；冠军棋盘取 `seats[champion_seat].board`，不另存副本。
- 棋盘取对局结束时的 `PlayerState.board`，不清空、不排序，保持阵型顺序。
- 多锚点评测每局每个锚点各一行，用 `anchor` 区分；快照评选用 `checkpoint` 区分。
- 明细体积估算：每座位约 7 个随从与 12 个经济字段，3000 局 × 8 座位约 15–30 MB，可接受。

### 4.5 统计口径

英雄名次：

- 按 `(source, hero_id)` 分组；可按 `role` 与 `anchor` 过滤。
- `games`：该英雄参与的有效局数（`placement` 非空）。
- `mean_placement`：参与局的名次均值。
- `win_rate`：名次 1 的局数 / `games`。
- `top4_rate`：名次 ≤ 4 的局数 / `games`。
- `champion_count`：该英雄夺冠的局数。
- `role` 作为筛选维度而非分组键；页面默认同时显示学习者与对手，允许只看学习者。

冠军阵容：

- 取 `seats[champion_seat].board`；分母为有冠军的局数（`champion_seat` 非空）。
- 随从出现率 = 含该随从的冠军局数 / 分母。
- 平均攻击、平均生命按出现次数加权。
- 金色占比 = 金色出现次数 / 出现次数。
- 平均位置按位置序号均值。
- 历史列表按 `seed` 倒序，默认 100 条。

随从统计（全部座位）：

- 只统计未截断局；样本为每局每个座位的终局棋盘。
- `appearances`：该随从出现的座位数。
- `seat_appearance_rate`：`appearances / (有效局数 × 8)`。
- `mean_placement`：含该随从的座位名次均值。
- 平均攻击、平均生命、金色占比与位置均值按出现次数加权。
- 可按 `role` 与数据源过滤；与冠军统计分开展示。

座位经济摘要：

- 按座位展示 `SeatEconomy` 原值，不做跨座位合并。
- 可按角色与数据源计算均值，用于对比学习者与锚点、玩家与启发式。
- 截断局保留已累计值，但不进入均值统计。

名称解析：

- 从 `server/data/current/client-text.json` 读取 `locales[default_locale]["card.<id>.name"]`；缺省 locale 为 `zh-Hans`。
- 缺失名称回退为 id，不阻断报告。

### 4.6 现有产物读取

| 数据 | 来源 |
| --- | --- |
| 棋盘估值 | `board-value/board-value.json` |
| 行为克隆 | `behavior-cloning/behavior-cloning.json` |
| 行为克隆门槛 | `stages/bc-gate.json`（新增） |
| 单座位构筑 | `recruit/eval.json`、`recruit/manifest.json` |
| 完整对局指标 | `full-game/run/metrics.jsonl`、`full-game/manifest.json` |
| 最终评测 | `full-game/eval.json` |
| 快照评选 | `full-game/snapshots/eval.json` |
| 阶段时间线 | `stages/*.json`，不再解析日志 |

`eval.json`、`metrics.jsonl` 等现有格式不变；服务端只读。

## 5. 数据获取

### 5.1 阶段表

| key | 名称 | 执行 | 完成判定 |
| --- | --- | --- | --- |
| `board-pairs` | 棋盘对 | `ai-train board-pairs --out <run>/board-value/pairs.jsonl --games N --seed S` | `pairs.jsonl` 非空且 `obs.bin` 存在 |
| `board-value` | 棋盘估值 | `ai-train train-board-value --pairs ... --out-dir <run>/board-value --seed S` | `board-value.json` 与 `deploy.safetensors` 存在 |
| `teacher-demos` | 教师演示 | 循环 `ai-train teacher-demos --out <run>/demos-<n>.bin --episodes <片> --episode-offset <偏移>` | 分片数等于 `ceil(演示局数 / 分片局数)` 且均非空 |
| `behavior-cloning` | 行为克隆 | 新增 `ai-train train-behavior-cloning --demos <run>/demos-*.bin --init <run>/board-value/deploy.safetensors --out <run>/behavior-cloning --epochs N --seed S [--max-demos-mb M]`，内部 spawn `python -m train.behavior_cloning` | `behavior-cloning.json` 与 `deploy.safetensors` 存在 |
| `bc-gate` | 行为克隆门槛 | 编排器读 `behavior-cloning.json` 判定 | `stages/bc-gate.json` 非空 |
| `recruit` | 单座位构筑 | `ai-train train-recruit --out-dir <run>/recruit ...` | `recruit/eval.json` 与 `deploy.safetensors` 存在 |
| `full-game` | 八人完整对局 | `ai-train train-full-game --out-dir <run>/full-game ...` | `deploy.safetensors`、`manifest.json` 与 `run/metrics.jsonl` 存在 |
| `eval` | 最终评测 | `ai-train eval --dir <run>/full-game --seeds N --anchor ...` | `full-game/eval.json` 存在 |
| `snapshot-eval` | 快照评选 | `ai-train eval --dir <run>/full-game/snapshots --seeds N --anchor heuristic --copy-best-to <run>/full-game/best/deploy.safetensors` | `snapshots/eval.json` 与 `best/deploy.safetensors` 存在 |
| `report` | 报告 | 服务端生成 `report.md` | 文件存在 |

- 教师演示的分片循环从 make 迁入编排器，不再调用 shell。
- `behavior-cloning` 子命令的参数与现有 Python 入口一致：`--demos`、`--init`、`--out`、`--epochs`、`--seed`、`--max-demos-mb`。
- `bc-gate` 口径与现状一致：`validation_kind_accuracy ≥ 0.70` 或 `validation_top1_accuracy ≥ 3 × validation_random_baseline` 时使用行为克隆权重，否则使用棋盘估值权重；选择写入 `stages/bc-gate.json`，供重启复用。
- 所有阶段显式传绝对路径，与 `run-meta.json` 一致。
- 启动前置检查：仓库根存在 `server/`、`ai-train` 二进制存在、`output/ai-venv/bin/python` 可用、`uv` 可执行；任一项不满足时不启动，返回可操作提示。

### 5.2 断点续跑

1. 读取 `run-meta.json` 与全部 `stages/*.json`。
2. 按阶段表顺序找到第一个「状态不是 `done` 或产物校验失败」的阶段。
3. 从该阶段起把所有阶段状态重置为 `pending`，删除该阶段起各阶段自己的运行目录（`run/`）与明细文件。
4. 顺序执行剩余阶段；每阶段完成写 `done`，失败写 `failed` 并停止。
5. 全部阶段 `done` 时不启动进程，返回「无需重启」。
6. `run-meta.json` 递增 `restart_count` 并更新 `last_restart_at`。

- 阶段内部不续训；中断在阶段内部时该阶段从头重跑。
- 完整对局重跑会清空 `full-game/run/` 与其 `train-games.jsonl`，避免 Trainer 拒绝已有检查点。
- 统一整阶段重跑，不启用 `--resume`。

### 5.3 明细采集插入点

评测：

- `eval_full.rs` 的 `eval_game` 在返回前读取 `env.state()`，生成 `GameDetail`：8 个座位的 `board` 与 `economy`、冠军座位、终局回合。
- 循环内每次 `env.step` 成功后按当前座位累计操作计数；回合切换时累加上一回合的 `turn_gold_total` 与 `gold_spent_this_turn`，对局结束时补记最后一回合。
- `GameOutcome` 增加 `detail: Option<GameDetail>`；测试构造点补 `detail: None`。
- `EvalConfig` 增加 `detail_out: Option<PathBuf>`；`eval_full_with_progress` 收集结果后按种子顺序写 JSONL。
- CLI `eval` 增加 `--detail-out <路径>`；服务端在最终评测与快照评选时传入。

训练：

- `run_full_game_episode_planned` 内按座位累计操作与回合经济，返回 `Vec<SeatEconomy>`；`SampleWorker::run` 在返回后读取 `full_game_env.state()` 补齐每座位 `board`。
- `EpisodeOutcome` 增加 `details: Option<GameDetail>`；主线程收到结果后写 `full-game/train-games.jsonl`。
- `FullGameConfig` 增加 `detail_out: Option<PathBuf>`；只在 `train` feature 下可用。

操作计数映射（`ai_core::Action`，只计 `env.step` 成功）：

| 动作 | 字段 |
| --- | --- |
| `Buy` | `buys` |
| `Sell` | `sells` |
| `Reroll` | `rerolls` |
| `Upgrade` | `era_upgrades`，并记录当前回合到 `era_upgrade_turns` |
| `PlayCard` | `cards_played` |
| `HeroPower` | `hero_power_uses` |
| `MinionAbility` | `minion_ability_uses` |

写入约束：

- 明细是追加写；阶段开始前由编排器清空。
- 主线程串行写，不进入采样热路径；每批结束 flush。
- 读取端跳过解析失败的最后一行；中间坏行计入 `skipped_lines` 并在页面提示。

### 5.4 进程与日志

- 启动：`tokio::process::Command` 设置独立进程组（`process_group(0)`）与会话（`setsid`），stdout/stderr 追加写日志。
- 监控：用 `ps -o pid,pgid,%cpu,rss,etime,command -p <pid>` 与 `kill(pid, 0)` 探测存活；训练进程树按同一进程组统计。
- 停止：向 `-pgid` 发 `SIGTERM`；10 秒后仍未退出发 `SIGKILL`；阶段状态写 `cancelled`。
- 日志：`output/logs/<分支>/<run_id>.log`，API 读取尾部 500 行；日志不参与状态判定。旧 run 回退读 `ai-all-<run_id>.log`。
- 服务端重启后按 `run-meta.json` 的 `pid`/`pgid` 恢复监控；进程不在且阶段为 `running` 时标记 `failed`。

## 6. 服务端 API

监听 `--bind` 指定的地址（缺省 `127.0.0.1:8790`）；所有请求校验 Bearer token，写操作拒绝缺失或错误的 `Content-Type`。

| 方法与路径 | 说明 |
| --- | --- |
| `GET /api/health` | 服务端健康与版本 |
| `GET /api/runs?branch=` | run 列表：id、状态、阶段、开始时间、进度 |
| `GET /api/runs/{id}` | run 概览：meta、阶段、指标、进程状态 |
| `GET /api/runs/{id}/report` | 服务端生成的完整报告：概览、阶段、指标、英雄名次、冠军统计与阵容历史 |
| `GET /api/runs/{id}/log?tail=500` | 日志尾部 |
| `GET /api/runs/{id}/games?source=eval\|train&offset=&limit=` | 对局明细分页 |
| `GET /api/runs/{id}/heroes?source=eval\|train&role=` | 英雄名次统计 |
| `GET /api/runs/{id}/champions?source=eval\|train&limit=100` | 冠军阵容历史 |
| `GET /api/runs/{id}/champion-stats?source=eval\|train` | 冠军随从统计 |
| `GET /api/runs/{id}/card-stats?source=eval\|train&role=` | 全部座位棋盘的随从统计 |
| `GET /api/runs/{id}/economy?source=eval\|train&role=&offset=&limit=` | 座位经济与操作摘要 |
| `POST /api/runs` | 启动训练，body 为 `run-meta.params` 加 `run_id` |
| `POST /api/runs/{id}/stop` | 停止 |
| `POST /api/runs/{id}/resume` | 断点续跑 |
| `POST /api/runs/{id}/report` | 重新生成报告与 `report.md` |

错误响应统一为 `{"error":"<code>","message":"<可读文本>"}`；常见 code：`unauthorized`、`not_found`、`already_running`、`not_running`、`invalid_params`、`spawn_failed`。

## 7. 客户端界面

- 界面只组合 Rattune 的令牌、布局、控件与反馈组件；`hub-app` 不出现直接拼样式的控件链。
- 设置页：服务器地址（缺省 `http://127.0.0.1:8790`）、token、是否允许本机自动拉起；状态区显示当前连接地址与连通性。
- 主窗口分区：
  1. run 列表：分支、RUN_ID、状态、当前阶段、进度，支持切换与刷新。
  2. 启动表单：RUN_ID（可自动生成）、种子、各阶段局数、锚点、消融开关；分支来自服务端当前仓库。
  3. run 详情：进程与 PID、CPU/内存、阶段时间线、指标卡、日志尾部、停止/重启按钮。
  4. 报告：训练曲线、英雄名次表、随从统计、冠军阵容历史、座位经济摘要。
- 报告数据全部来自 `GET /api/runs/{id}/report`；客户端不做名次、出现率等聚合，只做布局与图表绘制。
- 刷新：客户端每 2 秒调用概览与日志接口；训练结束后停止高频刷新。
- 折线图、网格与坐标轴封装为 Rattune 组件（内部使用 Rune `canvas(Shape)`），`hub-app` 只传入序列与尺寸，不直接调用 `canvas`。
- 写操作成功后重新拉取状态；失败时展示服务端错误文本，不做乐观更新。
- 界面文字使用中文；只实现深色主题，与客户端游戏一致。

## 8. 迁移

| 删除项 | 替代 |
| --- | --- |
| `scripts/ai_chain_report.py`、`ai_chain_report.html` | 服务端报告接口与 `report.md`；客户端只展示 |
| `scripts/ai_chain.sh`、`ai_chain_launch.sh`、`ai_chain_status.sh` | 服务端编排与进程管理 |
| `train/report.py` | 服务端报告生成 |
| `make ai-all`、`ai-chain*`、`ai-chain-report*`、`ai-run-report*` | `hub-server` + `hub-app` |

- 单阶段 make 目标保留，用于人工调试与既有检查；文档同步更新为「训练全链由 `hub-server` 启动」。
- 旧 run 只读展示：无 `run-meta.json` 时禁止启动、停止与重启；明细缺失时报告显示「无数据」。
- `AGENTS.md`、`docs/current/technical/ai-bot-training.md`、`make/ai.mk` 注释同步更新。
- 跨仓库：Rattune 新增训练管理所需组件（折线图、表格/列表、日志面板、确认对话框等）并补组件测试；其 `docs/current/technical/rattune.md` 使用方补充 `hub-app`。
- `train/` 新增 `Cargo.toml`、`hub-server/`、`hub-app/` 与 `train/target/` 忽略规则；`AGENTS.md` 的「训练栈」与「组件系统」条目同步补充。

## 9. 测试与验收

服务端单元测试：

- 阶段完成判定：缺文件、空文件、分片数不足。
- 断点续跑选择：从第一个非 `done` 阶段开始，后续阶段全部重跑。
- 统计聚合：名次均值、第一名率、前四率、随从出现率、金色占比与座位经济均值。
- 明细序列化与截断局处理。
- 报告生成：同一份明细生成结构化报告与 `report.md`，字段与统计口径一致。
- 进程停止：进程组信号与 10 秒升级。

服务端集成测试：

- `axum::Router` 的 `oneshot` 覆盖认证、状态码与错误码。
- 用可控的测试用 `ai-train` 替身进程验证启动、日志重定向、停止与状态写入；替身是测试二进制，不写 shell 脚本。

客户端测试：

- 用构造的 `State` 构建各页面 `El`，覆盖空列表、运行中、完成、失败与无明细。
- 组件本身的测试在 Rattune 仓库，随 `make check` 执行；`hub-app` 只测试组合与数据绑定，不重复样式测试。
- 图表几何：给定序列计算点位与坐标轴范围，不依赖窗口。
- HTTP 客户端：用本地 mock 服务验证本机与远程两种地址、token、错误文本与超时。

手工验收：

- 真实启动一个 run，观察状态、阶段、日志与进度更新。
- 本机地址开箱连接；把客户端地址改为训练服务器（或本机非回环地址 + token）后，能连接并完成同一组操作。
- 关闭客户端与服务端各一次，确认训练继续、重启后恢复监控。
- 停止与重启各一次，核对阶段跳过与产物时间戳。
- 用评测与训练明细核对英雄统计与冠军阵容数量、位置顺序。

## 10. 风险

| 风险 | 处理 |
| --- | --- |
| 服务端或客户端退出后训练失去监控 | 训练独立会话继续；重启任一端后按 PID 恢复 |
| 本机端口与 token 管理 | 端口文件 + 文件锁 + 回环监听；token 随机生成 |
| 部署到训练服务器后的网络暴露 | 默认回环；非回环必须显式 token，只用于受控网络或 SSH 隧道 |
| 服务端跨 macOS/Linux | 只用两边都有的 `ps`、进程组与信号接口；CI 覆盖 Linux 编译 |
| Rune 图表能力有限 | 先做静态折线与轴，缩放与悬停不纳入本需求 |
| 进程组与 macOS 信号语义差异 | 停止逻辑单测覆盖；超时升级 `SIGKILL` |
| 明细写入影响训练吞吐 | 主线程批量写，不在采样热路径 |
| 旧 run 无明细 | 只读展示并提示「无数据」，不回填 |
| 阶段重跑覆盖产物 | 只清理该阶段运行目录与明细，保留其他阶段产物 |
| `train/` 独立 workspace 的依赖与 `server/` 漂移 | 固定 `train/Cargo.lock`，axum/tokio 版本人工对齐并在评审时核对 |
| Rattune 组件缺口阻塞客户端 | 先补组件并通过其 `make check`，再开发页面；不为赶进度在 `hub-app` 内临时自拼 |

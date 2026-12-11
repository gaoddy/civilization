.PHONY: ai-test ai-check ai-python-setup ai-python-check ai-board-pairs ai-relations ai-teacher-demos train-board-value train-recruit train-full-game ai-profile ai-no-ablate ai-sweep ai-curves ai-eval ai-value-diagnostic ai-bench train-behavior-cloning ai-report ai-all room-review ai-chain ai-chain-launch ai-chain-launch-stop ai-chain-status ai-chain-report ai-chain-report-serve ai-run-report ai-run-report-serve

# Python/MLX 训练栈的独立环境，放在 gitignore 的 output/ 缓存目录；
# 路径用绝对路径，避免 target 的执行目录影响到 venv 落点。
AI_VENV := $(CURDIR)/output/ai-venv
AI_UV := UV_PROJECT_ENVIRONMENT=$(AI_VENV) uv

# 训练产物根目录；targets 在 server/ 下执行，因此按仓库根相对路径写。
AI_MODELS ?= ../output/models

# 一次重训的全部产物目录：board-value/behavior-cloning/recruit/full-game 与 report.md 落在同一个 run 下。
# 用绝对路径，避免 Rust 目标 `cd server` 后把缺省路径落到 output/models。
# `:=` 立即展开，保证同一次 make 内各阶段引用的是同一个目录。
AI_RUN := $(CURDIR)/output/ai-runs/$(OUTPUT_LOG_BRANCH)/$(or $(RUN_ID),$(shell date +%Y%m%d-%H%M%S))

# `$(or ...)` 无法表达带逗号的缺省值，锚点默认单独给。
# 独立的 `make ai-eval` 保持改前行为（不传 `--anchor`，由 Rust 只跑启发式）；
# 只有 `ai-all` 通过 `AI_ALL_ANCHOR` 注入多锚点。
comma := ,
ANCHOR ?=
AI_ALL_ANCHOR ?= heuristic,weak

# 各阶段共用的随机种子。
SEED ?= 0

# 训练编排全在 `train` feature 后，默认 workspace 测试不会编译它们，必须显式开启。
# 参数更新由 Python/MLX worker 承担，Rust 侧不再有设备或精度开关。
AI_FEATURES ?= train
AI_TEST_FEATURES ?= ai-train/train

# 训练编排会启动 Python worker；所有训练与训练测试都先确保环境就绪。
ai-test: ai-python-setup
	cd server && cargo test -p ai-core -p ai-model -p ai-train --features $(AI_TEST_FEATURES)

# 与 `make lint` 同一口径（格式 + clippy 全目标 + 警告即错误），feature 同样要显式开启。
ai-check:
	cd server && cargo fmt --check && cargo clippy -p ai-train --features $(AI_FEATURES) --all-targets -- -D warnings

# Python 训练环境：按 train/uv.lock 固定安装到 output/ai-venv（--frozen 不允许改锁）。
ai-python-setup:
	$(AI_UV) sync --project train --frozen

# Python 训练栈静态检查与单测：ruff / ty / pytest 共用同一个 venv。
ai-python-check:
	$(AI_UV) run --locked --project train ruff check train
	$(AI_UV) run --locked --project train ty check --project train train
	$(AI_UV) run --locked --project train pytest -q train/tests

# 商店协同关系表：用当前卡表跑启发式自博弈统计卡牌-卡牌、卡牌-英雄共现。
# 产物随卡表提交；卡表变化后重跑，并确保 --seed 与 --games 不变时结果可复现。
RELATION_GAMES ?= 5000
ai-relations:
	cd server && cargo run --release -p ai-train -- relations --out data/current/relations.json --games $(RELATION_GAMES) --seed $(SEED)

# 棋盘对：train-board-value 只读不生成，重训前先跑这一步。
ai-board-pairs:
	cd server && cargo run --release -p ai-train --features $(AI_FEATURES) -- board-pairs --out $(AI_MODELS)/board-value/pairs.jsonl --seed $(SEED) --games $(or $(GAMES),8000)$(if $(ABLATE_FEATURES), --ablate-features $(ABLATE_FEATURES))

# 单片解压载荷上限 8 GiB（约 520 局），默认 250 局一片；1000 局生成 4 片。
# 演示文件写 demos-<序号>.bin，行为克隆读取全部分片。
DEMO_SHARD_EPISODES ?= 250

# R9 教师演示：启发式 bot 出整局，供 `python -m train.behavior_cloning` 行为克隆。
ai-teacher-demos:
	@cd server && set -e; \
	total=$(or $(EPISODES),1000); shard=$(or $(DEMO_SHARD_EPISODES),250); \
	if [ "$$total" -le 0 ] || [ "$$shard" -le 0 ]; then \
		echo "EPISODES 与 DEMO_SHARD_EPISODES 必须为正" >&2; exit 2; \
	fi; \
	rm -f $(AI_MODELS)/demos-*.bin; \
	offset=0; index=0; \
	while [ "$$offset" -lt "$$total" ]; do \
		count=$$shard; remain=$$((total - offset)); \
		if [ "$$count" -gt "$$remain" ]; then count=$$remain; fi; \
		cargo run --release -p ai-train --features $(AI_FEATURES) -- teacher-demos --out $(AI_MODELS)/demos-$$index.bin --episodes $$count --episode-offset $$offset --seed $(SEED)$(if $(ABLATE_FEATURES), --ablate-features $(ABLATE_FEATURES)); \
		offset=$$((offset + count)); index=$$((index + 1)); \
	done; \
	echo "教师演示完成：$$index 个分片、共 $$total 局，写入 $(AI_MODELS)/demos-*.bin"

# 棋盘对的输入路径；Rust 缺省固定为 `output/models/board-value/pairs.jsonl`，
# 与 `--out-dir` 无关，因此每次显式传，避免 `AI_MODELS` 换目录后读到旧数据。
PAIRS ?= $(AI_MODELS)/board-value/pairs.jsonl

train-board-value: ai-python-setup
	cd server && cargo run --release -p ai-train --features $(AI_FEATURES) -- train-board-value --pairs $(PAIRS) --out-dir $(AI_MODELS)/board-value --seed $(SEED)

# RECRUIT/FULL-GAME 的默认运行目录（`<out-dir>/run`）里已有检查点时，Trainer 会拒绝重跑。
# 卡口放在 make 层，执行 cargo 前就给可操作提示：`RESUME=1` 续训，
# `CLEAN=1` 先删本次运行目录再重跑。Rust 的 Trainer 错误语义保持不变。
# 运行目录只含批次缓冲、权重、检查点与 metrics，删它不会动 deploy/manifest。
train-recruit: ai-python-setup
	@cd server && \
	if [ -n "$(RESUME)" ] && [ -n "$(CLEAN)" ]; then \
		echo "RESUME=1 与 CLEAN=1 不能同时使用：CLEAN 会先删掉待续训的 run/ 目录" >&2; \
		exit 2; \
	fi; \
	if [ -z "$(RESUME)" ] && [ -z "$(CLEAN)" ]; then \
		checkpoint=$(AI_MODELS)/recruit/run/checkpoint.safetensors; \
		if [ -f "$$checkpoint" ]; then \
			echo "$${checkpoint#../} 已存在：make train-recruit RESUME=1 续训，或 CLEAN=1 重跑" >&2; \
			exit 2; \
		fi; \
	fi; \
	if [ -n "$(CLEAN)" ]; then \
		rm -rf "$(AI_MODELS)/recruit/run"; \
	fi
	cd server && cargo run --release -p ai-train --features $(AI_FEATURES) -- train-recruit --out-dir $(AI_MODELS)/recruit --seed $(SEED) --episodes $(or $(EPISODES),5000) --batch-episodes $(or $(BATCH_EPISODES),8) --eval-seeds $(or $(RECRUIT_EVAL_SEEDS),200) $(if $(PAIRS),--pairs $(PAIRS),) $(if $(RECRUIT_INIT),--board-value $(RECRUIT_INIT),) $(if $(SAMPLE_THREADS),--sample-threads $(SAMPLE_THREADS),) $(if $(RESUME),--resume,)$(if $(ABLATE_FEATURES), --ablate-features $(ABLATE_FEATURES))

train-full-game: ai-python-setup
	@cd server && \
	if [ -n "$(RESUME)" ] && [ -n "$(CLEAN)" ]; then \
		echo "RESUME=1 与 CLEAN=1 不能同时使用：CLEAN 会先删掉待续训的 run/ 目录" >&2; \
		exit 2; \
	fi; \
	if [ -z "$(RESUME)" ] && [ -z "$(CLEAN)" ]; then \
		checkpoint=$(AI_MODELS)/full-game/run/checkpoint.safetensors; \
		if [ -f "$$checkpoint" ]; then \
			echo "$${checkpoint#../} 已存在：make train-full-game RESUME=1 续训，或 CLEAN=1 重跑" >&2; \
			exit 2; \
		fi; \
	fi; \
	if [ -n "$(CLEAN)" ]; then \
		rm -rf "$(AI_MODELS)/full-game/run"; \
	fi
	cd server && cargo run --release -p ai-train --features $(AI_FEATURES) -- train-full-game --out-dir $(AI_MODELS)/full-game --seed $(SEED) --episodes $(or $(EPISODES),3000) --batch-episodes $(or $(BATCH_EPISODES),8) $(if $(PAIRS),--pairs $(PAIRS),) $(if $(BOARD_VALUE),--board-value $(BOARD_VALUE),) $(if $(RECRUIT),--recruit $(RECRUIT),) $(if $(SAMPLE_THREADS),--sample-threads $(SAMPLE_THREADS),) --objective $(or $(OBJECTIVE),ppo) $(if $(MAX_REARRANGE),--max-rearrange $(MAX_REARRANGE),) $(if $(HEURISTIC_SEATS),--heuristic-seats $(HEURISTIC_SEATS),) --shaping $(or $(SHAPING),rule) $(if $(RESUME),--resume,)$(if $(ABLATE_FEATURES), --ablate-features $(ABLATE_FEATURES))

# R28 分段计时：固定 20 次更新，不写模型；输出目录是缓存，每次先清掉。
# 默认每轮 2 局：profile 只关心逐决策分段成本，20 轮已有约 2 万条决策样本，
# 用正式训练的 batch 8 会把一次 profile 拖到半小时以上。
AI_PROFILE_BATCH ?= 2
AI_PROFILE_OUT := $(CURDIR)/output/ai-profile
AI_PROFILE_LOG := $(CURDIR)/$(OUTPUT_LOG_DIR)/ai_profile.log

# profile 不含消融路径；ABLATE_FEATURES 非空时在起 Python 环境前直接失败。
ai-no-ablate:
	@test -z "$(ABLATE_FEATURES)" || { echo "ai-profile 不支持特征消融（ABLATE_FEATURES=$(ABLATE_FEATURES)）" >&2; exit 2; }

ai-profile: ai-no-ablate ai-python-setup
	@rm -rf $(AI_PROFILE_OUT)
	@mkdir -p $(dir $(AI_PROFILE_LOG))
	@rm -f $(AI_PROFILE_LOG)
	cd server && cargo run --release -p ai-train --features $(AI_FEATURES) -- profile --updates 20 --batch-episodes $(AI_PROFILE_BATCH) --out-dir $(AI_PROFILE_OUT) --log $(AI_PROFILE_LOG) --pairs $(CURDIR)/output/models/board-value/pairs.jsonl --board-value $(CURDIR)/output/models/board-value --recruit $(CURDIR)/output/models/recruit --seed $(SEED) $(if $(SAMPLE_THREADS),--sample-threads $(SAMPLE_THREADS),)

# R24/R25 扫参：串行跑 train/configs/*.toml，结果与汇总都按分支落盘。
# `EPISODES=<N>` 只用于冒烟，会覆盖配置里的 episodes；默认尊重配置文件。
# 消融对照配置只在显式 `SWEEP=<配置路径列表>` 时参与，避免默认扫参混入不同口径。
AI_SWEEP_CONFIGS := $(filter-out %-ablate-on.toml %-ablate-off.toml,$(wildcard $(CURDIR)/train/configs/*.toml))
SWEEP_CONFIGS := $(if $(SWEEP),$(SWEEP),$(AI_SWEEP_CONFIGS))
ai-sweep: ai-python-setup
	@set -e; \
	root=$(CURDIR)/output/ai-runs/$(OUTPUT_LOG_BRANCH); \
	sweep=$$root/sweep-$$(date +%Y%m%d-%H%M%S); \
	mkdir -p $$sweep; \
	summary=$$sweep/summary.tsv; \
	printf 'config\tepisodes\tseed\tmean_placement\tmean_return\tlast_entropy\tlast_grad_norm\tlast_truncation_rate\tmetrics\n' > $$summary; \
	for config in $(SWEEP_CONFIGS); do \
		name=$$(basename $$config .toml); \
		out=$$sweep/$$name; \
		echo "== sweep $$name =="; \
		(cd server && cargo run --release -p ai-train --features $(AI_FEATURES) -- train-full-game --config $$config --out-dir $$out $(if $(EPISODES),--episodes $(EPISODES),) $(if $(SWEEP_SEED),--seed $(SWEEP_SEED),)); \
		PYTHONPATH=$(CURDIR) $(AI_UV) run --locked --project train python -m train.metrics summary --run-dir $$out --config $$name >> $$summary; \
	done; \
	echo "sweep 汇总：$$summary"

# R25 曲线：RUN 可以传 run-id、metrics.jsonl 或运行目录；文件名按 run-id 生成。
AI_CURVES_DIR := $(CURDIR)/output/ai-curves/$(OUTPUT_LOG_BRANCH)
ai-curves: ai-python-setup
	@test -n "$(RUN)" || (echo "用法：make ai-curves RUN=<run-id|metrics.jsonl|运行目录>" >&2; exit 2)
	@mkdir -p $(AI_CURVES_DIR)
	PYTHONPATH=$(CURDIR) $(AI_UV) run --locked --project train python -m train.metrics curves --metrics "$(RUN)" --out-dir $(AI_CURVES_DIR) --branch $(OUTPUT_LOG_BRANCH)

# 逗号分隔的锚点列表（如 `heuristic,weak`）→ 多次 `--anchor`；留空时由 Rust 默认。
AI_ANCHOR_FLAGS := $(foreach anchor,$(subst $(comma), ,$(ANCHOR)),--anchor $(anchor))
ai-eval:
	cd server && cargo run --release -p ai-train --features $(AI_FEATURES) -- eval --seeds $(or $(SEEDS),2000) $(if $(RUN),--run $(RUN),) $(if $(DIR),--dir $(DIR),) $(if $(DECODE),--decode $(DECODE),) $(if $(TOP_K),--top-k $(TOP_K),) $(if $(SIMS),--sims $(SIMS),) $(if $(END_TURN_PENALTY),--end-turn-penalty $(END_TURN_PENALTY),) $(if $(COPY_BEST),--copy-best-to $(COPY_BEST),) $(AI_ANCHOR_FLAGS)$(if $(ABLATE_FEATURES), --ablate-features $(ABLATE_FEATURES))

# 价值头诊断：固定种子与锚点跑贪心对局，记录学习者每步 V(s)，输出尺度/排序结论。
# 只做诊断，不参与验收门槛；报告默认写 output/value-diagnostic.json。
ai-value-diagnostic:
	cd server && cargo run --release -p ai-train --features $(AI_FEATURES) -- value-diagnostic --dir $(or $(DIR),$(CURDIR)/output/models/full-game) --out $(or $(OUT),$(CURDIR)/output/value-diagnostic.json) --seeds $(or $(SEEDS),200) $(AI_ANCHOR_FLAGS)$(if $(THREADS),--threads $(THREADS),)$(if $(ABLATE_FEATURES), --ablate-features $(ABLATE_FEATURES))

# 房间服务复核：在 `GameTask` 真实驱动路径上复测八人完整对局权重。
# 口径与 `ai-eval` 对齐（1 学习者 + 7 启发式锚点、学习者座位轮换、贪心解码）；
# 报告写 output/logs/<分支>/room_review.json。权重目录默认服务缺省 BOT_MODEL_DIR。
# `ANCHORS=offline` 把锚点限制成 `ai-eval` 的候选口径（意图不在候选内即结束回合），
# 用于与 `ai-eval` 基线逐项对比；默认 `full`，锚点按线上真实强度下棋。
# `DECODE=rerank|puct` 让学习者走搜索解码（参数 `TOP_K` / `SIMS` / `END_TURN_PENALTY`），
# 默认 `off` 即历史基线的贪心解码；用于量化房间服务实际解码配置的强度与延迟。
ROOM_REVIEW_LOG := $(CURDIR)/$(OUTPUT_LOG_DIR)/room_review.json

room-review:
	@mkdir -p $(dir $(ROOM_REVIEW_LOG))
	cd server && BOT_MODEL_DIR=$(or $(MODEL_DIR),$(CURDIR)/output/models/full-game) \
		REVIEW_SEEDS=$(or $(SEEDS),200) REVIEW_SEED_BASE=$(or $(SEED_BASE),1000000) \
		REVIEW_THREADS=$(or $(THREADS),0) REVIEW_ANCHORS=$(or $(ANCHORS),full) \
		REVIEW_SEARCH=$(or $(DECODE),off) REVIEW_TOP_K=$(or $(TOP_K),2) \
		REVIEW_SIMS=$(or $(SIMS),64) REVIEW_END_TURN_PENALTY=$(or $(END_TURN_PENALTY),0) \
		REVIEW_DETERMINISM_SEEDS=$(or $(DETERMINISM_SEEDS),5) REVIEW_OUT=$(ROOM_REVIEW_LOG) \
		cargo test --release -p room-service --test room_review -- --ignored --nocapture

# 行为克隆：用教师演示热启动，产出的 `deploy.safetensors` 作为 RECRUIT 的 `--board-value`。
# 演示文件体积上限由调用方显式给；未设置时沿用 `train.behavior_cloning` 的 512 MiB 缺省。
train-behavior-cloning: ai-python-setup
	PYTHONPATH=$(CURDIR) $(AI_UV) run --locked --project train python -m train.behavior_cloning --demos $(AI_RUN)/demos-*.bin --init $(AI_RUN)/board-value/deploy.safetensors --out $(AI_RUN)/behavior-cloning --epochs $(or $(BEHAVIOR_CLONING_EPOCHS),20) --seed $(SEED)$(if $(BEHAVIOR_CLONING_MAX_DEMOS_MB), --max-demos-mb $(BEHAVIOR_CLONING_MAX_DEMOS_MB))

# 汇总一次 run 的各阶段产物；只读，不改写任何训练产物。
ai-report: ai-python-setup
	PYTHONPATH=$(CURDIR) $(AI_UV) run --locked --project train python -m train.report --run $(AI_RUN) --out $(AI_RUN)/report.md

# 全链重训：每步失败即停。所有阶段显式传绝对路径，不依赖 Rust 的 repo_root 缺省值。
ai-all:
	@echo "[stage] 棋盘对 开始 $$(date '+%F %T')"
	@echo "ai-all 产物目录：$(AI_RUN)"
	$(MAKE) ai-board-pairs AI_MODELS=$(AI_RUN) GAMES=$(or $(GAMES),8000) SEED=$(SEED)$(if $(ABLATE_FEATURES), ABLATE_FEATURES=$(ABLATE_FEATURES))
	@echo "[stage] 棋盘估值 开始 $$(date '+%F %T')"
	$(MAKE) train-board-value AI_MODELS=$(AI_RUN) PAIRS=$(AI_RUN)/board-value/pairs.jsonl SEED=$(SEED)
	@echo "[stage] 教师演示 开始 $$(date '+%F %T')"
	$(MAKE) ai-teacher-demos AI_MODELS=$(AI_RUN) EPISODES=$(or $(DEMO_EPISODES),1000) SEED=$(SEED)$(if $(ABLATE_FEATURES), ABLATE_FEATURES=$(ABLATE_FEATURES))
	@echo "[stage] 行为克隆 开始 $$(date '+%F %T')"
	$(MAKE) train-behavior-cloning AI_RUN=$(AI_RUN) BEHAVIOR_CLONING_EPOCHS=$(or $(BEHAVIOR_CLONING_EPOCHS),20) SEED=$(SEED)$(if $(BEHAVIOR_CLONING_MAX_DEMOS_MB), BEHAVIOR_CLONING_MAX_DEMOS_MB=$(BEHAVIOR_CLONING_MAX_DEMOS_MB))
	@echo "[stage] 行为克隆门槛 开始 $$(date '+%F %T')"
	@init=$(AI_RUN)/behavior-cloning/deploy.safetensors; \
	summary=$(AI_RUN)/behavior-cloning/behavior-cloning.json; \
	if [ ! -f "$$summary" ]; then \
		echo "缺少 BC 汇总 $$summary：无法判定门槛" >&2; \
		exit 1; \
	fi; \
	if ! PYTHONPATH=$(CURDIR) $(AI_UV) run --locked --project train python -c 'import json,sys; d=json.load(open(sys.argv[1])); assert isinstance(d, dict)' "$$summary" >/dev/null 2>&1; then \
		echo "BC 汇总无法解析：$$summary" >&2; \
		exit 2; \
	fi; \
	status=0; \
	PYTHONPATH=$(CURDIR) $(AI_UV) run --locked --project train python -c 'import json,sys; d=json.load(open(sys.argv[1])); kind=float(d.get("validation_kind_accuracy") or 0.0); top1=float(d.get("validation_top1_accuracy") or 0.0); base=float(d.get("validation_random_baseline") or 0.043); sys.exit(0 if kind >= 0.70 or top1 >= 3.0 * base else 1)' "$$summary" || status=$$?; \
	if [ "$$status" -eq 1 ]; then \
		echo "BC 未达标（kind 与 top1 均低于门槛），跳过 BC，从棋盘估值初始化"; \
		init=$(AI_RUN)/board-value/deploy.safetensors; \
	elif [ "$$status" -ne 0 ]; then \
		echo "BC 汇总无效（退出码 $$status）：$$summary" >&2; \
		exit $$status; \
	fi; \
	echo "[stage] 单座位构筑 开始 $$(date '+%F %T')"; \
	$(MAKE) train-recruit AI_MODELS=$(AI_RUN) PAIRS=$(AI_RUN)/board-value/pairs.jsonl RECRUIT_INIT=$$init EPISODES=$(or $(RECRUIT_EPISODES),$(EPISODES),5000) RECRUIT_EVAL_SEEDS=$(or $(RECRUIT_EVAL_SEEDS),200) SEED=$(SEED)$(if $(ABLATE_FEATURES), ABLATE_FEATURES=$(ABLATE_FEATURES))
	@echo "[stage] 八人完整对局 开始 $$(date '+%F %T')"
	$(MAKE) train-full-game AI_MODELS=$(AI_RUN) PAIRS=$(AI_RUN)/board-value/pairs.jsonl BOARD_VALUE=$(AI_RUN)/board-value RECRUIT=$(AI_RUN)/recruit EPISODES=$(or $(FULL_GAME_EPISODES),$(EPISODES),3000) SEED=$(SEED)$(if $(ABLATE_FEATURES), ABLATE_FEATURES=$(ABLATE_FEATURES))
	@echo "[stage] 最终评测 开始 $$(date '+%F %T')"
	$(MAKE) ai-eval DIR=$(AI_RUN)/full-game SEEDS=$(or $(SEEDS),2000) ANCHOR=$(or $(ANCHOR),$(AI_ALL_ANCHOR))$(if $(ABLATE_FEATURES), ABLATE_FEATURES=$(ABLATE_FEATURES))
	@snapshots=$(AI_RUN)/full-game/snapshots; \
	if [ -d "$$snapshots" ] && [ -n "$$(find "$$snapshots" -mindepth 2 -maxdepth 2 -name deploy.safetensors -print -quit)" ]; then \
		echo "[stage] 快照评选 开始 $$(date '+%F %T')"; \
		echo "按评测挑选最佳快照（$(or $(SNAPSHOT_EVAL_SEEDS),300) 种子，启发式锚点）"; \
		$(MAKE) ai-eval DIR=$$snapshots SEEDS=$(or $(SNAPSHOT_EVAL_SEEDS),300) ANCHOR=heuristic COPY_BEST=$(AI_RUN)/full-game/best/deploy.safetensors$(if $(ABLATE_FEATURES), ABLATE_FEATURES=$(ABLATE_FEATURES)); \
	else \
		echo "没有中途快照，跳过最佳快照评选"; \
	fi
	@echo "[stage] 报告 开始 $$(date '+%F %T')"
	$(MAKE) ai-report AI_RUN=$(AI_RUN)

# 长链后台投递：tmux 会话与当前会话解耦，日志与完成标记落到 output/。
# 监控用 ai-chain-status（一次读完），不要前台等待 ai-all。
AI_CHAIN_RUN_ID := $(or $(RUN_ID),$(shell date +%Y%m%d-%H%M%S))
AI_CHAIN_GOAL ?= ai-all
AI_CHAIN_SESSION := ai-$(OUTPUT_LOG_BRANCH)-$(AI_CHAIN_RUN_ID)
AI_CHAIN_LOG := $(CURDIR)/$(OUTPUT_LOG_DIR)/ai-all-$(AI_CHAIN_RUN_ID).log
AI_CHAIN_RUN_DIR := $(CURDIR)/output/ai-runs/$(OUTPUT_LOG_BRANCH)/$(AI_CHAIN_RUN_ID)
# 只透传用户显式给出的调参变量；空值不进入子 make，避免覆盖缺省。
AI_CHAIN_VARS := $(foreach v,AI_MODELS PAIRS BOARD_VALUE RECRUIT SHAPING OBJECTIVE SEED GAMES DEMO_EPISODES DEMO_SHARD_EPISODES BEHAVIOR_CLONING_EPOCHS BEHAVIOR_CLONING_MAX_DEMOS_MB EPISODES RECRUIT_EPISODES FULL_GAME_EPISODES BATCH_EPISODES RECRUIT_EVAL_SEEDS SAMPLE_THREADS ABLATE_FEATURES SEEDS ANCHOR SNAPSHOT_EVAL_SEEDS,$(if $($(v)),$(v)=$($(v)),))

ai-chain:
	@command -v tmux >/dev/null 2>&1 || { echo "需要 tmux：brew install tmux" >&2; exit 2; }
	@if tmux has-session -t "$(AI_CHAIN_SESSION)" 2>/dev/null; then echo "会话已存在：$(AI_CHAIN_SESSION)" >&2; exit 1; fi
	@mkdir -p "$(dir $(AI_CHAIN_LOG))" "$(AI_CHAIN_RUN_DIR)"
	@tmux new-session -d -s "$(AI_CHAIN_SESSION)" \
		"MAKE_BIN='$(MAKE)' PATH='$(PATH)' bash '$(CURDIR)/scripts/ai_chain.sh' '$(AI_CHAIN_RUN_ID)' '$(AI_CHAIN_GOAL)' $(AI_CHAIN_VARS)"
	@echo "已投递：会话 $(AI_CHAIN_SESSION)"
	@echo "日志：$(AI_CHAIN_LOG)"
	@echo "产物：$(AI_CHAIN_RUN_DIR)"
	@echo "查看：make ai-chain-status RUN_ID=$(AI_CHAIN_RUN_ID)"

# launchd 一次性投递：终端与登录会话断开也继续跑，作业退出后不重启（不用 launchctl submit）。
ai-chain-launch:
	@bash "$(CURDIR)/scripts/ai_chain_launch.sh" '$(AI_CHAIN_RUN_ID)' '$(AI_CHAIN_GOAL)' $(AI_CHAIN_VARS)

ai-chain-launch-stop:
	@bash "$(CURDIR)/scripts/ai_chain_launch.sh" --stop '$(AI_CHAIN_RUN_ID)'

# 只看状态，不等待：会话、完成标记、最近阶段与日志末尾。
ai-chain-status:
	@bash "$(CURDIR)/scripts/ai_chain_status.sh" "$(RUN_ID)"

# 生成进度数据与查看页：JSON 是唯一数据源，HTML 每 5 秒 fetch 刷新，MD=1 时同源出 Markdown。
# 只读日志与产物；与全链结束后的 `ai-report`（写 <run>/report.md）职责不同。
ai-chain-report:
	@python3 "$(CURDIR)/scripts/ai_chain_report.py" --root "$(CURDIR)" $(if $(RUN_ID),--run-id "$(RUN_ID)",) $(if $(OUT_DIR),--out-dir "$(OUT_DIR)",) $(if $(MD),--md,)

# 生成后起本地 HTTP 服务（默认 8765），浏览器打开页面；Ctrl-C 结束。
ai-chain-report-serve:
	@python3 "$(CURDIR)/scripts/ai_chain_report.py" --root "$(CURDIR)" --serve $(if $(RUN_ID),--run-id "$(RUN_ID)",) $(if $(PORT),--port $(PORT),) $(if $(NO_OPEN),--no-open,)

# 单次训练 run 的实时页面：读 <run>/run/metrics.jsonl，LOG= 可再解析每次更新的名次与损失。
# 与 ai-chain-report 的区别：不需要全链 `[stage]` 日志，直接看某个阶段（如完整对局）的训练。
AI_RUN_REPORT_DIR := $(or $(RUN_DIR),$(CURDIR)/output/ai-runs/$(OUTPUT_LOG_BRANCH)/$(or $(RUN_ID),$(AI_CHAIN_RUN_ID))/full-game)
AI_RUN_REPORT_ARGS := --run-dir "$(AI_RUN_REPORT_DIR)" $(if $(LOG),--log "$(LOG)",) $(if $(OUT_DIR),--out-dir "$(OUT_DIR)",)

ai-run-report:
	@python3 "$(CURDIR)/scripts/ai_chain_report.py" --root "$(CURDIR)" $(AI_RUN_REPORT_ARGS)

ai-run-report-serve:
	@python3 "$(CURDIR)/scripts/ai_chain_report.py" --root "$(CURDIR)" --serve $(AI_RUN_REPORT_ARGS) $(if $(PORT),--port $(PORT),) $(if $(NO_OPEN),--no-open,)

# 微基准：release 下真实计时，stdout 一行 JSON；日志按分支落到 output/logs/。
# `pipefail` 保证 cargo/bench 的失败码不会被 tee 吞掉。
AI_BENCH_LOG := $(CURDIR)/$(OUTPUT_LOG_DIR)/ai_bench.log

ai-bench:
	@mkdir -p $(dir $(AI_BENCH_LOG))
	@bash -c 'set -o pipefail; cd server && cargo run --release -p ai-train --features $(AI_FEATURES) -- bench --iters $(or $(ITERS),10000) | tee $(AI_BENCH_LOG)'

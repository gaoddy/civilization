.PHONY: ai-test ai-check ai-python-setup ai-python-check ai-build-guide ai-board-pairs ai-relations ai-teacher-demos train-board-value train-recruit train-full-game self-play-boards ai-profile ai-no-ablate ai-sweep ai-curves ai-eval ai-value-diagnostic ai-bench train-behavior-cloning room-review base-build

# Python/MLX 训练栈的独立环境，放在 gitignore 的 output/ 缓存目录；
# 路径用绝对路径，避免 target 的执行目录影响到 venv 落点。
AI_VENV := $(CURDIR)/output/ai-venv
AI_UV := UV_PROJECT_ENVIRONMENT=$(AI_VENV) uv

# 训练产物根目录；targets 在 server/ 下执行，因此按仓库根相对路径写。
AI_MODELS ?= ../output/models

# 一次重训的全部产物目录：board-value/behavior-cloning/recruit/full-game 与 report.md 落在同一个 run 下。
# 用绝对路径，避免 Rust 目标 `cd server` 后把缺省路径落到 output/models。
# `:=` 立即展开，保证同一次 make 内各阶段引用的是同一个目录。
AI_RUN := $(CURDIR)/output/train-data/$(OUTPUT_LOG_BRANCH)/$(or $(RUN_ID),$(shell date +%Y%m%d-%H%M%S))

# `$(or ...)` 无法表达带逗号的缺省值，锚点默认单独给。
# 独立的 `make ai-eval` 保持改前行为（不传 `--anchor`，由 Rust 只跑启发式）；
# 只有 `ai-all` 通过 `AI_ALL_ANCHOR` 注入多锚点。
comma := ,
ANCHOR ?=
AI_ALL_ANCHOR ?= heuristic,weak

# 各阶段共用的随机种子。
SEED ?= 0

# 单座位构筑实验参数：全部可选，未给出的保持 Rust 默认。
RECRUIT_TUNING := $(if $(CONFIG),--config $(CONFIG),)$(if $(DISTRIBUTION), --distribution $(DISTRIBUTION),)$(if $(HOLDOUT_RATIO), --holdout-ratio $(HOLDOUT_RATIO),)$(if $(NO_SPLIT), --no-split,)$(if $(SNAPSHOT_EVERY), --snapshot-every $(SNAPSHOT_EVERY),)$(if $(EVAL_EVERY), --eval-every $(EVAL_EVERY),)$(if $(SNAPSHOT_EVAL_SEEDS), --snapshot-eval-seeds $(SNAPSHOT_EVAL_SEEDS),)$(if $(COMBAT_SAMPLES), --combat-samples $(COMBAT_SAMPLES),)$(if $(REWARD_SHAPE), --reward-shape $(REWARD_SHAPE),)$(if $(SELF_PLAY_BOARDS), --self-play-boards $(SELF_PLAY_BOARDS),)$(if $(LR), --lr $(LR),)$(if $(ENTROPY), --entropy $(ENTROPY),)$(if $(ENTROPY_FLOOR_RATIO), --entropy-floor-ratio $(ENTROPY_FLOOR_RATIO),)$(if $(GRAD_CLIP), --grad-clip $(GRAD_CLIP),)$(if $(GAMMA), --gamma $(GAMMA),)$(if $(LAMBDA), --lambda $(LAMBDA),)$(if $(CLIP), --clip $(CLIP),)$(if $(PPO_EPOCHS), --epochs $(PPO_EPOCHS),)$(if $(VALUE_CLIP), --value-clip $(VALUE_CLIP),)$(if $(MIN_UPDATE_DECISIONS), --min-update-decisions $(MIN_UPDATE_DECISIONS),)$(if $(HIDDEN), --hidden $(HIDDEN),)$(if $(LAYERS), --layers $(LAYERS),)$(if $(CARD_EMB), --card-emb $(CARD_EMB),)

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

# 构建本卡表指纹的共享基座（board-pairs 到 recruit），写 train-data/<hash>/base/。
# FROM_RUN=<run_id> 从已完成 run 提升；NO_ARCHIVE=1 重建时跳过归档旧基座；CONFIRM=1 确认非默认参数来源。
base-build:
	cd server && cargo run --release -p train-orchestrator -- base-build $(if $(FROM_RUN),--from-run $(FROM_RUN),)$(if $(NO_ARCHIVE),--no-archive,)$(if $(CONFIRM),--confirm,)

# Python 训练环境：按 train/uv.lock 固定安装到 output/ai-venv（--frozen 不允许改锁）。
ai-python-setup:
	$(AI_UV) sync --project train --frozen

# Python 训练栈静态检查与单测：ruff / ty / pytest 共用同一个 venv。
ai-python-check:
	$(AI_UV) run --locked --project train ruff check train
	$(AI_UV) run --locked --project train ty check --project train train
	$(AI_UV) run --locked --project train pytest -q train/tests

# 构筑指引：从逐局明细挖掘最强棋盘组合 core（带随从等级），供 train-full-game 的 guide 势函数使用。
# 用法：make ai-build-guide INPUTS="train-data/.../train-games.jsonl train-data/.../eval-games.jsonl"
ai-build-guide:
	cd $(CURDIR) && PYTHONPATH=$(CURDIR) $(AI_UV) run --locked --project train python -m train.build_guide --cards server/data/current/cards.json --out $(or $(OUT),$(CURDIR)/output/ai-guides/build-guide.json) $(if $(MIN_SUPPORT),--min-support $(MIN_SUPPORT)) $(if $(MAX_CORE),--max-core $(MAX_CORE)) $(if $(LIMIT),--limit $(LIMIT)) $(if $(TOP_N),--top-n $(TOP_N)) $(INPUTS)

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
	cd server && cargo run --release -p ai-train --features $(AI_FEATURES) -- train-board-value --pairs $(PAIRS) --out-dir $(AI_MODELS)/board-value --seed $(SEED)$(if $(STEPS), --steps $(STEPS),)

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
	cd server && cargo run --release -p ai-train --features $(AI_FEATURES) -- train-recruit --out-dir $(AI_MODELS)/recruit --seed $(SEED) --episodes $(or $(EPISODES),5000) --batch-episodes $(or $(BATCH_EPISODES),8) --eval-seeds $(or $(RECRUIT_EVAL_SEEDS),200) $(if $(PAIRS),--pairs $(PAIRS),) $(if $(RECRUIT_INIT),--board-value $(RECRUIT_INIT),) $(if $(SAMPLE_THREADS),--sample-threads $(SAMPLE_THREADS),) $(if $(REWARD_MODE),--reward-mode $(REWARD_MODE),) $(if $(REFERENCE_WEIGHTS),--reference-weights $(REFERENCE_WEIGHTS),)$(if $(KL_COEF),--kl-coef $(KL_COEF),)$(if $(RESUME),--resume,)$(if $(ABLATE_FEATURES), --ablate-features $(ABLATE_FEATURES)) $(RECRUIT_TUNING)

# 用当前权重跑完整对局，采样棋盘；产物供 `make train-recruit SELF_PLAY_BOARDS=...` 混入对手池。
self-play-boards:
	cd server && cargo run --release -p ai-train --features $(AI_FEATURES) -- self-play-boards --weights $(or $(WEIGHTS),$(AI_MODELS)/full-game) --out $(or $(OUT),output/self-play-boards.jsonl) --episodes $(or $(EPISODES),100) --seed $(SEED)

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
	cd server && cargo run --release -p ai-train --features $(AI_FEATURES) -- train-full-game --out-dir $(AI_MODELS)/full-game --seed $(SEED) --episodes $(or $(EPISODES),600) --batch-episodes $(or $(BATCH_EPISODES),8) $(if $(PAIRS),--pairs $(PAIRS),) $(if $(BOARD_VALUE),--board-value $(BOARD_VALUE),) $(if $(RECRUIT),--recruit $(RECRUIT),) $(if $(SAMPLE_THREADS),--sample-threads $(SAMPLE_THREADS),) --objective $(or $(OBJECTIVE),ppo) $(if $(MAX_REARRANGE),--max-rearrange $(MAX_REARRANGE),) $(if $(HEURISTIC_SEATS),--heuristic-seats $(HEURISTIC_SEATS),) $(if $(SHAPING),--shaping $(SHAPING),) $(if $(BUILD_GUIDE),--build-guide $(BUILD_GUIDE),) $(if $(REFERENCE_WEIGHTS),--reference-weights $(REFERENCE_WEIGHTS),)$(if $(KL_COEF),--kl-coef $(KL_COEF),) $(if $(RESUME),--resume,)$(if $(ABLATE_FEATURES), --ablate-features $(ABLATE_FEATURES))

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
	root=$(CURDIR)/output/train-data/$(OUTPUT_LOG_BRANCH); \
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
	cd server && cargo run --release -p ai-train --features $(AI_FEATURES) -- eval --seeds $(or $(SEEDS),2000) $(if $(RUN),--run $(RUN),) $(if $(DIR),--dir $(DIR),) $(if $(DECODE),--decode $(DECODE),) $(if $(SAMPLE_TEMPERATURE),--sample-temperature $(SAMPLE_TEMPERATURE),) $(if $(COMPARE_DECODE),--compare-decode $(COMPARE_DECODE),) $(if $(TOP_K),--top-k $(TOP_K),) $(if $(SIMS),--sims $(SIMS),) $(if $(END_TURN_PENALTY),--end-turn-penalty $(END_TURN_PENALTY),) $(if $(COPY_BEST),--copy-best-to $(COPY_BEST),) $(AI_ANCHOR_FLAGS)$(if $(ABLATE_FEATURES), --ablate-features $(ABLATE_FEATURES))

# 价值头诊断：固定种子与锚点跑贪心对局，记录学习者每步 V(s)，输出尺度/排序结论。
# 只做诊断，不参与验收门槛；报告默认写 output/value-diagnostic.json。
ai-value-diagnostic:
	cd server && cargo run --release -p ai-train --features $(AI_FEATURES) -- value-diagnostic --dir $(or $(DIR),$(CURDIR)/output/models/full-game) --out $(or $(OUT),$(CURDIR)/output/value-diagnostic.json) --seeds $(or $(SEEDS),200) $(AI_ANCHOR_FLAGS)$(if $(THREADS),--threads $(THREADS),)$(if $(ABLATE_FEATURES), --ablate-features $(ABLATE_FEATURES))

# 房间服务复核：在 `GameTask` 真实驱动路径上复测八人完整对局权重。
# 口径与 `ai-eval` 对齐（默认 3 学习者 + 5 启发式锚点、学习者座位轮换、贪心解码；`LEARNERS=1` 复现旧口径）；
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
		REVIEW_DETERMINISM_SEEDS=$(or $(DETERMINISM_SEEDS),5) REVIEW_LEARNERS=$(or $(LEARNERS),3) REVIEW_OUT=$(ROOM_REVIEW_LOG) \
		cargo test --release -p room-service --test room_review -- --ignored --nocapture

# 行为克隆：用教师演示热启动，产出的 `deploy.safetensors` 作为 RECRUIT 的 `--board-value`。
# 演示文件体积上限由调用方显式给；未设置时沿用 `train.behavior_cloning` 的 512 MiB 缺省。
train-behavior-cloning: ai-python-setup
	PYTHONPATH=$(CURDIR) $(AI_UV) run --locked --project train python -m train.behavior_cloning --demos $(AI_RUN)/demos-*.bin --init $(AI_RUN)/board-value/deploy.safetensors --out $(AI_RUN)/behavior-cloning --epochs $(or $(BEHAVIOR_CLONING_EPOCHS),8) --seed $(SEED)$(if $(BEHAVIOR_CLONING_MAX_DEMOS_MB), --max-demos-mb $(BEHAVIOR_CLONING_MAX_DEMOS_MB))

# 微基准：release 下真实计时，stdout 一行 JSON；日志按分支落到 output/logs/。
# `pipefail` 保证 cargo/bench 的失败码不会被 tee 吞掉。
AI_BENCH_LOG := $(CURDIR)/$(OUTPUT_LOG_DIR)/ai_bench.log

ai-bench:
	@mkdir -p $(dir $(AI_BENCH_LOG))
	@bash -c 'set -o pipefail; cd server && cargo run --release -p ai-train --features $(AI_FEATURES) -- bench --iters $(or $(ITERS),10000) | tee $(AI_BENCH_LOG)'

.PHONY: ai-test ai-check ai-python-setup ai-python-check ai-data ai-demos train-c0 train-c1 train-c2 ai-profile ai-no-ablate ai-sweep ai-curves ai-eval ai-bench ai-bc ai-report ai-all

# Python/MLX 训练栈的独立环境，放在 gitignore 的 output/ 缓存目录；
# 路径用绝对路径，避免 target 的执行目录影响到 venv 落点。
AI_VENV := $(CURDIR)/output/ai-venv
AI_UV := UV_PROJECT_ENVIRONMENT=$(AI_VENV) uv

# 训练产物根目录；targets 在 server/ 下执行，因此按仓库根相对路径写。
AI_MODELS ?= ../output/models

# 一次重训的全部产物目录：c0/bc/c1/c2 与 report.md 落在同一个 run 下。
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

# Python 训练栈静态检查与单测：ruff / mypy / pytest 共用同一个 venv。
ai-python-check:
	$(AI_UV) run --locked --project train ruff check train
	$(AI_UV) run --locked --project train mypy --config-file train/pyproject.toml train
	$(AI_UV) run --locked --project train pytest -q train/tests

# C0 棋盘对：train-c0 只读不生成，重训前先跑这一步。
ai-data:
	cd server && cargo run --release -p ai-train --features $(AI_FEATURES) -- data-c0 --out $(AI_MODELS)/c0/pairs.jsonl --seed $(SEED) --games $(or $(GAMES),2000)$(if $(ABLATE_FEATURES), --ablate-features $(ABLATE_FEATURES))

# R9 教师演示：启发式 bot 出整局，供 `python -m train.bc` 行为克隆。
ai-demos:
	cd server && cargo run --release -p ai-train --features $(AI_FEATURES) -- teacher-demos --out $(AI_MODELS)/demos.bin --episodes $(or $(EPISODES),20) --seed $(SEED)$(if $(ABLATE_FEATURES), --ablate-features $(ABLATE_FEATURES))

# C0 棋盘对的输入路径；Rust 缺省固定为 `output/models/c0/pairs.jsonl`，
# 与 `--out-dir` 无关，因此每次显式传，避免 `AI_MODELS` 换目录后读到旧数据。
PAIRS ?= $(AI_MODELS)/c0/pairs.jsonl

train-c0: ai-python-setup
	cd server && cargo run --release -p ai-train --features $(AI_FEATURES) -- train-c0 --pairs $(PAIRS) --out-dir $(AI_MODELS)/c0 --seed $(SEED)

# C1/C2 的默认运行目录（`<out-dir>/run`）里已有检查点时，Trainer 会拒绝重跑。
# 卡口放在 make 层，执行 cargo 前就给可操作提示：`RESUME=1` 续训，
# `CLEAN=1` 先删本次运行目录再重跑。Rust 的 Trainer 错误语义保持不变。
# 运行目录只含批次缓冲、权重、检查点与 metrics，删它不会动 deploy/manifest。
train-c1: ai-python-setup
	@cd server && \
	if [ -n "$(RESUME)" ] && [ -n "$(CLEAN)" ]; then \
		echo "RESUME=1 与 CLEAN=1 不能同时使用：CLEAN 会先删掉待续训的 run/ 目录" >&2; \
		exit 2; \
	fi; \
	if [ -z "$(RESUME)" ] && [ -z "$(CLEAN)" ]; then \
		checkpoint=$(AI_MODELS)/c1/run/checkpoint.safetensors; \
		if [ -f "$$checkpoint" ]; then \
			echo "$${checkpoint#../} 已存在：make train-c1 RESUME=1 续训，或 CLEAN=1 重跑" >&2; \
			exit 2; \
		fi; \
	fi; \
	if [ -n "$(CLEAN)" ]; then \
		rm -rf "$(AI_MODELS)/c1/run"; \
	fi
	cd server && cargo run --release -p ai-train --features $(AI_FEATURES) -- train-c1 --out-dir $(AI_MODELS)/c1 --seed $(SEED) --episodes $(or $(EPISODES),1000) --batch-episodes $(or $(BATCH_EPISODES),8) --eval-seeds $(or $(C1_EVAL_SEEDS),200) $(if $(PAIRS),--pairs $(PAIRS),) $(if $(C1_INIT),--c0 $(C1_INIT),) $(if $(SAMPLE_THREADS),--sample-threads $(SAMPLE_THREADS),) $(if $(RESUME),--resume,)$(if $(ABLATE_FEATURES), --ablate-features $(ABLATE_FEATURES))

train-c2: ai-python-setup
	@cd server && \
	if [ -n "$(RESUME)" ] && [ -n "$(CLEAN)" ]; then \
		echo "RESUME=1 与 CLEAN=1 不能同时使用：CLEAN 会先删掉待续训的 run/ 目录" >&2; \
		exit 2; \
	fi; \
	if [ -z "$(RESUME)" ] && [ -z "$(CLEAN)" ]; then \
		checkpoint=$(AI_MODELS)/c2/run/checkpoint.safetensors; \
		if [ -f "$$checkpoint" ]; then \
			echo "$${checkpoint#../} 已存在：make train-c2 RESUME=1 续训，或 CLEAN=1 重跑" >&2; \
			exit 2; \
		fi; \
	fi; \
	if [ -n "$(CLEAN)" ]; then \
		rm -rf "$(AI_MODELS)/c2/run"; \
	fi
	cd server && cargo run --release -p ai-train --features $(AI_FEATURES) -- train-c2 --out-dir $(AI_MODELS)/c2 --seed $(SEED) --episodes $(or $(EPISODES),1000) --batch-episodes $(or $(BATCH_EPISODES),8) $(if $(PAIRS),--pairs $(PAIRS),) $(if $(C0),--c0 $(C0),) $(if $(C1),--c1 $(C1),) $(if $(SAMPLE_THREADS),--sample-threads $(SAMPLE_THREADS),) --objective $(or $(OBJECTIVE),ppo) $(if $(MAX_REARRANGE),--max-rearrange $(MAX_REARRANGE),) --shaping $(or $(SHAPING),learned) $(if $(RESUME),--resume,)$(if $(ABLATE_FEATURES), --ablate-features $(ABLATE_FEATURES))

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
	cd server && cargo run --release -p ai-train --features $(AI_FEATURES) -- profile --updates 20 --batch-episodes $(AI_PROFILE_BATCH) --out-dir $(AI_PROFILE_OUT) --log $(AI_PROFILE_LOG) --pairs $(CURDIR)/output/models/c0/pairs.jsonl --c0 $(CURDIR)/output/models/c0 --c1 $(CURDIR)/output/models/c1 --seed $(SEED) $(if $(SAMPLE_THREADS),--sample-threads $(SAMPLE_THREADS),)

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
		(cd server && cargo run --release -p ai-train --features $(AI_FEATURES) -- train-c2 --config $$config --out-dir $$out $(if $(EPISODES),--episodes $(EPISODES),) $(if $(SWEEP_SEED),--seed $(SWEEP_SEED),)); \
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
	cd server && cargo run --release -p ai-train --features $(AI_FEATURES) -- eval --seeds $(or $(SEEDS),2000) $(if $(RUN),--run $(RUN),) $(if $(DIR),--dir $(DIR),) $(if $(DECODE),--decode $(DECODE),) $(if $(TOP_K),--top-k $(TOP_K),) $(if $(SIMS),--sims $(SIMS),) $(if $(END_TURN_PENALTY),--end-turn-penalty $(END_TURN_PENALTY),) $(AI_ANCHOR_FLAGS)$(if $(ABLATE_FEATURES), --ablate-features $(ABLATE_FEATURES))

# BC 行为克隆：用教师演示热启动，产出的 `deploy.safetensors` 作为 C1 的 `--c0`。
# 演示文件体积上限由调用方显式给；未设置时沿用 `train.bc` 的 512 MiB 缺省。
ai-bc: ai-python-setup
	PYTHONPATH=$(CURDIR) $(AI_UV) run --locked --project train python -m train.bc --demos $(AI_RUN)/demos.bin --init $(AI_RUN)/c0/deploy.safetensors --out $(AI_RUN)/bc --epochs $(or $(BC_EPOCHS),3) --seed $(SEED)$(if $(BC_MAX_DEMOS_MB), --max-demos-mb $(BC_MAX_DEMOS_MB))

# 汇总一次 run 的各阶段产物；只读，不改写任何训练产物。
ai-report: ai-python-setup
	PYTHONPATH=$(CURDIR) $(AI_UV) run --locked --project train python -m train.report --run $(AI_RUN) --out $(AI_RUN)/report.md

# 全链重训：每步失败即停。所有阶段显式传绝对路径，不依赖 Rust 的 repo_root 缺省值。
ai-all:
	@echo "ai-all 产物目录：$(AI_RUN)"
	$(MAKE) ai-data AI_MODELS=$(AI_RUN) GAMES=$(or $(GAMES),2000) SEED=$(SEED)$(if $(ABLATE_FEATURES), ABLATE_FEATURES=$(ABLATE_FEATURES))
	$(MAKE) train-c0 AI_MODELS=$(AI_RUN) PAIRS=$(AI_RUN)/c0/pairs.jsonl SEED=$(SEED)
	$(MAKE) ai-demos AI_MODELS=$(AI_RUN) EPISODES=$(or $(DEMO_EPISODES),200) SEED=$(SEED)$(if $(ABLATE_FEATURES), ABLATE_FEATURES=$(ABLATE_FEATURES))
	$(MAKE) ai-bc AI_RUN=$(AI_RUN) BC_EPOCHS=$(or $(BC_EPOCHS),3) SEED=$(SEED)$(if $(BC_MAX_DEMOS_MB), BC_MAX_DEMOS_MB=$(BC_MAX_DEMOS_MB))
	$(MAKE) train-c1 AI_MODELS=$(AI_RUN) PAIRS=$(AI_RUN)/c0/pairs.jsonl C1_INIT=$(AI_RUN)/bc/deploy.safetensors EPISODES=$(or $(EPISODES),1000) C1_EVAL_SEEDS=$(or $(C1_EVAL_SEEDS),200) SEED=$(SEED)$(if $(ABLATE_FEATURES), ABLATE_FEATURES=$(ABLATE_FEATURES))
	$(MAKE) train-c2 AI_MODELS=$(AI_RUN) PAIRS=$(AI_RUN)/c0/pairs.jsonl C0=$(AI_RUN)/c0 C1=$(AI_RUN)/c1 EPISODES=$(or $(EPISODES),1000) SEED=$(SEED)$(if $(ABLATE_FEATURES), ABLATE_FEATURES=$(ABLATE_FEATURES))
	$(MAKE) ai-eval DIR=$(AI_RUN)/c2 SEEDS=$(or $(SEEDS),2000) ANCHOR=$(or $(ANCHOR),$(AI_ALL_ANCHOR))$(if $(ABLATE_FEATURES), ABLATE_FEATURES=$(ABLATE_FEATURES))
	$(MAKE) ai-report AI_RUN=$(AI_RUN)

# 微基准：release 下真实计时，stdout 一行 JSON；日志按分支落到 output/logs/。
# `pipefail` 保证 cargo/bench 的失败码不会被 tee 吞掉。
AI_BENCH_LOG := $(CURDIR)/$(OUTPUT_LOG_DIR)/ai_bench.log

ai-bench:
	@mkdir -p $(dir $(AI_BENCH_LOG))
	@bash -c 'set -o pipefail; cd server && cargo run --release -p ai-train --features $(AI_FEATURES) -- bench --iters $(or $(ITERS),10000) | tee $(AI_BENCH_LOG)'

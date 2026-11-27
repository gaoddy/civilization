.PHONY: ai-test ai-check ai-python-setup ai-python-check ai-data ai-demos train-c0 train-c1 train-c2 ai-eval ai-bench

# Python/MLX 训练栈的独立环境，放在 gitignore 的 output/ 缓存目录；
# 路径用绝对路径，避免 target 的执行目录影响到 venv 落点。
AI_VENV := $(CURDIR)/output/ai-venv
AI_UV := UV_PROJECT_ENVIRONMENT=$(AI_VENV) uv

# 训练产物根目录；targets 在 server/ 下执行，因此按仓库根相对路径写。
AI_MODELS ?= ../output/models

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
	$(AI_UV) run --project train ruff check train
	$(AI_UV) run --project train mypy --config-file train/pyproject.toml train
	$(AI_UV) run --project train pytest -q train/tests

# C0 棋盘对：train-c0 只读不生成，重训前先跑这一步。
ai-data:
	cd server && cargo run --release -p ai-train --features $(AI_FEATURES) -- data-c0 --out $(AI_MODELS)/c0/pairs.jsonl --seed $(SEED) --games $(or $(GAMES),2000)

# R9 教师演示：启发式 bot 出整局，供 `python -m train.bc` 行为克隆。
ai-demos:
	cd server && cargo run --release -p ai-train --features $(AI_FEATURES) -- teacher-demos --out $(AI_MODELS)/demos.jsonl --episodes $(or $(EPISODES),20) --seed $(SEED)

train-c0: ai-python-setup
	cd server && cargo run --release -p ai-train --features $(AI_FEATURES) -- train-c0 --out-dir $(AI_MODELS)/c0 --seed $(SEED)

train-c1: ai-python-setup
	cd server && cargo run --release -p ai-train --features $(AI_FEATURES) -- train-c1 --out-dir $(AI_MODELS)/c1 --seed $(SEED) --episodes $(or $(EPISODES),200) --batch-episodes $(or $(BATCH_EPISODES),4) $(if $(SAMPLE_THREADS),--sample-threads $(SAMPLE_THREADS),) $(if $(RESUME),--resume,)

train-c2: ai-python-setup
	cd server && cargo run --release -p ai-train --features $(AI_FEATURES) -- train-c2 --out-dir $(AI_MODELS)/c2 --seed $(SEED) --episodes $(or $(EPISODES),1000) --batch-episodes $(or $(BATCH_EPISODES),8) $(if $(SAMPLE_THREADS),--sample-threads $(SAMPLE_THREADS),) --objective $(or $(OBJECTIVE),ppo) $(if $(MAX_REARRANGE),--max-rearrange $(MAX_REARRANGE),) --shaping $(or $(SHAPING),learned) $(if $(RESUME),--resume,)

ai-eval:
	cd server && cargo run --release -p ai-train --features $(AI_FEATURES) -- eval --seeds $(or $(SEEDS),2000) $(if $(RUN),--run $(RUN),) $(if $(DECODE),--decode $(DECODE),) $(if $(TOP_K),--top-k $(TOP_K),) $(if $(SIMS),--sims $(SIMS),) $(if $(END_TURN_PENALTY),--end-turn-penalty $(END_TURN_PENALTY),)

# 微基准：release 下真实计时，stdout 一行 JSON；日志按分支落到 output/logs/。
# `pipefail` 保证 cargo/bench 的失败码不会被 tee 吞掉。
AI_BENCH_LOG := $(CURDIR)/$(OUTPUT_LOG_DIR)/ai_bench.log

ai-bench:
	@mkdir -p $(dir $(AI_BENCH_LOG))
	@bash -c 'set -o pipefail; cd server && cargo run --release -p ai-train --features $(AI_FEATURES) -- bench --iters $(or $(ITERS),10000) | tee $(AI_BENCH_LOG)'

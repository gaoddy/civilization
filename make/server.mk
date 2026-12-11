# 服务端测试、静态检查、模拟器、压测与本地联调。由根 Makefile include。
# 依赖根 Makefile 的 PYTHON、JOBS；client-e2e / dev-bots 依赖 make/client.mk 的 client-import。

DATABASE_URL ?= postgres://postgres:postgres@127.0.0.1:5432/civilization
DEV_PORT ?= 8080

.PHONY: test test-no-ai lint rust-audit deny db-up db-down db-reset db-test sim-determinism sim-batch sim-report \
	server-build server-run client-e2e dev-bots load-build loadtest loadtest-ramp loadtest-smoke

# 只起服务端，不拉起机器人；供卡牌查看器等工具联调。
server-run:
	cd server && cargo run -p room-service

test:
	$(PYTHON) scripts/run_parallel.py $(if $(JOBS),--jobs $(JOBS),) \
		"$(PYTHON) -m unittest discover -s tests -v" \
		"cd server && cargo test --workspace"

# 合并门禁用：默认 workspace 测试会连带跑 ai-core / ai-model / ai-train 的单测，
# 合并验证不需要这些 AI crate；AI 专项测试只在 `make ai-test` / `make check` 中执行。
test-no-ai:
	$(PYTHON) scripts/run_parallel.py $(if $(JOBS),--jobs $(JOBS),) \
		"$(PYTHON) -m unittest discover -s tests -v" \
		"cd server && cargo test --workspace --exclude ai-core --exclude ai-model --exclude ai-train"

lint:
	cd server && cargo fmt --check && cargo clippy --workspace --all-targets -- -D warnings

# Rust 静态审计：ohmyrust 基线分别覆盖 server workspace、tools/asset-compress 与 train workspace，
# 不传根目录（根不是 Cargo 项目）。基线规则与接受理由在 server/.ohmyrust/project.json。
rust-audit:
	@command -v ohmyrust >/dev/null 2>&1 || { echo "缺少 ohmyrust（0.2.0）：先安装后再跑 make rust-audit"; exit 1; }
	ohmyrust audit --cwd server
	ohmyrust audit --cwd tools/asset-compress
	ohmyrust audit --cwd train

# 依赖安全与许可证检查：cargo-deny 分别覆盖 server workspace 与 tools/asset-compress，
# 配置在各自的 deny.toml。chrono 的 advisory 例外与理由见 server/deny.toml。
deny:
	@command -v cargo deny >/dev/null 2>&1 || { echo "缺少 cargo-deny（0.22）：先安装后再跑 make deny"; exit 1; }
	cargo deny --manifest-path server/Cargo.toml check
	cargo deny --manifest-path tools/asset-compress/Cargo.toml check

db-up:
	docker compose up -d --wait db

db-down:
	docker compose down

db-reset:
	docker compose down -v
	$(MAKE) db-up

# 持久化测试需要真实 PostgreSQL：账号、好友、最近对局与邀请跨重启恢复。
db-test: db-up
	cd server && TEST_DATABASE_URL=$(DATABASE_URL) cargo test -p room-service --test persistence

sim-determinism:
	cd server && cargo test -p sim --test sim_determinism replay_same_log_100_times_has_same_hash

sim-batch:
	cd server && cargo run -q --release -p sim -- batch --games 1000 --seed 1 --out ../output/sim-batch.json

SIM_GAMES ?= 1000
SIM_BATCH_LOG ?= ../output/sim-batch.json

sim-report:
	@mkdir -p $(OUTPUT_LOG_DIR)
	cd server && cargo run -q --release -p sim -- check --log $(SIM_BATCH_LOG) --expect-games $(SIM_GAMES)
	cd server && cargo run -q --release -p sim -- report --log $(SIM_BATCH_LOG) 2>&1 | tee ../$(OUTPUT_LOG_DIR)/sim-report.log

# 1 个 Godot 客户端 + 7 个机器人的无头端到端。
server-build:
	cd server && cargo build -q -p room-service -p sim

client-e2e: client-import server-build
	GODOT="$(GODOT)" bash scripts/client_e2e.sh

# 本地联调：起服务端与 7 个机器人，打印房间码后等开发者在大厅加入。
dev-bots: client-import server-build
	DEV_PORT=$(DEV_PORT) bash scripts/dev_bots.sh

# 并发对局压测：release 产物 + 本机 room-service 自动起停；报告写 output/（忽略目录）。
LOAD_SERVER_BIN ?= server/target/release/room-service
LOAD_SIM_BIN ?= server/target/release/sim
LOAD_ROOMS ?= 10
LOAD_DURATION_MS ?= 30000
LOAD_ROOMS_MAX ?= 100
LOAD_STEP ?= 10
LOAD_STEP_MS ?= 20000

load-build:
	cd server && cargo build --release -p room-service -p sim

loadtest: load-build
	@mkdir -p output $(OUTPUT_LOG_DIR)
	$(LOAD_SIM_BIN) load --serve-room-service $(LOAD_SERVER_BIN) \
		--scenario steady --rooms $(LOAD_ROOMS) --duration-ms $(LOAD_DURATION_MS) \
		--server-log $(OUTPUT_LOG_DIR)/loadtest-server.log \
		--out output/loadtest-steady.json

loadtest-ramp: load-build
	@mkdir -p output $(OUTPUT_LOG_DIR)
	$(LOAD_SIM_BIN) load --serve-room-service $(LOAD_SERVER_BIN) \
		--scenario ramp --rooms $(LOAD_ROOMS) --rooms-max $(LOAD_ROOMS_MAX) \
		--step $(LOAD_STEP) --step-ms $(LOAD_STEP_MS) \
		--server-log $(OUTPUT_LOG_DIR)/loadtest-server.log \
		--out output/loadtest-ramp.json

loadtest-smoke: load-build
	@mkdir -p output $(OUTPUT_LOG_DIR)
	$(LOAD_SIM_BIN) load --serve-room-service $(LOAD_SERVER_BIN) \
		--scenario steady --rooms 2 --duration-ms 5000 \
		--server-log $(OUTPUT_LOG_DIR)/loadtest-server.log \
		--out output/loadtest-smoke.json

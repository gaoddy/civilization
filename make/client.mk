# 客户端构建、运行、检查与导出。由根 Makefile include。
# 依赖根 Makefile 的 PYTHON、JOBS、CURDIR，以及 make/server.mk 的 server-build 目标。

GODOT ?= $(shell command -v godot 2>/dev/null || echo /Applications/Godot.app/Contents/MacOS/Godot)
# 冒烟、预览与线框图直接读仓库内生成的下发内容，不依赖真实服务端。
CONTENT_DIR := $(CURDIR)/server/data/current
CLIENT_CONTENT_ENV := CIVILIZATION_CONTENT_DIR="$(CONTENT_DIR)"
# 冒烟、预览与线框默认固定简体中文，避免本机保存的语言影响测试与产物；
# LOCALE=en 可显式切换，用于英文界面验证。
LOCALE ?= zh-Hans
CLIENT_LOCALE_ENV := CIVILIZATION_LOCALE="$(LOCALE)"
# 冒烟用独立会话文件，避免读写玩家本机真实登录态；预览与线框图彻底禁用持久化。
CLIENT_SMOKE_SESSION_ENV := CIVILIZATION_SESSION_FILE="user://session.smoke.cfg"
CLIENT_PREVIEW_SESSION_ENV := CIVILIZATION_SESSION_DISABLED="1"
# 补丁版本固定，导出模板目录与之精确一致；本机引擎不符时由 client-godot-check 拒绝执行。
GODOT_VERSION := 4.7.2
GODOT_INSTALLED_VERSION = $(shell "$(GODOT)" --version 2>/dev/null | head -n 1 | cut -d. -f1-3)
GODOT_TEMPLATE_DIR := $(HOME)/Library/Application Support/Godot/export_templates/$(GODOT_VERSION).stable
# 导入压缩策略，默认 0（headless + CPU 压缩）：auto=有图形会话时非无头导入（Betsy 优先用 GPU，失败回落 CPU）；
# 1=强制非无头。headless 下引擎不允许创建 RenderingDevice，GPU 压缩不可用。
CLIENT_IMPORT_GPU ?= 0
# 新 worktree 首次 client-import 时自动从主检出播种导入缓存；0 关闭以验证冷导入。
CLIENT_CACHE_COPY ?= 1

# 客户端产物统一落在 output/client/：直接产物文件名带平台与 <git 短号>[-dirty]-<环境>，
# 中间产物进 build/<平台>/<构建号>/，戳记进 stamps/。同号同环境且源码指纹一致时复用，不重复导出。
CLIENT_OUTPUT_DIR := output/client
CLIENT_BUILD_DIR := $(CLIENT_OUTPUT_DIR)/build
CLIENT_STAMP_DIR := $(CLIENT_OUTPUT_DIR)/stamps
CLIENT_BUILD_INFO := $(PYTHON) scripts/client_build.py
# 一次 make 调用内所有导出的构建时间取同一时刻，便于从戳记还原批次。
CLIENT_BUILD_TIME := $(shell date -u +"%Y-%m-%dT%H:%M:%SZ")

.PHONY: client-godot-check client-import client-cache-copy client-check client-smoke \
	client-run client-run-platform-check client-run-check client-run-ios-check _client-run-macos _client-run-ios _client-run-invalid \
	client-env-check client-export-templates client-export client-export-platform-check \
	client-export-ios-project _client-export-macos _client-export-local _client-export-steam _client-export-ios \
	_client-export-android _client-export-invalid client-export-android-check client-sign-steam client-notarize-check client-notarize steam-upload \
	ui-wireframe ui-wireframe-all ui-preview ui-preview-check \
	run export run-iphone run-ipad run-phone run-tablet run-desktop run-ios \
	export-macos export-local export-steam export-ios export-android export-aab \
	export-macos-local export-macos-dev export-macos-prod \
	export-ios-local export-ios-dev export-ios-prod \
	export-ipad-local export-ipad-dev export-ipad-prod \
	export-android-local export-android-dev export-android-prod

# 本机引擎必须与固定的补丁版本一致，避免用错版本导入或导出。
client-godot-check:
	@[ -n "$(GODOT_INSTALLED_VERSION)" ] || { echo "无法读取 Godot 版本：$(GODOT) --version" >&2; exit 1; }
	@[ "$(GODOT_INSTALLED_VERSION)" = "$(GODOT_VERSION)" ] || { echo "Godot 版本不符：需要 $(GODOT_VERSION)，当前 $(GODOT_INSTALLED_VERSION)" >&2; exit 1; }

# 客户端工程导入与静态边界检查。
# 默认 headless（CPU 压缩）：当前卡面是 high_quality=true 的 BC7，而 Godot 只对
# S3TC/BC6H 走 Betsy GPU 压缩，BC7 只能 CPU，非无头导入没有收益还会弹出编辑器窗口。
# CLIENT_IMPORT_GPU=1 手动切非无头（改用 S3TC/HDR 纹理后才有 GPU 加速）；
# auto 按图形会话自动判断，CI 与无 GUI 环境回落到 headless。
client-import: client-godot-check
	@if [ "$(CLIENT_CACHE_COPY)" = "0" ]; then echo "client-import：CLIENT_CACHE_COPY=0，跳过导入缓存播种"; else $(PYTHON) scripts/client_cache_copy.py --quiet; fi
	@mode="$(CLIENT_IMPORT_GPU)"; \
	case "$$mode" in \
	  auto|1|0) ;; \
	  *) echo "CLIENT_IMPORT_GPU 取值应为 auto、1 或 0" >&2; exit 2 ;; \
	esac; \
	if [ "$$mode" = "auto" ]; then \
	  if [ -n "$$DISPLAY" ] || [ -n "$$WAYLAND_DISPLAY" ] || { command -v launchctl >/dev/null 2>&1 && launchctl print "gui/$$(id -u)" >/dev/null 2>&1; }; then \
	    mode=1; \
	  else \
	    mode=0; \
	  fi; \
	fi; \
	if [ "$$mode" = "1" ]; then \
	  echo "client-import：非无头导入（仅 S3TC/HDR 纹理走 GPU 压缩）"; \
	  snapshot="$$(mktemp)"; cp client/project.godot "$$snapshot" 2>/dev/null || true; \
	  $(GODOT) --path client --import || { echo "非无头导入失败，回退 headless" >&2; $(GODOT) --headless --path client --import; }; \
	  if [ -f "$$snapshot" ] && ! cmp -s "$$snapshot" client/project.godot; then \
	    echo "提示：非无头导入按引擎格式重写了 client/project.godot，提交前请检查 diff" >&2; \
	  fi; \
	  rm -f "$$snapshot"; \
	else \
	  echo "client-import：headless 导入（CPU 压缩）"; \
	  $(GODOT) --headless --path client --import; \
	fi

# 新 worktree 的 Godot 导入缓存不跨目录共享，冷导入会重编全部 BC7/ASTC 纹理。
# client-import 首次在 worktree 中运行时已自动播种（见 scripts/client_cache_copy.py），
# 本目标保留为显式入口，并要求主检出必须已有缓存：缺缓存直接失败。
# 缓存按源图 md5 校验，worktree 分支改过的资源仍会重导。
client-cache-copy:
	$(PYTHON) scripts/client_cache_copy.py --strict

# 单元测试筛选：TESTS=模块名（逗号或空格分隔）只跑对应 unittest，
# 如 make client-check TESTS=test_i18n；指定时跳过 protocol-check、data-check-if-changed 与 client-import。
TESTS ?=
client-check:
	@if [ -n "$(TESTS)" ]; then \
	  for m in $$(echo "$(TESTS)" | tr ',' ' '); do \
	    case "$$m" in tests.*) ;; *) m="tests.$$m" ;; esac; \
	    $(PYTHON) -m unittest "$$m" -v || exit 1; \
	  done; \
	else \
	  $(PYTHON) scripts/run_parallel.py $(if $(JOBS),--jobs $(JOBS),) \
	    "$(MAKE) --no-print-directory protocol-check" \
	    "$(MAKE) --no-print-directory data-check-if-changed" \
	    "$(PYTHON) -m unittest tests.test_client_boundary -v" \
	    "$(PYTHON) -m unittest tests.test_client_style -v" \
	    "$(PYTHON) -m unittest tests.test_i18n -v" && \
	  $(MAKE) --no-print-directory client-import; \
	fi

# 冒烟场景筛选：SMOKE=场景名（逗号或空格分隔，省略 ui_smoke_ 前缀）只跑对应场景，
# 如 make client-smoke SMOKE=combat；缺省跑 client/tests/ui_smoke*.tscn 全部。
SMOKE ?=
client-smoke: client-import
	@mkdir -p $(OUTPUT_LOG_DIR)
	@if [ -n "$(SMOKE)" ]; then \
	  for name in $$(echo "$(SMOKE)" | tr ',' ' '); do \
	    scene="client/tests/ui_smoke_$$name.tscn"; \
	    [ -f "$$scene" ] || { echo "未找到冒烟场景：$$scene" >&2; exit 1; }; \
	    $(CLIENT_CONTENT_ENV) $(CLIENT_LOCALE_ENV) $(CLIENT_SMOKE_SESSION_ENV) $(GODOT) --headless --path client res://tests/ui_smoke_$$name.tscn 2>&1 | tee $(OUTPUT_LOG_DIR)/ui_smoke_$$name.log; \
	    grep -q "UI_SMOKE_OK" $(OUTPUT_LOG_DIR)/ui_smoke_$$name.log || exit 1; \
	    ! grep -q "SCRIPT ERROR" $(OUTPUT_LOG_DIR)/ui_smoke_$$name.log || exit 1; \
	    ! grep -qE "SHADER ERROR|Shader compilation failed" $(OUTPUT_LOG_DIR)/ui_smoke_$$name.log || exit 1; \
	  done; \
	else \
	  for scene in client/tests/ui_smoke*.tscn; do \
	    name=$$(basename $$scene .tscn); \
	    $(CLIENT_CONTENT_ENV) $(CLIENT_LOCALE_ENV) $(CLIENT_SMOKE_SESSION_ENV) $(GODOT) --headless --path client res://tests/$$name.tscn 2>&1 | tee $(OUTPUT_LOG_DIR)/$$name.log; \
	    grep -q "UI_SMOKE_OK" $(OUTPUT_LOG_DIR)/$$name.log || exit 1; \
	    ! grep -q "SCRIPT ERROR" $(OUTPUT_LOG_DIR)/$$name.log || exit 1; \
	    ! grep -qE "SHADER ERROR|Shader compilation failed" $(OUTPUT_LOG_DIR)/$$name.log || exit 1; \
	  done; \
	fi

# 客户端构建环境：local / dev / prod，默认 local。ENV 与 env 等价，同时传且值不同直接失败。
# 默认地址来自 client/generated/build_config.gd 的 SERVER_URLS 表（随仓库提交）；显式传
# CLIENT_DEV_SERVER_URL / CLIENT_PROD_SERVER_URL 可覆盖。prod 默认仍为空，配置前运行或导出
# 直接失败，避免把开发包当正式包。
# 定义放在运行参数之前：client-run 的前置依赖在解析期就要读取 CLIENT_ENV。
CLIENT_DEV_SERVER_URL ?= $(shell $(PYTHON) scripts/gen_build_config.py --print-url dev)
CLIENT_PROD_SERVER_URL ?= $(shell $(PYTHON) scripts/gen_build_config.py --print-url prod)
CLIENT_ENV = $(if $(and $(filter command line environment,$(origin ENV)),$(strip $(ENV))),$(strip $(ENV)),$(if $(and $(filter command line environment,$(origin env)),$(strip $(env))),$(strip $(env)),local))
CLIENT_SERVER_URL = $(if $(filter prod,$(CLIENT_ENV)),$(CLIENT_PROD_SERVER_URL),$(if $(filter dev,$(CLIENT_ENV)),$(CLIENT_DEV_SERVER_URL),))
CLIENT_REQUIRE_SERVER = $(if $(filter prod,$(CLIENT_ENV)),--require-server,$(if $(filter dev,$(CLIENT_ENV)),--require-url,))

# 运行参数：DEVICE 是设备档位（desktop / tablet / phone）或整机预设（iphone / ipad，
# 同时给出验收机横屏尺寸）。WIDTH/HEIGHT 显式传入时覆盖预设尺寸，两者必须同时给出。
# 显式传入 DEVICE 且环境为 local 时默认带上本地服务端与机器人；dev/prod 与不传 DEVICE 时关闭。
WIDTH ?=
HEIGHT ?=
DEVICE ?=
LOCAL_SERVER ?= $(if $(strip $(DEVICE)),$(if $(filter local,$(CLIENT_ENV)),1,0),0)
SIDECAR_DIR ?= $(CURDIR)/server/target/debug

# 平台入口：client-run 支持 macos（编辑器）与 ios（真机）；client-export 支持全部发行平台。
PLATFORM ?= macos
CLIENT_PLATFORM := $(strip $(PLATFORM))
CLIENT_RUN_PLATFORMS := macos ios
CLIENT_EXPORT_PLATFORMS := macos local steam ios android
AAB ?= 0

CLIENT_RUN_DEVICE := $(if $(strip $(DEVICE)),$(strip $(DEVICE)),desktop)
CLIENT_RUN_PROFILE := $(if $(filter iphone,$(CLIENT_RUN_DEVICE)),phone,$(if $(filter ipad,$(CLIENT_RUN_DEVICE)),tablet,$(CLIENT_RUN_DEVICE)))
CLIENT_RUN_WIDTH := $(if $(strip $(WIDTH)),$(strip $(WIDTH)),$(if $(filter iphone,$(CLIENT_RUN_DEVICE)),2622,$(if $(filter ipad,$(CLIENT_RUN_DEVICE)),2360,)))
CLIENT_RUN_HEIGHT := $(if $(strip $(HEIGHT)),$(strip $(HEIGHT)),$(if $(filter iphone,$(CLIENT_RUN_DEVICE)),1206,$(if $(filter ipad,$(CLIENT_RUN_DEVICE)),1640,)))
CLIENT_RUN_TARGET := _client-run-$(if $(filter $(CLIENT_RUN_PLATFORMS),$(CLIENT_PLATFORM)),$(CLIENT_PLATFORM),invalid)
CLIENT_EXPORT_TARGET := _client-export-$(if $(filter $(CLIENT_EXPORT_PLATFORMS),$(CLIENT_PLATFORM)),$(CLIENT_PLATFORM),invalid)

# 桌面客户端统一从这里启动：先导入刷新全局类缓存。新增或改名 class_name
# 脚本后直接跑 Godot 会沿用旧缓存，缺类的脚本编译失败，对局页可能只构建一半。
#   make client-run                                  # 默认 desktop，不启本地服务
#   make client-run DEVICE=iphone                    # 手机档位 + 验收尺寸 + 本地服务
#   make client-run DEVICE=ipad LOCAL_SERVER=0       # 平板尺寸，不启本地服务
#   make client-run WIDTH=960 HEIGHT=540             # 自定义窗口
#   make client-run PLATFORM=ios                     # 真机安装运行
#   make run-desktop-dev                             # 桌面编辑器连开发服
#   make run-ios-ipad-dev                            # 导出并安装到 iPad，连开发服
client-run: client-run-platform-check client-run-check $(CLIENT_RUN_TARGET)

client-run-platform-check:
	@$(if $(filter $(CLIENT_RUN_PLATFORMS),$(CLIENT_PLATFORM)),,$(error client-run 的 PLATFORM 只能是 macos / ios，收到：$(CLIENT_PLATFORM)))

client-run-check:
	@$(if $(filter desktop iphone ipad phone tablet,$(CLIENT_RUN_DEVICE)),,$(error DEVICE 只能是 desktop / iphone / ipad / phone / tablet，收到：$(CLIENT_RUN_DEVICE)))
	@$(if $(filter 0 1,$(LOCAL_SERVER)),,$(error LOCAL_SERVER 只能是 0 或 1，收到：$(LOCAL_SERVER)))
	@$(if $(strip $(WIDTH)),$(if $(strip $(HEIGHT)),,$(error WIDTH 与 HEIGHT 需同时传入正整数)),$(if $(strip $(HEIGHT)),$(error WIDTH 与 HEIGHT 需同时传入正整数),))

# 编辑器运行接受 ENV：启动前写入当前环境、地址与构建元数据，退出后由 EXIT trap 恢复提交版，
# 上一次中断残留的临时配置也会被覆盖。local 写空地址并回落本机；dev/prod 默认不启本地服务端。
_client-run-macos: client-env-check client-import $(if $(filter 1,$(LOCAL_SERVER)),server-build)
	@set -e; \
	env="$(CLIENT_ENV)"; \
	$(CLIENT_BACKUP_CONFIG); \
	SERVER_URL="$(CLIENT_SERVER_URL)" STEAM_APP_ID="" BUILD_ENV="$$env" BUILD_TIME="$(CLIENT_BUILD_TIME)" $(PYTHON) scripts/gen_build_config.py $(CLIENT_REQUIRE_SERVER); \
	w="$(CLIENT_RUN_WIDTH)"; h="$(CLIENT_RUN_HEIGHT)"; \
	if [ -n "$$w" ] || [ -n "$$h" ]; then \
	  case "$$w" in ''|*[!0-9]*) echo "WIDTH 与 HEIGHT 需同时传入正整数：make client-run WIDTH=960 HEIGHT=540" >&2; exit 1 ;; esac; \
	  case "$$h" in ''|*[!0-9]*) echo "WIDTH 与 HEIGHT 需同时传入正整数：make client-run WIDTH=960 HEIGHT=540" >&2; exit 1 ;; esac; \
	  [ "$$w" -gt 0 ] && [ "$$h" -gt 0 ] || { echo "WIDTH 与 HEIGHT 需同时传入正整数：make client-run WIDTH=960 HEIGHT=540" >&2; exit 1; }; \
	  CIVILIZATION_LOCAL_SERVER="$(LOCAL_SERVER)" CIVILIZATION_LOCAL_SERVER_DIR="$(SIDECAR_DIR)" \
	    CIVILIZATION_WINDOW_SIZE="$(CLIENT_RUN_WIDTH)x$(CLIENT_RUN_HEIGHT)" CIVILIZATION_DEVICE="$(CLIENT_RUN_PROFILE)" $(GODOT) --path client; \
	else \
	  CIVILIZATION_LOCAL_SERVER="$(LOCAL_SERVER)" CIVILIZATION_LOCAL_SERVER_DIR="$(SIDECAR_DIR)" \
	    CIVILIZATION_DEVICE="$(CLIENT_RUN_PROFILE)" $(GODOT) --path client; \
	fi

# 真机联调默认走 local：空配置，客户端按移动端回落开发机局域网地址。
# 环境由 ENV 指定；设备类型交给 ios_run.sh 自动选已连接的同类型设备。
# 构建号只算一次并透传给导出：导出期间 HEAD 前移时，安装仍找导出那一次的目录。
client-run-ios-check:
	@$(if $(filter iphone ipad,$(IOS_DEVICE_TYPE)),,$(error IOS_DEVICE_TYPE 只能是 iphone / ipad，收到：$(IOS_DEVICE_TYPE)))

_client-run-ios: client-run-ios-check
	@set -e; \
	id=$$($(CLIENT_BUILD_INFO) id --env "$(CLIENT_ENV)" --watch client); \
	CLIENT_IOS_BUILD_ID="$$id" $(CLIENT_NESTED_MAKE) --no-print-directory client-export PLATFORM=ios ENV="$(CLIENT_ENV)"; \
	IOS_APP="$(CURDIR)/$(CLIENT_BUILD_DIR)/ios/$$id/build/Build/Products/Release-iphoneos/Civilization.app" \
	IOS_DEVICE="$(IOS_DEVICE)" IOS_DEVICE_TYPE="$(IOS_DEVICE_TYPE)" IOS_LAUNCH="$(IOS_LAUNCH)" \
	bash scripts/ios_run.sh

_client-run-invalid:
	@exit 2

# 页面线框图：无头装载真实场景解算布局，导出 SVG 与 PNG 到 output/wireframes/。
# PAGE 取 client/pages 下的页面名（gallery、room 等）；PAGES 传逗号分隔的页面列表；
# ALL=1 生成全部；DEVICE=phone 出手机档位。
PAGE ?=
PAGES ?=

ui-wireframe: client-import
	@if [ -z "$(PAGE)" ] && [ -z "$(PAGES)" ] && [ "$(ALL)" != "1" ]; then \
	  echo "用法：make ui-wireframe PAGE=gallery [DEVICE=phone]，PAGES=gallery,login，或 ALL=1" >&2; \
	  exit 1; \
	fi
	$(CLIENT_CONTENT_ENV) $(CLIENT_LOCALE_ENV) $(CLIENT_PREVIEW_SESSION_ENV) $(PYTHON) scripts/ui_wireframe.py --godot "$(GODOT)" \
		$(if $(PAGE),--page $(PAGE),) $(if $(PAGES),--pages $(PAGES),) $(if $(ALL),--all,) $(if $(DEVICE),--device $(DEVICE),)

# 全平台线框图：desktop / tablet / phone 三档全页面依次生成。
ui-wireframe-all: client-import
	@for device in desktop tablet phone; do \
	  $(MAKE) --no-print-directory ui-wireframe ALL=1 DEVICE=$$device || exit 1; \
	done

# 运行态视图预览：真实窗口装载页面/场景并注入夹具；不截图，窗口保持打开。
# PAGE 取 client/pages 下的页面名；SCENE 直接给 res:// 场景；FOCUS 高亮同名子节点；
# FOCUS_PATH 指定节点路径；FIXTURE=game 注入八人对局视图；SETUP 指定自定义构建脚本；
# DEVICE=phone 切手机档位；EXPECT=SeatRow=8 断言节点数量（配合 ui-preview-check）。
SCENE ?=
FOCUS ?=
FOCUS_PATH ?=
FIXTURE ?=
SETUP ?=
EXPECT ?=
PREVIEW_FRAMES ?= 12

ui-preview: client-import
	@if [ -z "$(PAGE)" ] && [ -z "$(SCENE)" ] && [ -z "$(SETUP)" ]; then \
	  echo "用法：make ui-preview PAGE=game [FOCUS=PlayersPanel] [FIXTURE=game] [DEVICE=phone]" >&2; \
	  echo "      make ui-preview SCENE=res://pages/game/game.tscn；组件用 SETUP=res://tests/previews/xxx.gd" >&2; \
	  exit 1; \
	fi
	$(CLIENT_CONTENT_ENV) $(CLIENT_LOCALE_ENV) $(CLIENT_PREVIEW_SESSION_ENV) $(GODOT) --path client res://tests/view_preview.tscn -- \
		$(if $(PAGE),--preview-page=$(PAGE),) \
		$(if $(SCENE),--preview-scene=$(SCENE),) \
		$(if $(FOCUS),--preview-focus=$(FOCUS),) \
		$(if $(FOCUS_PATH),--preview-focus-path=$(FOCUS_PATH),) \
		$(if $(FIXTURE),--preview-fixture=$(FIXTURE),) \
		$(if $(SETUP),--preview-setup=$(SETUP),) \
		$(if $(DEVICE),--preview-device=$(DEVICE),) \
		$(if $(EXPECT),--preview-expect=$(EXPECT),) \
		--preview-frames=$(PREVIEW_FRAMES)

# 预览自检：窗口自动退出，按 VIEW_PREVIEW_* 日志判定；只用于本机 GUI 冒烟，不接入 CI。
ui-preview-check: client-import
	@if [ -z "$(PAGE)" ] && [ -z "$(SCENE)" ] && [ -z "$(SETUP)" ]; then \
	  echo "用法：make ui-preview-check PAGE=game FOCUS=PlayersPanel EXPECT=SeatRow=8" >&2; \
	  exit 1; \
	fi
	@mkdir -p $(OUTPUT_LOG_DIR)
	@$(CLIENT_CONTENT_ENV) $(CLIENT_LOCALE_ENV) $(CLIENT_PREVIEW_SESSION_ENV) $(GODOT) --path client --quit-after 900 res://tests/view_preview.tscn -- \
		$(if $(PAGE),--preview-page=$(PAGE),) \
		$(if $(SCENE),--preview-scene=$(SCENE),) \
		$(if $(FOCUS),--preview-focus=$(FOCUS),) \
		$(if $(FOCUS_PATH),--preview-focus-path=$(FOCUS_PATH),) \
		$(if $(FIXTURE),--preview-fixture=$(FIXTURE),) \
		$(if $(SETUP),--preview-setup=$(SETUP),) \
		$(if $(DEVICE),--preview-device=$(DEVICE),) \
		$(if $(EXPECT),--preview-expect=$(EXPECT),) \
		--preview-frames=$(PREVIEW_FRAMES) --preview-quit 2>&1 | tee $(OUTPUT_LOG_DIR)/ui_preview.log
	@grep -q "VIEW_PREVIEW_OK" $(OUTPUT_LOG_DIR)/ui_preview.log
	@! grep -qE "VIEW_PREVIEW_FAIL|SCRIPT ERROR" $(OUTPUT_LOG_DIR)/ui_preview.log

# macOS 导出模板：目录按固定的 Godot 版本隔离，缺失时下载官方 tpz 并只拷贝其中的 templates/。
client-export-templates: client-godot-check
	@[ "$$(uname -s)" = "Darwin" ] || { echo "client-export-templates 仅支持 macOS（当前 $$(uname -s)）" >&2; exit 1; }
	@if [ -d "$(GODOT_TEMPLATE_DIR)" ] && [ -n "$$(ls -A "$(GODOT_TEMPLATE_DIR)" 2>/dev/null)" ]; then \
	  echo "导出模板已存在：$(GODOT_TEMPLATE_DIR)"; \
	else \
	  url="https://github.com/godotengine/godot/releases/download/$(GODOT_VERSION)-stable/Godot_v$(GODOT_VERSION)-stable_export_templates.tpz"; \
	  tmp="$$(mktemp -d)"; \
	  trap 'rm -rf "$$tmp"' EXIT; \
	  echo "下载导出模板：$$url"; \
	  curl -fL --retry 3 --progress-bar -o "$$tmp/templates.tpz" "$$url" || { echo "导出模板下载失败：$$url" >&2; exit 1; }; \
	  mkdir -p "$$tmp/unpacked" "$(GODOT_TEMPLATE_DIR)"; \
	  ditto -x -k "$$tmp/templates.tpz" "$$tmp/unpacked" || { echo "导出模板解压失败" >&2; exit 1; }; \
	  cp -R "$$tmp/unpacked/templates/." "$(GODOT_TEMPLATE_DIR)/" || { echo "导出模板复制失败" >&2; exit 1; }; \
	  echo "导出模板已安装：$(GODOT_TEMPLATE_DIR)"; \
	fi

client-env-check:
	@$(if $(and $(filter command line environment,$(origin ENV)),$(filter command line environment,$(origin env)),$(strip $(ENV)),$(strip $(env))),$(if $(filter $(strip $(ENV)),$(strip $(env))),,$(error ENV 与 env 不能同时传不同值：ENV=$(ENV) env=$(env))),)
	@$(if $(filter local dev prod,$(CLIENT_ENV)),,$(error 客户端构建 ENV 只能是 local / dev / prod，收到：$(CLIENT_ENV)))
	@$(if $(filter dev,$(CLIENT_ENV)),$(if $(strip $(CLIENT_DEV_SERVER_URL)),,$(error ENV=dev 需要 CLIENT_DEV_SERVER_URL（ws:// 或 wss://...），当前为空)),)
	@$(if $(filter prod,$(CLIENT_ENV)),$(if $(strip $(CLIENT_PROD_SERVER_URL)),,$(error ENV=prod 需要 CLIENT_PROD_SERVER_URL=wss://...，当前为空)),)

# 构建配置的临时改写与恢复：所有导出共用，失败由 EXIT trap 兜底。
CLIENT_BACKUP_CONFIG = backup=$$(mktemp); cp client/generated/build_config.gd "$$backup"; trap 'cp "$$backup" client/generated/build_config.gd; rm -f "$$backup"' EXIT
CLIENT_RESTORE_CONFIG = cp "$$backup" client/generated/build_config.gd; rm -f "$$backup"; trap - EXIT

# 导出入口：PLATFORM 选择平台，ENV 选择服务端地址；产物统一放 output/client/，
# 文件名带平台与构建号，源码与配置未变时直接复用已导出的产物。
#   make client-export                          # macOS .app + zip（默认 PLATFORM=macos）
#   make client-export PLATFORM=local           # 内嵌 room-service 的本地调试包
#   make client-export PLATFORM=steam SERVER_URL=wss://... STEAM_APP_ID=...
#   make client-export PLATFORM=ios ENV=dev
#   make client-export PLATFORM=android ENV=dev
#   make client-export PLATFORM=android AAB=1 ENV=dev
client-export: client-export-platform-check $(CLIENT_EXPORT_TARGET)

client-export-platform-check:
	@$(if $(filter $(CLIENT_EXPORT_PLATFORMS),$(CLIENT_PLATFORM)),,$(error client-export 的 PLATFORM 只能是 macos / local / steam / ios / android，收到：$(CLIENT_PLATFORM)))
	@$(if $(filter local steam,$(CLIENT_PLATFORM)),$(if $(filter command line environment,$(origin ENV))$(filter command line environment,$(origin env)),$(error PLATFORM=$(CLIENT_PLATFORM) 不支持 ENV：local 始终使用空配置，steam 请用 SERVER_URL),))

_client-export-invalid:
	@exit 2

# 未签名 Universal .app 与 zip 产物。Gatekeeper 放行方式见 docs/current/technical/client/client.md。
# 命中戳记时直接复用同名产物；戳记先写产物清单，再嵌进 .app 的 Resources，最后打包 zip。
_client-export-macos: client-env-check client-export-templates client-import
	@[ "$$(uname -s)" = "Darwin" ] || { echo "client-export PLATFORM=macos 仅支持 macOS（当前 $$(uname -s)）" >&2; exit 1; }
	@set -e; \
	env="$(CLIENT_ENV)"; \
	id=$$($(CLIENT_BUILD_INFO) id --env "$$env" --watch client); \
	app="$(CLIENT_OUTPUT_DIR)/Civilization-macos-$$id.app"; \
	zip="$(CLIENT_OUTPUT_DIR)/Civilization-macos-$$id.zip"; \
	stamp="$(CLIENT_STAMP_DIR)/Civilization-macos-$$id.json"; \
	if $(CLIENT_BUILD_INFO) reuse --stamp "$$stamp" --platform macos --env "$$env" --id "$$id" \
	     --watch client --artifact "$$app/Contents/MacOS/Civilization" --artifact "$$zip" \
	     --server-url "$(CLIENT_SERVER_URL)" --godot-version "$(GODOT_VERSION)"; then \
	  echo "复用 macOS 产物：$$zip"; \
	  $(CLIENT_BUILD_INFO) prune --platform macos --id "$$id"; \
	  exit 0; \
	fi; \
	$(CLIENT_BACKUP_CONFIG); \
	SERVER_URL="$(CLIENT_SERVER_URL)" STEAM_APP_ID="" BUILD_ENV="$$env" BUILD_TIME="$(CLIENT_BUILD_TIME)" $(PYTHON) scripts/gen_build_config.py $(CLIENT_REQUIRE_SERVER); \
	mkdir -p "$(CLIENT_OUTPUT_DIR)"; \
	rm -rf "$$app" "$$zip"; \
	"$(GODOT)" --headless --path client --export-release "macOS" "$(CURDIR)/$$app"; \
	$(CLIENT_RESTORE_CONFIG); \
	test -x "$$app/Contents/MacOS/Civilization"; \
	$(CLIENT_BUILD_INFO) stamp --stamp "$$stamp" --platform macos --env "$$env" --id "$$id" \
	  --watch client --artifact "$$app/Contents/MacOS/Civilization" --artifact "$$zip" \
	  --server-url "$(CLIENT_SERVER_URL)" --godot-version "$(GODOT_VERSION)"; \
	mkdir -p "$$app/Contents/Resources"; \
	cp "$$stamp" "$$app/Contents/Resources/build-stamp.json"; \
	ditto -c -k --sequesterRsrc --keepParent "$$app" "$$zip"; \
	test -f "$$zip"; \
	$(CLIENT_BUILD_INFO) prune --platform macos --id "$$id"; \
	echo "macOS 产物：$$zip"

# 本地调试包：启用 embedded_server 特性，内嵌 room-service 与 sim，只用于本机自测。
# 复用判定把 server/ 也纳入指纹：sidecar 重新构建后旧产物不能再复用。
_client-export-local: client-export-templates client-import server-build
	@[ "$$(uname -s)" = "Darwin" ] || { echo "client-export PLATFORM=local 仅支持 macOS（当前 $$(uname -s)）" >&2; exit 1; }
	@set -e; \
	id=$$($(CLIENT_BUILD_INFO) id --env local --watch client --watch server); \
	app="$(CLIENT_OUTPUT_DIR)/Civilization-local-$$id.app"; \
	stamp="$(CLIENT_STAMP_DIR)/Civilization-local-$$id.json"; \
	if $(CLIENT_BUILD_INFO) reuse --stamp "$$stamp" --platform local --env local --id "$$id" \
	     --watch client --watch server --artifact "$$app/Contents/MacOS/Civilization" \
	     --artifact "$$app/Contents/MacOS/room-service" --artifact "$$app/Contents/MacOS/sim" \
	     --server-url "" --godot-version "$(GODOT_VERSION)"; then \
	  echo "复用本地调试产物：$$app"; \
	  $(CLIENT_BUILD_INFO) prune --platform local --id "$$id"; \
	  exit 0; \
	fi; \
	$(CLIENT_BACKUP_CONFIG); \
	SERVER_URL="" STEAM_APP_ID="" BUILD_ENV="local" BUILD_TIME="$(CLIENT_BUILD_TIME)" $(PYTHON) scripts/gen_build_config.py; \
	mkdir -p "$(CLIENT_OUTPUT_DIR)"; \
	rm -rf "$$app"; \
	"$(GODOT)" --headless --path client --export-debug "macOS Local Debug" "$(CURDIR)/$$app"; \
	$(CLIENT_RESTORE_CONFIG); \
	test -x "$$app/Contents/MacOS/Civilization"; \
	cp server/target/debug/room-service server/target/debug/sim "$$app/Contents/MacOS/"; \
	chmod +x "$$app/Contents/MacOS/room-service" "$$app/Contents/MacOS/sim"; \
	test -x "$$app/Contents/MacOS/room-service"; \
	test -x "$$app/Contents/MacOS/sim"; \
	$(CLIENT_BUILD_INFO) stamp --stamp "$$stamp" --platform local --env local --id "$$id" \
	  --watch client --watch server --artifact "$$app/Contents/MacOS/Civilization" \
	  --artifact "$$app/Contents/MacOS/room-service" --artifact "$$app/Contents/MacOS/sim" \
	  --server-url "" --godot-version "$(GODOT_VERSION)"; \
	mkdir -p "$$app/Contents/Resources"; \
	cp "$$stamp" "$$app/Contents/Resources/build-stamp.json"; \
	$(CLIENT_BUILD_INFO) prune --platform local --id "$$id"; \
	echo "本地调试产物：$$app"

# Steam 发行构建参数：SERVER_URL 必须是 wss://，STEAM_APP_ID 为 Steamworks App ID。
SERVER_URL ?=
STEAM_APP_ID ?=
STEAM_DEPOT_ID ?=
STEAM_USER ?=
STEAM_OUTPUT ?= $(CLIENT_OUTPUT_DIR)
STEAM_CMD ?= steamcmd
CODESIGN_IDENTITY ?=
NOTARY_PROFILE ?=

# Steam 发行构建：临时写入发布配置后导出，退出时恢复仓库内的空配置。
# 复用判定同时比对 SERVER_URL 与 STEAM_APP_ID，换渠道参数一定重建。
# 校验产物内的 libsteam_api.dylib 同时包含 x86_64 与 arm64，避免产出不可用的 universal 包。
_client-export-steam: client-export-templates client-import
	@[ "$$(uname -s)" = "Darwin" ] || { echo "client-export PLATFORM=steam 仅支持 macOS（当前 $$(uname -s)）" >&2; exit 1; }
	@set -e; \
	id=$$($(CLIENT_BUILD_INFO) id --env steam --watch client); \
	app="$(STEAM_OUTPUT)/Civilization-steam-$$id.app"; \
	stamp="$(CLIENT_STAMP_DIR)/Civilization-steam-$$id.json"; \
	if $(CLIENT_BUILD_INFO) reuse --stamp "$$stamp" --platform steam --env steam --id "$$id" \
	     --watch client --artifact "$$app/Contents/MacOS/Civilization" \
	     --server-url "$(SERVER_URL)" --steam-app-id "$(STEAM_APP_ID)" --godot-version "$(GODOT_VERSION)"; then \
	  echo "复用 Steam 产物：$$app"; \
	  $(CLIENT_BUILD_INFO) prune --platform steam --output-dir "$(STEAM_OUTPUT)" --id "$$id"; \
	  exit 0; \
	fi; \
	$(CLIENT_BACKUP_CONFIG); \
	SERVER_URL="$(SERVER_URL)" STEAM_APP_ID="$(STEAM_APP_ID)" BUILD_ENV="steam" BUILD_TIME="$(CLIENT_BUILD_TIME)" $(PYTHON) scripts/gen_build_config.py --require; \
	mkdir -p "$(STEAM_OUTPUT)"; \
	rm -rf "$$app"; \
	"$(GODOT)" --headless --path client --export-release "Steam" "$(CURDIR)/$$app"; \
	$(CLIENT_RESTORE_CONFIG); \
	test -x "$$app/Contents/MacOS/Civilization"; \
	lib="$$app/Contents/Frameworks/libsteam_api.dylib"; \
	[ -f "$$lib" ] || { echo "缺少 libsteam_api.dylib：$$lib" >&2; exit 1; }; \
	archs="$$(lipo -info "$$lib")"; \
	echo "$$archs"; \
	case "$$archs" in \
	  *x86_64*arm64*|*arm64*x86_64*) ;; \
	  *) echo "libsteam_api.dylib 必须是 universal（x86_64 + arm64）" >&2; exit 1 ;; \
	esac; \
	$(CLIENT_BUILD_INFO) stamp --stamp "$$stamp" --platform steam --env steam --id "$$id" \
	  --watch client --artifact "$$app/Contents/MacOS/Civilization" \
	  --server-url "$(SERVER_URL)" --steam-app-id "$(STEAM_APP_ID)" --godot-version "$(GODOT_VERSION)"; \
	mkdir -p "$$app/Contents/Resources"; \
	cp "$$stamp" "$$app/Contents/Resources/build-stamp.json"; \
	$(CLIENT_BUILD_INFO) prune --platform steam --output-dir "$(STEAM_OUTPUT)" --id "$$id"; \
	echo "Steam 产物：$$app"

# Steam 包签名：先签嵌套 dylib（Steam 覆盖层由 Steam 客户端注入，需关闭库校验），
# 再签 .app 并打包 zip；只签名不公证，供公证入口与免公证分发复用。
client-sign-steam:
	@[ "$$(uname -s)" = "Darwin" ] || { echo "client-sign-steam 仅支持 macOS（当前 $$(uname -s)）" >&2; exit 1; }
	@id=$$($(CLIENT_BUILD_INFO) id --env steam --watch client); \
	app="$(STEAM_OUTPUT)/Civilization-steam-$$id.app"; \
	zip="$(STEAM_OUTPUT)/Civilization-steam-$$id.zip"; \
	[ -d "$$app" ] || { echo "缺少 $$app，先运行 make client-export PLATFORM=steam" >&2; exit 1; }; \
	[ -n "$(CODESIGN_IDENTITY)" ] || { echo "需要 CODESIGN_IDENTITY，例如 'Developer ID Application: 名称 (TEAMID)'" >&2; exit 1; }; \
	set -e; \
	for lib in "$$app/Contents/Frameworks/"*.dylib; do \
	  codesign --force --timestamp --options runtime --sign "$(CODESIGN_IDENTITY)" "$$lib"; \
	done; \
	codesign --force --timestamp --options runtime \
	  --entitlements deploy/steam/entitlements.plist \
	  --sign "$(CODESIGN_IDENTITY)" "$$app"; \
	codesign --verify --deep --strict --verbose=2 "$$app"; \
	rm -f "$$zip"; \
	ditto -c -k --sequesterRsrc --keepParent "$$app" "$$zip"; \
	echo "已签名：$$app"; \
	echo "已打包：$$zip"

# 公证前置：只检查 NOTARY_PROFILE，先于签名执行；缺失时不留已签名未 staple 的产物。
client-notarize-check:
	@[ -n "$(NOTARY_PROFILE)" ] || { echo "需要 NOTARY_PROFILE（用 xcrun notarytool store-credentials 创建）" >&2; exit 1; }

# 签名与公证：先过 client-notarize-check，再依赖 client-sign-steam 的签名产物，
# 提交 notarytool 并 staple 票据，最后交给 Gatekeeper 复核。产物与上次导出同号同环境。
# .NOTPARALLEL：避免 -j 下检查与签名并行，检查失败时仍先完成了签名。
.NOTPARALLEL: client-notarize
client-notarize: client-notarize-check client-sign-steam
	@[ "$$(uname -s)" = "Darwin" ] || { echo "client-notarize 仅支持 macOS（当前 $$(uname -s)）" >&2; exit 1; }
	@id=$$($(CLIENT_BUILD_INFO) id --env steam --watch client); \
	app="$(STEAM_OUTPUT)/Civilization-steam-$$id.app"; \
	zip="$(STEAM_OUTPUT)/Civilization-steam-$$id.zip"; \
	set -e; \
	xcrun notarytool submit "$$zip" --keychain-profile "$(NOTARY_PROFILE)" --wait; \
	xcrun stapler staple "$$app"; \
	xcrun stapler validate "$$app"; \
	spctl -a -vv -t exec "$$app"; \
	echo "签名与公证完成：$$app"

# 上传到 Steam：用 deploy/steam 的 VDF 模板渲染到输出目录，内容根指向已签名的 .app。
# steamcmd 的密码由交互输入，不写入仓库或命令行。
steam-upload:
	@[ -n "$(STEAM_APP_ID)" ] || { echo "需要 STEAM_APP_ID" >&2; exit 1; }
	@[ -n "$(STEAM_DEPOT_ID)" ] || { echo "需要 STEAM_DEPOT_ID" >&2; exit 1; }
	@[ -n "$(STEAM_USER)" ] || { echo "需要 STEAM_USER" >&2; exit 1; }
	@id=$$($(CLIENT_BUILD_INFO) id --env steam --watch client); \
	app="$(STEAM_OUTPUT)/Civilization-steam-$$id.app"; \
	[ -d "$$app" ] || { echo "缺少 $$app，先运行 make client-export PLATFORM=steam" >&2; exit 1; }; \
	codesign --verify --deep --strict "$$app" 2>/dev/null || { echo "产物未签名或签名无效，先运行 make client-sign-steam 或 make client-notarize" >&2; exit 1; }; \
	mkdir -p "$(STEAM_OUTPUT)/build"; \
	sed -e 's|__APP_ID__|$(STEAM_APP_ID)|g' -e 's|__DEPOT_ID__|$(STEAM_DEPOT_ID)|g' \
	  -e "s|__APP_NAME__|Civilization-steam-$$id.app|g" \
	  -e 's|__CONTENT_ROOT__|$(CURDIR)/$(STEAM_OUTPUT)|g' \
	  -e 's|__BUILD_OUTPUT__|$(CURDIR)/$(STEAM_OUTPUT)/build|g' \
	  deploy/steam/app_build.vdf > "$(STEAM_OUTPUT)/app_build.vdf"; \
	sed -e 's|__DEPOT_ID__|$(STEAM_DEPOT_ID)|g' \
	  -e "s|__APP_NAME__|Civilization-steam-$$id.app|g" \
	  -e 's|__CONTENT_ROOT__|$(CURDIR)/$(STEAM_OUTPUT)|g' \
	  deploy/steam/depot_build.vdf > "$(STEAM_OUTPUT)/depot_build.vdf"; \
	$(STEAM_CMD) +login "$(STEAM_USER)" +run_app_build "$(CURDIR)/$(STEAM_OUTPUT)/app_build.vdf" +quit

# iOS 真机开发签名包：先导出 Xcode 工程，再由 xcodebuild 自动签名并打包 .ipa。
# 需要 Xcode 已登录 Apple 团队 Q62EFJPV3C，且目标真机已登记；否则 xcodebuild 失败。
# 中间产物在 output/client/build/ios/<构建号>/，最终 ipa 在 output/client/；
# 同一源码状态重复执行只校验戳记并复用，不重跑导入、Godot 导出与 xcodebuild。
# 导入不放进前置依赖：复用命中时完全跳过，make run-ios-* 直接安装已有产物。
# 嵌套 make 用变量间接引用 $(MAKE)：这条配方后面还跟着真实导出，直接写 $(MAKE) 会被
# make 当作递归调用，在 `make -n` 下整行执行，真的跑起 Godot 导出与 xcodebuild。
CLIENT_NESTED_MAKE := $(MAKE)

# 只导出 iOS Xcode 工程，不签名、不打包 ipa、不写戳记；供 xcodebuild 与 fastlane 复用。
# 工程已存在时默认复用目录，保证与 _client-export-ios 使用同一构建号；构建号不含工作区
# 内容指纹与 CLIENT_*_SERVER_URL，发布时必须 FORCE=1 无条件重导出，避免发旧内容/旧地址。
FORCE ?=

client-export-ios-project: client-env-check client-export-templates
	@[ "$$(uname -s)" = "Darwin" ] || { echo "client-export-ios-project 仅支持 macOS（当前 $$(uname -s)）" >&2; exit 1; }
	@[ -f "$(GODOT_TEMPLATE_DIR)/ios.zip" ] || { echo "缺少 iOS 导出模板：$(GODOT_TEMPLATE_DIR)/ios.zip" >&2; exit 1; }
	@set -e; \
	env="$(CLIENT_ENV)"; \
	id=$$($(CLIENT_BUILD_INFO) id --env "$$env" --watch client); \
	work="$(CLIENT_BUILD_DIR)/ios/$$id"; \
	if [ "$(FORCE)" != "1" ] && [ -d "$$work/Civilization.xcodeproj" ]; then \
	  echo "iOS 工程：$$work/Civilization.xcodeproj"; exit 0; \
	fi; \
	$(CLIENT_NESTED_MAKE) --no-print-directory client-import; \
	$(CLIENT_BACKUP_CONFIG); \
	SERVER_URL="$(CLIENT_SERVER_URL)" STEAM_APP_ID="" BUILD_ENV="$$env" BUILD_TIME="$(CLIENT_BUILD_TIME)" $(PYTHON) scripts/gen_build_config.py $(CLIENT_REQUIRE_SERVER); \
	rm -rf "$$work"; \
	mkdir -p "$$work"; \
	"$(GODOT)" --headless --path client --export-release "iOS" "$(CURDIR)/$$work/Civilization.xcodeproj"; \
	$(CLIENT_RESTORE_CONFIG); \
	test -d "$$work/Civilization.xcodeproj"; \
	echo "iOS 工程：$$work/Civilization.xcodeproj"

_client-export-ios: client-env-check client-export-templates
	@[ "$$(uname -s)" = "Darwin" ] || { echo "client-export PLATFORM=ios 仅支持 macOS（当前 $$(uname -s)）" >&2; exit 1; }
	@[ -f "$(GODOT_TEMPLATE_DIR)/ios.zip" ] || { echo "缺少 iOS 导出模板：$(GODOT_TEMPLATE_DIR)/ios.zip" >&2; exit 1; }
	@set -e; \
	env="$(CLIENT_ENV)"; \
	id="$${CLIENT_IOS_BUILD_ID:-$$($(CLIENT_BUILD_INFO) id --env "$$env" --watch client)}"; \
	work="$(CLIENT_BUILD_DIR)/ios/$$id"; \
	app="$$work/build/Build/Products/Release-iphoneos/Civilization.app"; \
	ipa="$(CLIENT_OUTPUT_DIR)/Civilization-ios-$$id.ipa"; \
	stamp="$(CLIENT_STAMP_DIR)/Civilization-ios-$$id.json"; \
	if $(CLIENT_BUILD_INFO) reuse --stamp "$$stamp" --platform ios --env "$$env" --id "$$id" \
	     --watch client --artifact "$$app/Info.plist" --artifact "$$ipa" \
	     --server-url "$(CLIENT_SERVER_URL)" --godot-version "$(GODOT_VERSION)"; then \
	  echo "复用 iOS 产物：$$ipa"; \
	  $(CLIENT_BUILD_INFO) prune --platform ios --id "$$id"; \
	  exit 0; \
	fi; \
	$(CLIENT_NESTED_MAKE) --no-print-directory client-import; \
	$(CLIENT_BACKUP_CONFIG); \
	SERVER_URL="$(CLIENT_SERVER_URL)" STEAM_APP_ID="" BUILD_ENV="$$env" BUILD_TIME="$(CLIENT_BUILD_TIME)" $(PYTHON) scripts/gen_build_config.py $(CLIENT_REQUIRE_SERVER); \
	mkdir -p "$(CLIENT_OUTPUT_DIR)"; \
	rm -rf "$$work"; \
	mkdir -p "$$work"; \
	"$(GODOT)" --headless --path client --export-release "iOS" "$(CURDIR)/$$work/Civilization.xcodeproj"; \
	$(CLIENT_RESTORE_CONFIG); \
	test -d "$$work/Civilization.xcodeproj"; \
	xcodebuild -project "$$work/Civilization.xcodeproj" -scheme Civilization -configuration Release \
	  -sdk iphoneos -destination 'generic/platform=iOS' -allowProvisioningUpdates \
	  -derivedDataPath "$$work/build" build; \
	test -d "$$app"; \
	$(CLIENT_BUILD_INFO) stamp --stamp "$$stamp" --platform ios --env "$$env" --id "$$id" \
	  --watch client --artifact "$$app/Info.plist" --artifact "$$ipa" \
	  --server-url "$(CLIENT_SERVER_URL)" --godot-version "$(GODOT_VERSION)"; \
	cp "$$stamp" "$$app/build-stamp.json"; \
	mkdir -p "$$work/Payload"; \
	ditto "$$app" "$$work/Payload/Civilization.app"; \
	ditto -c -k --sequesterRsrc --keepParent "$$work/Payload" "$$ipa"; \
	test -f "$$ipa"; \
	$(CLIENT_BUILD_INFO) prune --platform ios --id "$$id"; \
	echo "iOS 产物：$$ipa"

# iOS 真机开发运行：导出并签名后安装到设备并启动。
# 默认取第一台已连接的 iPhone；IOS_DEVICE_TYPE 取 iphone / ipad 切换设备类型，
# IOS_DEVICE 用设备名或 UDID 指定具体设备，IOS_LAUNCH=0 只安装。
IOS_DEVICE ?=
IOS_DEVICE_TYPE ?= iphone
IOS_LAUNCH ?= 1

# Android 签名参数只从环境变量读取：keystore 与口令不入库，也不写进命令行；
# 仓库根 .env（已忽略提交）存在时由导出目标自动加载，见 _client-export-android。
ANDROID_KEYSTORE_PATH ?=
ANDROID_KEYSTORE_USER ?=
ANDROID_KEYSTORE_PASSWORD ?=
# Google Play 发布时由 release-android-internal 传入；>0 时构建号追加 vc<N>。
ANDROID_VERSION_CODE ?=
ANDROID_OUTPUT ?= $(CLIENT_BUILD_DIR)/android
export ANDROID_KEYSTORE_PATH ANDROID_KEYSTORE_USER ANDROID_KEYSTORE_PASSWORD ANDROID_VERSION_CODE
# Android APK 导出后自动同步到 satori 公网发布目录，见 scripts/android_publish.sh；
# AAB 只上架不发布，ANDROID_PUBLISH=0 可只构建不同步。
ANDROID_PUBLISH ?= 1
ANDROID_PUBLISH_HOST ?= root@satori.host
ANDROID_PUBLISH_DIR ?= /var/www/civilization.satori.host/releases/android
export ANDROID_PUBLISH ANDROID_PUBLISH_HOST ANDROID_PUBLISH_DIR

client-export-android-check:
	@$(if $(filter 0 1,$(AAB)),,$(error AAB 只能是 0 或 1，收到：$(AAB)))
	@case "$(ANDROID_VERSION_CODE)" in \
	  "") ;; \
	  0*|*[!0-9]*) echo "ANDROID_VERSION_CODE 必须是正整数（如 ANDROID_VERSION_CODE=7）；不传则构建号不带 vc 后缀，收到：$(ANDROID_VERSION_CODE)" >&2; exit 1 ;; \
	esac

# Android 侧载 APK（AAB=0）或商店 AAB（AAB=1）：arm64、横屏、包名 com.civilization.banner，
# release keystore 签名。缺少任一 ANDROID_KEYSTORE_* 或 keystore 文件时直接失败，不产出未签名包。
# AAB 的构建号带 `-aab`，与 APK 分目录、分戳记；最终产物在 output/client/。
# APK 产物（含复用命中）导出后由 scripts/android_publish.sh 同步到 satori 发布目录。
_client-export-android: client-export-android-check client-env-check client-export-templates client-import
	@if [ "$(AAB)" = "1" ]; then \
	  [ -f "$(GODOT_TEMPLATE_DIR)/android_source.zip" ] || { echo "缺少 Android 构建模板：$(GODOT_TEMPLATE_DIR)/android_source.zip" >&2; exit 1; }; \
	else \
	  [ -f "$(GODOT_TEMPLATE_DIR)/android_release.apk" ] || { echo "缺少 Android 导出模板：$(GODOT_TEMPLATE_DIR)/android_release.apk" >&2; exit 1; }; \
	fi
	@set -e; \
	if [ -f .env ]; then set -a; . ./.env; set +a; fi; \
	[ -n "$$ANDROID_KEYSTORE_PATH" ] || { echo "需要 ANDROID_KEYSTORE_PATH（release keystore 路径）" >&2; exit 1; }; \
	[ -n "$$ANDROID_KEYSTORE_USER" ] || { echo "需要 ANDROID_KEYSTORE_USER（keystore alias）" >&2; exit 1; }; \
	[ -n "$$ANDROID_KEYSTORE_PASSWORD" ] || { echo "需要 ANDROID_KEYSTORE_PASSWORD（keystore 口令）" >&2; exit 1; }; \
	[ -f "$$ANDROID_KEYSTORE_PATH" ] || { echo "Android keystore 不存在：$$ANDROID_KEYSTORE_PATH" >&2; exit 1; }; \
	env="$(CLIENT_ENV)"; \
	format="$(if $(filter 1,$(AAB)),aab,apk)"; \
	id=$$($(CLIENT_BUILD_INFO) id --env "$$env" --watch client --format "$$format" $(if $(ANDROID_VERSION_CODE),--android-version-code $(ANDROID_VERSION_CODE),)); \
	artifact="$(CLIENT_OUTPUT_DIR)/Civilization-android-$$id.$$format"; \
	work="$(ANDROID_OUTPUT)/$$id"; \
	stamp="$(CLIENT_STAMP_DIR)/Civilization-android-$$id.json"; \
	if $(CLIENT_BUILD_INFO) reuse --stamp "$$stamp" --platform android --env "$$env" --id "$$id" \
	     --watch client --format "$$format" $(if $(ANDROID_VERSION_CODE),--android-version-code $(ANDROID_VERSION_CODE),) --artifact "$$artifact" \
	     --server-url "$(CLIENT_SERVER_URL)" --godot-version "$(GODOT_VERSION)"; then \
	  echo "复用 Android 产物：$$artifact"; \
	else \
	  $(CLIENT_BACKUP_CONFIG); \
	  SERVER_URL="$(CLIENT_SERVER_URL)" STEAM_APP_ID="" BUILD_ENV="$$env" BUILD_TIME="$(CLIENT_BUILD_TIME)" $(PYTHON) scripts/gen_build_config.py $(CLIENT_REQUIRE_SERVER); \
	  mkdir -p "$(CLIENT_OUTPUT_DIR)"; \
	  rm -rf "$$work" "$$artifact"; \
	  mkdir -p "$$work"; \
	  GODOT="$(GODOT)" GODOT_TEMPLATE_DIR="$(GODOT_TEMPLATE_DIR)" ANDROID_OUTPUT="$$work" ANDROID_ARTIFACT="$$artifact" ANDROID_VERSION_CODE="$(ANDROID_VERSION_CODE)" \
	    bash scripts/android_export.sh "$$format"; \
	  $(CLIENT_RESTORE_CONFIG); \
	  test -f "$$artifact"; \
	  $(CLIENT_BUILD_INFO) stamp --stamp "$$stamp" --platform android --env "$$env" --id "$$id" \
	    --watch client --format "$$format" $(if $(ANDROID_VERSION_CODE),--android-version-code $(ANDROID_VERSION_CODE),) --artifact "$$artifact" \
	    --server-url "$(CLIENT_SERVER_URL)" --godot-version "$(GODOT_VERSION)"; \
	fi; \
	$(CLIENT_BUILD_INFO) prune --platform android --format "$$format" --id "$$id"; \
	if [ "$(ANDROID_PUBLISH)" = "1" ] && [ "$$format" = "apk" ]; then \
	  ANDROID_PUBLISH_HOST="$(ANDROID_PUBLISH_HOST)" ANDROID_PUBLISH_DIR="$(ANDROID_PUBLISH_DIR)" \
	    bash scripts/android_publish.sh "$$artifact"; \
	fi; \
	echo "Android 产物：$$artifact"

# 快速别名：常用设备与平台的短入口，等价于带参数的 client-run / client-export。
# 命令行传入的 ENV、SERVER_URL、STEAM_APP_ID、WIDTH/HEIGHT、LOCAL_SERVER 等会原样传给子 make；
# 别名自身指定的 DEVICE / PLATFORM / ENV / AAB 优先。
# 基础命令 make run / make client-run 不带环境（ENV 可选，默认 local）；其余运行别名显式带环境：
# run-<设备>-<环境>（编辑器运行）与 run-ios-<设备>-<环境>（真机运行）。
run:
	@$(MAKE) --no-print-directory client-run

CLIENT_RUN_DEVICES := desktop iphone ipad phone tablet
CLIENT_RUN_ENVS := local dev prod

define client_run_device_alias
.PHONY: run-$(1)-$(2)
run-$(1)-$(2):
	@$$(MAKE) --no-print-directory client-run DEVICE=$(1) ENV=$(2)
endef

$(foreach device,$(CLIENT_RUN_DEVICES),$(foreach env,$(CLIENT_RUN_ENVS),$(eval $(call client_run_device_alias,$(device),$(env)))))

# 旧设备别名保留为 local 快捷入口，等价于对应的 run-<设备>-local。
run-iphone:
	@$(MAKE) --no-print-directory client-run DEVICE=iphone ENV=local

run-ipad:
	@$(MAKE) --no-print-directory client-run DEVICE=ipad ENV=local

run-desktop:
	@$(MAKE) --no-print-directory client-run DEVICE=desktop ENV=local

run-phone:
	@$(MAKE) --no-print-directory client-run DEVICE=phone ENV=local

run-tablet:
	@$(MAKE) --no-print-directory client-run DEVICE=tablet ENV=local

run-ios:
	@$(MAKE) --no-print-directory client-run PLATFORM=ios ENV=local

export:
	@$(MAKE) --no-print-directory client-export

export-macos:
	@$(MAKE) --no-print-directory client-export PLATFORM=macos

export-local:
	@$(MAKE) --no-print-directory client-export PLATFORM=local

export-steam:
	@$(MAKE) --no-print-directory client-export PLATFORM=steam

export-ios:
	@$(MAKE) --no-print-directory client-export PLATFORM=ios

export-android:
	@$(MAKE) --no-print-directory client-export PLATFORM=android

export-aab:
	@$(MAKE) --no-print-directory client-export PLATFORM=android AAB=1

# 带环境的导出别名：export-<平台>-<环境>，同时固定 PLATFORM 与 ENV。
# 环境取 local / dev / prod；prod 需要先配置 CLIENT_PROD_SERVER_URL，否则导出报错。
export-macos-local:
	@$(MAKE) --no-print-directory client-export PLATFORM=macos ENV=local

export-macos-dev:
	@$(MAKE) --no-print-directory client-export PLATFORM=macos ENV=dev

export-macos-prod:
	@$(MAKE) --no-print-directory client-export PLATFORM=macos ENV=prod

export-ios-local:
	@$(MAKE) --no-print-directory client-export PLATFORM=ios ENV=local

export-ios-dev:
	@$(MAKE) --no-print-directory client-export PLATFORM=ios ENV=dev

export-ios-prod:
	@$(MAKE) --no-print-directory client-export PLATFORM=ios ENV=prod

# iPad 别名：iOS 预设是 iPhone & iPad 通用包（targeted_device_family=2），产物与
# export-ios-<环境> 完全相同；这里只提供与 run-ios-ipad-<环境> 对齐的命名入口。
export-ipad-local:
	@$(MAKE) --no-print-directory client-export PLATFORM=ios ENV=local

export-ipad-dev:
	@$(MAKE) --no-print-directory client-export PLATFORM=ios ENV=dev

export-ipad-prod:
	@$(MAKE) --no-print-directory client-export PLATFORM=ios ENV=prod

export-android-local:
	@$(MAKE) --no-print-directory client-export PLATFORM=android ENV=local

export-android-dev:
	@$(MAKE) --no-print-directory client-export PLATFORM=android ENV=dev

export-android-prod:
	@$(MAKE) --no-print-directory client-export PLATFORM=android ENV=prod

# iOS 运行别名：run-ios-<设备>-<环境>，设备取 iphone / ipad，环境取 local / dev / prod。
# 同时固定 PLATFORM=ios、设备类型与 ENV；IOS_DEVICE 仍可指定具体设备并覆盖默认绑定。
# 各设备类型的默认绑定真机（UDID 或设备名），留空时自动选第一台已连接的同类型真机。
IOS_DEVICE_IPHONE ?= 00008150-000E086A3AE2401C
IOS_DEVICE_IPAD ?= 00008132-001A45593C9A401C
CLIENT_RUN_IOS_DEVICES := iphone ipad

define client_run_ios_alias
.PHONY: run-ios-$(1)-$(2)
run-ios-$(1)-$(2):
	@$$(MAKE) --no-print-directory client-run PLATFORM=ios IOS_DEVICE_TYPE=$(1) ENV=$(2) IOS_DEVICE="$$(if $$(IOS_DEVICE),$$(IOS_DEVICE),$(3))"
endef

$(foreach env,$(CLIENT_RUN_ENVS),$(eval $(call client_run_ios_alias,iphone,$(env),$(IOS_DEVICE_IPHONE))))
$(foreach env,$(CLIENT_RUN_ENVS),$(eval $(call client_run_ios_alias,ipad,$(env),$(IOS_DEVICE_IPAD))))

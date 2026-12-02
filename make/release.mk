# 客户端发布：商店上传与公证，统一走 fastlane。由根 Makefile include。
# Ruby 优先 Homebrew（系统 Ruby 2.6 跑不了 bundler 2.7.2，后者要求 Ruby >= 3.2），可用 RUBY/BUNDLE 覆盖。
RUBY_BIN_DIR ?= /opt/homebrew/opt/ruby/bin
# bundle exec 通过 PATH 解析 ruby 可执行文件；不前置 Homebrew 目录时会命中系统 Ruby 2.6，
# fastlane 加载 gem 时版本错乱。PATH 只在本 make 的 recipe 与子进程内生效。
ifneq ($(wildcard $(RUBY_BIN_DIR)/ruby),)
export PATH := $(RUBY_BIN_DIR):$(PATH)
endif
RUBY   ?= $(if $(wildcard $(RUBY_BIN_DIR)/ruby),$(RUBY_BIN_DIR)/ruby,$(shell command -v ruby))
# fastlane 2.230 的 gemspec 要求 bundler < 3.0，而 Homebrew Ruby 4 自带 bundler 4；
# 固定使用 2.7.x，缺失时由 release-setup 安装。BUNDLE 仍可用 make 变量覆盖。
BUNDLE_VERSION ?= 2.7.2
BUNDLE ?= $(if $(wildcard /opt/homebrew/opt/ruby/bin/bundle),/opt/homebrew/opt/ruby/bin/bundle,$(RUBY) -S bundle) _$(BUNDLE_VERSION)_
FASTLANE ?= $(BUNDLE) exec fastlane
BUNDLE_PATH ?= vendor/bundle
export BUNDLE_PATH
FASTLANE_SKIP_UPDATE_CHECK ?= 1
export FASTLANE_SKIP_UPDATE_CHECK

# 仓库外凭证：App Store Connect API Key、Google Play service account、Android keystore、Steam 与签名参数。
RELEASE_ENV ?= $(HOME)/.config/civilization/release-env.sh
load_release_env = if [ -f "$(RELEASE_ENV)" ]; then . "$(RELEASE_ENV)"; fi

.PHONY: release-setup release-check-env release-ios-testflight release-android-internal release-macos-notarize

release-setup:
	@$(RUBY) -e 'exit(Gem::Version.new(RUBY_VERSION) >= Gem::Version.new("3.2") ? 0 : 1)' || { echo "需要 Ruby >= 3.2，当前 $(shell $(RUBY) -v)" >&2; exit 1; }
	@$(BUNDLE) --version >/dev/null 2>&1 || $(RUBY) -S gem install bundler --version $(BUNDLE_VERSION) --no-document
	@$(BUNDLE) check >/dev/null 2>&1 || $(BUNDLE) install
	@version="$$($(BUNDLE) exec fastlane --version)" || exit 1; \
	 echo "Fastlane 依赖已就绪：$$(printf '%s\n' "$$version" | tail -n 1)"

# 发布目标共用：要求显式 ENV=dev|prod。
release-check-env:
	@$(if $(filter dev prod,$(CLIENT_ENV)),,$(error release 目标需要显式 ENV=dev 或 ENV=prod，收到：$(CLIENT_ENV)))

# iOS TestFlight：先 source 发布凭证（set -a 保证对 fastlane 子进程可见），凭证检查
# 先于工程导出，缺凭证时不触发 Godot 导出；ENV 相关的 CLIENT_*_SERVER_URL 只有在
# source 之后才能读到，所以 client-env-check 改为配方内嵌套调用。
# 发布固定 FORCE=1 重导出工程：构建号不含工作区内容指纹与 server URL，复用会发旧内容。
release-ios-testflight: release-check-env
	@set -e; set -a; $(load_release_env); set +a; \
	missing=0; \
	[ -n "$$APP_STORE_CONNECT_API_KEY_ID" ] || { echo "缺少环境变量：APP_STORE_CONNECT_API_KEY_ID" >&2; missing=1; }; \
	[ -n "$$APP_STORE_CONNECT_API_ISSUER_ID" ] || { echo "缺少环境变量：APP_STORE_CONNECT_API_ISSUER_ID" >&2; missing=1; }; \
	if [ -n "$$APP_STORE_CONNECT_API_KEY_PATH" ] && [ ! -f "$$APP_STORE_CONNECT_API_KEY_PATH" ]; then \
	  echo "APP_STORE_CONNECT_API_KEY_PATH 指向的文件不存在：$$APP_STORE_CONNECT_API_KEY_PATH" >&2; missing=1; \
	fi; \
	if [ -z "$$APP_STORE_CONNECT_API_KEY_PATH" ] && [ -z "$$APP_STORE_CONNECT_API_KEY_CONTENT" ]; then \
	  echo "缺少环境变量：APP_STORE_CONNECT_API_KEY_PATH 或 APP_STORE_CONNECT_API_KEY_CONTENT" >&2; missing=1; \
	fi; \
	[ "$$missing" = 0 ] || exit 1; \
	$(CLIENT_NESTED_MAKE) --no-print-directory client-env-check ENV="$(CLIENT_ENV)"; \
	id=$$($(CLIENT_BUILD_INFO) id --env "$(CLIENT_ENV)" --watch client); \
	work="$(CURDIR)/$(CLIENT_BUILD_DIR)/ios/$$id"; \
	$(CLIENT_NESTED_MAKE) --no-print-directory client-export-ios-project ENV="$(CLIENT_ENV)" FORCE=1; \
	mkdir -p "$$work/ipa"; \
	CIVILIZATION_IOS_PROJECT="$$work/Civilization.xcodeproj" CIVILIZATION_IOS_OUTPUT_DIR="$$work/ipa" $(FASTLANE) ios testflight

# Android Google Play：取当前 versionCode + 1 导出 AAB 并上传指定轨道；上传成功才写回预设，
# 失败保持原值。凭证检查先于导出，缺凭证时不触发 Godot 构建。
# 用 CLIENT_NESTED_MAKE 间接引用 $(MAKE)：直接写 $(MAKE) 会被 make 视为递归调用，
# 在 `make -n` 下跳过打印而真的执行导出。
# client-env-check 不放前置依赖：它会在 source RELEASE_ENV 之前求值，ENV=prod 时看不到
# CLIENT_PROD_SERVER_URL；改为凭证检查通过后在配方内嵌套调用（与 release-ios-testflight 一致）。
release-android-internal: release-check-env client-export-android-check
	@set -e; set -a; $(load_release_env); set +a; \
	missing=0; \
	[ -n "$$GOOGLE_PLAY_JSON_KEY" ] || { echo "缺少环境变量：GOOGLE_PLAY_JSON_KEY" >&2; missing=1; }; \
	if [ -n "$$GOOGLE_PLAY_JSON_KEY" ] && [ ! -f "$$GOOGLE_PLAY_JSON_KEY" ]; then \
	  echo "GOOGLE_PLAY_JSON_KEY 指向的文件不存在：$$GOOGLE_PLAY_JSON_KEY" >&2; missing=1; \
	fi; \
	[ -n "$$ANDROID_KEYSTORE_PATH" ] || { echo "缺少环境变量：ANDROID_KEYSTORE_PATH" >&2; missing=1; }; \
	[ -n "$$ANDROID_KEYSTORE_USER" ] || { echo "缺少环境变量：ANDROID_KEYSTORE_USER" >&2; missing=1; }; \
	[ -n "$$ANDROID_KEYSTORE_PASSWORD" ] || { echo "缺少环境变量：ANDROID_KEYSTORE_PASSWORD" >&2; missing=1; }; \
	[ "$$missing" = 0 ] || exit 1; \
	$(CLIENT_NESTED_MAKE) --no-print-directory client-env-check ENV="$(CLIENT_ENV)"; \
	code="$$($(PYTHON) scripts/android_version_code.py next)"; \
	$(CLIENT_NESTED_MAKE) --no-print-directory client-export PLATFORM=android AAB=1 ANDROID_VERSION_CODE="$$code"; \
	id="$$($(CLIENT_BUILD_INFO) id --env "$(CLIENT_ENV)" --watch client --format aab --android-version-code "$$code")"; \
	aab="$(CURDIR)/$(CLIENT_OUTPUT_DIR)/Civilization-android-$$id.aab"; \
	[ -f "$$aab" ] || { echo "缺少 AAB 产物：$$aab" >&2; exit 1; }; \
	CIVILIZATION_ANDROID_AAB="$$aab" $(FASTLANE) android internal; \
	$(PYTHON) scripts/android_version_code.py commit --code "$$code"

# macOS Steam 公证：导出 Steam 包 → client-sign-steam 签名 → fastlane 公证与 staple。
# Steam 包不读 CLIENT_SERVER_URL（SERVER_URL 直接写进构建配置），ENV 只作为发布门禁，
# 因此不调用 client-env-check。凭证在 source 之后检查，缺失时不触发 Godot 导出。
# 嵌套导出必须清掉 ENV 与 env：命令行的 ENV 会经环境变量与 MAKEFLAGS 传给子 make，
# 命中 client-export-platform-check 的 Steam 守卫（PLATFORM=steam 不支持 ENV）而失败。
release-macos-notarize: release-check-env
	@set -e; set -a; $(load_release_env); set +a; \
	missing=0; \
	[ -n "$$SERVER_URL" ] || { echo "缺少环境变量：SERVER_URL" >&2; missing=1; }; \
	[ -n "$$STEAM_APP_ID" ] || { echo "缺少环境变量：STEAM_APP_ID" >&2; missing=1; }; \
	[ -n "$$CODESIGN_IDENTITY" ] || { echo "缺少环境变量：CODESIGN_IDENTITY" >&2; missing=1; }; \
	[ -n "$$APP_STORE_CONNECT_API_KEY_ID" ] || { echo "缺少环境变量：APP_STORE_CONNECT_API_KEY_ID" >&2; missing=1; }; \
	[ -n "$$APP_STORE_CONNECT_API_ISSUER_ID" ] || { echo "缺少环境变量：APP_STORE_CONNECT_API_ISSUER_ID" >&2; missing=1; }; \
	if [ -n "$$APP_STORE_CONNECT_API_KEY_PATH" ] && [ ! -f "$$APP_STORE_CONNECT_API_KEY_PATH" ]; then \
	  echo "APP_STORE_CONNECT_API_KEY_PATH 指向的文件不存在：$$APP_STORE_CONNECT_API_KEY_PATH" >&2; missing=1; \
	fi; \
	if [ -z "$$APP_STORE_CONNECT_API_KEY_PATH" ] && [ -z "$$APP_STORE_CONNECT_API_KEY_CONTENT" ]; then \
	  echo "缺少环境变量：APP_STORE_CONNECT_API_KEY_PATH 或 APP_STORE_CONNECT_API_KEY_CONTENT" >&2; missing=1; \
	fi; \
	[ "$$missing" = 0 ] || exit 1; \
	env -u ENV -u env MAKEFLAGS= $(CLIENT_NESTED_MAKE) --no-print-directory client-export PLATFORM=steam; \
	$(CLIENT_NESTED_MAKE) --no-print-directory client-sign-steam; \
	id=$$($(CLIENT_BUILD_INFO) id --env steam --watch client); \
	app="$(abspath $(STEAM_OUTPUT))/Civilization-steam-$$id.app"; \
	CIVILIZATION_MACOS_APP="$$app" $(FASTLANE) macos notarize

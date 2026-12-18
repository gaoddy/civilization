# 文明战旗管理平台：本机 Rust 服务端与 Rune 客户端（macOS/iOS）。由根 Makefile include。

ADMIN_DIR := $(CURDIR)/admin
ADMIN_IOS_OUTPUT := output/admin/ios
ADMIN_IOS_APP := $(CURDIR)/$(ADMIN_IOS_OUTPUT)/AdminApp.app
ADMIN_TARGET_DIR := $(CURDIR)/output/admin/target
# admin-server-run 的绑定地址；默认回环 8790，可用 ADMIN_BIND=<host>:<port> 覆盖。
ADMIN_BIND ?= 127.0.0.1:8790
ADMIN_IOS_BUNDLE := com.civilization.admin
# 真机 UDID；用 `xcrun devicectl list devices` 查看。
ADMIN_IOS_DEVICE ?=
ADMIN_IOS_SIGN ?= $(shell security find-identity -v -p codesigning 2>/dev/null | sed -n 's/.*"\(Apple Development:.*\)"/\1/p' | head -n 1)
ADMIN_IOS_PROFILE ?= $(shell ls -t "$$HOME/Library/Developer/Xcode/UserData/Provisioning Profiles"/*.mobileprovision 2>/dev/null | head -n 1)
# iOS 目标由 rustup 管理；与 Rune 的 rust-toolchain 对齐。
ADMIN_RUSTUP_CARGO ?= $(HOME)/.cargo/bin/cargo
ADMIN_RUSTUP_TOOLCHAIN ?= 1.99.1

.PHONY: admin-build admin-server-run admin-app-run admin-check admin-ios-build admin-ios-device build-admin-release-to-iphone train-orchestrator-run supervisor-run

# 训练编排由独立常驻的执行管理者（train-orchestrator serve）负责，二进制在 server/target/release；
# 训练阶段直接执行 release 版 ai-train（带 train 特性），启动训练前必须已构建。
admin-build:
	cd $(ADMIN_DIR) && cargo build --release -p admin-server -p admin-app
	cd $(CURDIR)/server && cargo build --release -p train-orchestrator
	cd $(CURDIR)/server && cargo build --release -p ai-train --features train

# 先 release 构建，再直接用产物启动：构建失败不会带起服务，启动也不再等编译；
# 产物路径与客户端自动拉起所用的 `admin/target/release/admin-server` 一致。
# 绑定地址由 ADMIN_BIND 传入，如 `make admin-server-run ADMIN_BIND=127.0.0.1:8791`。
# 训练路由转发给执行管理者，未运行时自动拉起。
admin-server-run:
	cd $(ADMIN_DIR) && cargo build --release -p admin-server --bin admin-server
	cd $(CURDIR)/server && cargo build --release -p train-orchestrator
	cd $(CURDIR)/server && cargo build --release -p ai-train --features train
	cd $(ADMIN_DIR) && exec ./target/release/admin-server serve --repo-root $(CURDIR) --bind $(ADMIN_BIND)

# 与 admin-server-run 一致：先 release 构建，再直接运行产物。
admin-app-run:
	cd $(ADMIN_DIR) && cargo build --release -p admin-app
	cd $(ADMIN_DIR) && exec ./target/release/admin-app

# 管理平台 workspace 的格式、静态检查与单测；合并队列按 admin/ 改动执行。
admin-check:
	cd $(ADMIN_DIR) && cargo fmt --check --all && cargo clippy --all-targets -- -D warnings && cargo test

# 命令行启动训练：向执行管理者提交后立即返回，训练由执行管理者推进到终态。
# 用法：make train-orchestrator-run CONFIG=output/scratch/run.json
train-orchestrator-run:
	@test -n "$(CONFIG)" || { echo "用法：make train-orchestrator-run CONFIG=<参数 JSON>"; exit 1; }
	cd $(CURDIR)/server && cargo build --release -p train-orchestrator
	cd $(CURDIR)/server && exec ./target/release/train-orchestrator run --config $(abspath $(CONFIG)) --repo-root $(CURDIR)

# 前台启动执行管理者（常驻训练任务执行管理，默认 127.0.0.1:8791）。
# 日常由 admin-server 与命令行按需自动拉起；这里用于手动前台运行与排查。
supervisor-run:
	cd $(CURDIR)/server && cargo build --release -p train-orchestrator
	cd $(CURDIR)/server && exec ./target/release/train-orchestrator serve --repo-root $(CURDIR)

# 只编译并打包 iOS 产物，不签名、不安装；用于本机验证。
admin-ios-build:
	@mkdir -p $(CURDIR)/$(ADMIN_IOS_OUTPUT)
	cd $(ADMIN_DIR)/admin-app && CARGO="$(ADMIN_RUSTUP_CARGO)" RUSTUP_TOOLCHAIN="$(ADMIN_RUSTUP_TOOLCHAIN)" CARGO_TARGET_DIR=$(ADMIN_TARGET_DIR) ./ios/ios-app . \
		--package admin-app --bin admin-app --target device --release \
		--name AdminApp --display-name 文明战旗管理平台 --bundle-id $(ADMIN_IOS_BUNDLE) \
		--version 0.1.0 --build-number 1 \
		--info-plist ios/Info.plist \
		--no-sign \
		--out $(CURDIR)/$(ADMIN_IOS_OUTPUT)

# 构建、签名并安装到已连接的 iPhone / iPad。
admin-ios-device:
	@test -n "$(ADMIN_IOS_DEVICE)" || { echo "用法：make admin-ios-device ADMIN_IOS_DEVICE=<udid>"; xcrun devicectl list devices; exit 1; }
	@test -n "$(ADMIN_IOS_SIGN)" || { echo "缺少签名身份：设置 ADMIN_IOS_SIGN"; exit 1; }
	@test -n "$(ADMIN_IOS_PROFILE)" || { echo "缺少描述文件：设置 ADMIN_IOS_PROFILE"; exit 1; }
	@test -x "$(ADMIN_RUSTUP_CARGO)" || { echo "缺少 rustup：安装 rustup 后执行 rustup target add aarch64-apple-ios"; exit 1; }
	@mkdir -p $(CURDIR)/$(ADMIN_IOS_OUTPUT)
	@team=$$(security cms -D -i "$(ADMIN_IOS_PROFILE)" 2>/dev/null | plutil -extract TeamIdentifier.0 raw -o - - 2>/dev/null); \
	test -n "$$team" || { echo "无法从描述文件读取 TeamIdentifier"; exit 1; }; \
	printf '<?xml version="1.0" encoding="UTF-8"?>\n<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">\n<plist version="1.0">\n<dict>\n<key>application-identifier</key><string>%s.$(ADMIN_IOS_BUNDLE)</string>\n<key>com.apple.developer.team-identifier</key><string>%s</string>\n<key>get-task-allow</key><true/>\n</dict>\n</plist>\n' "$$team" "$$team" > $(CURDIR)/$(ADMIN_IOS_OUTPUT)/entitlements.plist
	cd $(ADMIN_DIR)/admin-app && CARGO="$(ADMIN_RUSTUP_CARGO)" RUSTUP_TOOLCHAIN="$(ADMIN_RUSTUP_TOOLCHAIN)" CARGO_TARGET_DIR=$(ADMIN_TARGET_DIR) ./ios/ios-app . \
		--package admin-app --bin admin-app --target device --release \
		--name AdminApp --display-name 文明战旗管理平台 --bundle-id $(ADMIN_IOS_BUNDLE) \
		--version 0.1.0 --build-number 1 \
		--info-plist ios/Info.plist \
		--entitlements $(CURDIR)/$(ADMIN_IOS_OUTPUT)/entitlements.plist \
		--sign "$(ADMIN_IOS_SIGN)" \
		--provisioning-profile "$(ADMIN_IOS_PROFILE)" \
		--out $(CURDIR)/$(ADMIN_IOS_OUTPUT)
	xcrun devicectl device install app --device $(ADMIN_IOS_DEVICE) $(ADMIN_IOS_APP)

# 构建 release、签名并安装到第一台已连接的 iPhone；ADMIN_IOS_DEVICE 指定设备时优先。
build-admin-release-to-iphone:
	@set -e; \
	device="$(ADMIN_IOS_DEVICE)"; \
	if [ -z "$$device" ]; then \
	  json=$$(mktemp); \
	  trap 'rm -f "$$json"' EXIT; \
	  xcrun devicectl list devices --json-output "$$json" >/dev/null; \
	  selected=$$(/usr/bin/python3 scripts/ios_device.py "$$json" iPhone) || selected=""; \
	  if [ -z "$$selected" ]; then \
	    echo "没有可用的 iPhone：先接线并在 Xcode → Window → Devices and Simulators 中信任设备，或用 ADMIN_IOS_DEVICE=<udid> 指定。" >&2; \
	    xcrun devicectl list devices >&2; \
	    exit 1; \
	  fi; \
	  device=$$(printf '%s' "$$selected" | cut -f1); \
	  name=$$(printf '%s' "$$selected" | cut -f2); \
	  echo "构建 release 并安装到 $$name（$$device）"; \
	fi; \
	$(MAKE) --no-print-directory admin-ios-device ADMIN_IOS_DEVICE="$$device"

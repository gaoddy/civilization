# 开发工具构建与运行。由根 Makefile include。

RATTUNE_DIR := tools/rattune
CARD_VIEWER_DIR := tools/card-viewer
CARD_VIEWER_OUTPUT := output/card-viewer
CARD_VIEWER_IOS_APP := $(CARD_VIEWER_OUTPUT)/ios/CardViewer.app
CARD_VIEWER_TARGET_DIR := $(CURDIR)/$(CARD_VIEWER_OUTPUT)/target
CARD_VIEWER_IOS_TARGET_DIR := $(CARD_VIEWER_TARGET_DIR)
# 真机 UDID；用 `xcrun devicectl list devices` 查看。
CARD_VIEWER_IOS_DEVICE ?=
CARD_VIEWER_IOS_SIGN ?= $(shell security find-identity -v -p codesigning 2>/dev/null | sed -n 's/.*"\(Apple Development:.*\)"/\1/p' | head -n 1)
CARD_VIEWER_IOS_PROFILE ?= $(shell ls -t "$$HOME/Library/Developer/Xcode/UserData/Provisioning Profiles"/*.mobileprovision 2>/dev/null | head -n 1)
# iOS 目标由 rustup 管理；与 Rune 的 rust-toolchain 对齐。
CARD_VIEWER_RUSTUP_CARGO ?= $(HOME)/.cargo/bin/cargo
CARD_VIEWER_RUSTUP_TOOLCHAIN ?= 1.99.1

.PHONY: rattune-check card-viewer-run card-viewer-check card-viewer-ios-device build-card-viewer-release-to-iphone

# Rattune 组件库：格式、静态检查与单测。
rattune-check:
	cd $(RATTUNE_DIR) && cargo fmt --check
	cd $(RATTUNE_DIR) && cargo clippy --all-targets -- -D warnings
	cd $(RATTUNE_DIR) && cargo test

# 启动 macOS 版；默认连接 http://127.0.0.1:8080。
card-viewer-run:
	cd $(CARD_VIEWER_DIR) && cargo run

# 格式、静态检查与单测。
card-viewer-check:
	cd $(CARD_VIEWER_DIR) && cargo fmt --check
	cd $(CARD_VIEWER_DIR) && cargo clippy --all-targets -- -D warnings
	cd $(CARD_VIEWER_DIR) && cargo test

# 构建、签名并安装到已连接的 iPhone / iPad。
card-viewer-ios-device:
	@test -n "$(CARD_VIEWER_IOS_DEVICE)" || { echo "用法：make card-viewer-ios-device CARD_VIEWER_IOS_DEVICE=<udid>"; xcrun devicectl list devices; exit 1; }
	@test -n "$(CARD_VIEWER_IOS_SIGN)" || { echo "缺少签名身份：设置 CARD_VIEWER_IOS_SIGN"; exit 1; }
	@test -n "$(CARD_VIEWER_IOS_PROFILE)" || { echo "缺少描述文件：设置 CARD_VIEWER_IOS_PROFILE"; exit 1; }
	@test -x "$(CARD_VIEWER_RUSTUP_CARGO)" || { echo "缺少 rustup：安装 rustup 后执行 rustup target add aarch64-apple-ios"; exit 1; }
	@mkdir -p $(CARD_VIEWER_OUTPUT)/ios
	@team=$$(security cms -D -i "$(CARD_VIEWER_IOS_PROFILE)" 2>/dev/null | plutil -extract TeamIdentifier.0 raw -o - - 2>/dev/null); \
	test -n "$$team" || { echo "无法从描述文件读取 TeamIdentifier"; exit 1; }; \
	printf '<?xml version="1.0" encoding="UTF-8"?>\n<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">\n<plist version="1.0">\n<dict>\n<key>application-identifier</key><string>%s.com.civilization.cardviewer</string>\n<key>com.apple.developer.team-identifier</key><string>%s</string>\n<key>get-task-allow</key><true/>\n</dict>\n</plist>\n' "$$team" "$$team" > $(CURDIR)/$(CARD_VIEWER_OUTPUT)/ios/entitlements.plist
	cd $(CARD_VIEWER_DIR) && CARGO="$(CARD_VIEWER_RUSTUP_CARGO)" RUSTUP_TOOLCHAIN="$(CARD_VIEWER_RUSTUP_TOOLCHAIN)" CARGO_TARGET_DIR=$(CARD_VIEWER_IOS_TARGET_DIR) ./ios/ios-app . \
		--package card-viewer --bin card-viewer --target device --release \
		--name CardViewer --display-name 卡牌查看 --bundle-id com.civilization.cardviewer \
		--version 0.1.0 --build-number 1 \
		--info-plist ios/Info.plist \
		--entitlements $(CURDIR)/$(CARD_VIEWER_OUTPUT)/ios/entitlements.plist \
		--sign "$(CARD_VIEWER_IOS_SIGN)" \
		--provisioning-profile "$(CARD_VIEWER_IOS_PROFILE)" \
		--out $(CURDIR)/$(CARD_VIEWER_OUTPUT)/ios
	xcrun devicectl device install app --device $(CARD_VIEWER_IOS_DEVICE) $(CARD_VIEWER_IOS_APP)

# 构建 release、签名并安装到第一台已连接的 iPhone；CARD_VIEWER_IOS_DEVICE 指定设备时优先。
build-card-viewer-release-to-iphone:
	@set -e; \
	device="$(CARD_VIEWER_IOS_DEVICE)"; \
	if [ -z "$$device" ]; then \
	  json=$$(mktemp); \
	  trap 'rm -f "$$json"' EXIT; \
	  xcrun devicectl list devices --json-output "$$json" >/dev/null; \
	  selected=$$(/usr/bin/python3 scripts/ios_device.py "$$json" iPhone) || selected=""; \
	  if [ -z "$$selected" ]; then \
	    echo "没有可用的 iPhone：先接线并在 Xcode → Window → Devices and Simulators 中信任设备，或用 CARD_VIEWER_IOS_DEVICE=<udid> 指定。" >&2; \
	    xcrun devicectl list devices >&2; \
	    exit 1; \
	  fi; \
	  device=$$(printf '%s' "$$selected" | cut -f1); \
	  name=$$(printf '%s' "$$selected" | cut -f2); \
	  echo "构建 release 并安装到 $$name（$$device）"; \
	fi; \
	$(MAKE) --no-print-directory card-viewer-ios-device CARD_VIEWER_IOS_DEVICE="$$device"

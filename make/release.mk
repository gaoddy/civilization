# 客户端发布：商店上传与公证，统一走 fastlane。由根 Makefile include。
# Ruby 优先 Homebrew（系统 Ruby 2.6 跑不了 fastlane 2.230），可用 RUBY/BUNDLE 覆盖。
RUBY   ?= $(if $(wildcard /opt/homebrew/opt/ruby/bin/ruby),/opt/homebrew/opt/ruby/bin/ruby,$(shell command -v ruby))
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

.PHONY: release-setup release-check-env

release-setup:
	@$(RUBY) -e 'exit(RUBY_VERSION.split(".").first.to_i >= 3 ? 0 : 1)' || { echo "需要 Ruby >= 3.0，当前 $(shell $(RUBY) -v)" >&2; exit 1; }
	@$(BUNDLE) --version >/dev/null 2>&1 || $(RUBY) -S gem install bundler --version $(BUNDLE_VERSION) --no-document
	@$(BUNDLE) check >/dev/null 2>&1 || $(BUNDLE) install
	@version="$$($(BUNDLE) exec fastlane --version)" || exit 1; \
	 echo "Fastlane 依赖已就绪：$$(printf '%s\n' "$$version" | tail -n 1)"

# 发布目标共用：要求显式 ENV=dev|prod。
release-check-env:
	@$(if $(filter dev prod,$(CLIENT_ENV)),,$(error release 目标需要显式 ENV=dev 或 ENV=prod，收到：$(CLIENT_ENV)))

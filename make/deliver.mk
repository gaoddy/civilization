# 任务 worktree 与合并队列。
# 创建/清理复用 .worktrees/ 约定；合并队列目标供 .yongchun/worktree-merge-queue.toml 调用，
# 由 YongChun 的 delivery_helper.py 串联验证与本地合并。

BASE ?= develop
BRANCH ?=
STAGE ?=
COMMIT ?=
MANIFEST ?=
# YongChun 插件根：worktree 创建与校验脚本从这里取。
YONGCHUN_ROOT ?= $(HOME)/Projects/YongChun
WORKTREE_CREATE := $(YONGCHUN_ROOT)/skills/worktree/worktree-guard/scripts/worktree_create.sh
MERGE_QUEUE_STAGES ?= verified,root-merged
MERGE_QUEUE_SCRIPT := $(PYTHON) ./.yongchun/scripts/merge_queue.py
MERGE_QUEUE_ARGS := --stages $(MERGE_QUEUE_STAGES) $(if $(MERGE_QUEUE_STATE_FILE),--state-file $(MERGE_QUEUE_STATE_FILE),)

.PHONY: worktree-create worktree-clean worktree-list worktree-verify
.PHONY: merge-queue-status merge-queue-enqueue merge-queue-claim merge-queue-require-active
.PHONY: merge-queue-require-stage merge-queue-advance merge-queue-mark-root-merged
.PHONY: merge-queue-root-merged-checklist merge-queue-finish merge-queue-drop merge-queue-release-after-merge
.PHONY: deliver-verify deliver-test deliver-wireframes deliver-wireframes-if-view-changed data-check-if-changed server-test-if-changed

worktree-create:
	@branch="$(BRANCH)"; \
	base="$(BASE)"; \
	if [ -z "$$branch" ]; then \
		echo "BRANCH is required"; \
		exit 1; \
	fi; \
	if [ ! -f "$(WORKTREE_CREATE)" ]; then \
		echo "worktree_create.sh not found: $(WORKTREE_CREATE)"; \
		echo "set YONGCHUN_ROOT to the YongChun plugin root"; \
		exit 1; \
	fi; \
	sh "$(WORKTREE_CREATE)" "$$branch" "$$base"

worktree-clean:
	@worktree="$(WORKTREE)"; \
	branch="$(BRANCH)"; \
	base="$(BASE)"; \
	if [ -z "$$worktree" ] && [ -z "$$branch" ]; then \
		echo "WORKTREE or BRANCH is required"; \
		exit 1; \
	fi; \
	if ! git rev-parse --verify --quiet "$$base^{commit}" >/dev/null; then \
		echo "base branch not found: $$base"; \
		exit 1; \
	fi; \
	registered=$$(git worktree list --porcelain | awk '/^worktree /{p=substr($$0,10)} /^branch /{print p"|"$$2}'); \
	if [ -n "$$worktree" ]; then \
		case "$$worktree" in \
			/*) candidate="$$worktree" ;; \
			*) candidate="$$(pwd)/$$worktree" ;; \
		esac; \
		candidate=$$(printf '%s' "$$candidate" | sed 's:/*$$::'); \
		entry=$$(printf '%s\n' "$$registered" | grep -F "$$candidate|" | head -1); \
		if [ -n "$$entry" ] && [ -n "$$branch" ]; then \
			case "$$entry" in \
				*"|refs/heads/$$branch") ;; \
				*) \
					echo "worktree $$candidate is registered for another branch"; \
					exit 1; \
					;; \
			esac; \
		fi; \
	else \
		matched=$$(printf '%s\n' "$$registered" | awk -F'|' -v b="refs/heads/$$branch" '$$2==b{print $$1}'); \
		count=$$(printf '%s\n' "$$matched" | grep -c .); \
		if [ "$$count" -gt 1 ]; then \
			echo "multiple worktrees registered for branch: $$branch"; \
			exit 1; \
		fi; \
		entry=$$(printf '%s\n' "$$matched" | awk 'NF{print $$0"|refs/heads/'"$$branch"'"; exit}'); \
	fi; \
	if [ -z "$$entry" ]; then \
		echo "worktree not registered: $${worktree:-$$branch}"; \
		exit 0; \
	fi; \
	worktree=$${entry%%|*}; \
	branch=$${entry##*|}; \
	branch=$${branch#refs/heads/}; \
	if ! git merge-base --is-ancestor "$$branch" "$$base"; then \
		echo "worktree cleanup skipped: $$branch is not merged into $$base"; \
		exit 0; \
	fi; \
	git worktree remove "$$worktree"; \
	git worktree prune; \
	if [ "$$branch" = "$$base" ]; then \
		echo "branch cleanup skipped (base branch): $$branch"; \
		exit 0; \
	fi; \
	if git show-ref --verify --quiet "refs/heads/$$branch"; then \
		git branch -d "$$branch"; \
	fi

worktree-list:
	@git worktree list

# 创建脚本不覆盖的补充校验：分支只有一个 worktree，且位于 <主仓库>/.worktrees/ 下。
worktree-verify:
	@branch="$(BRANCH)"; \
	if [ -z "$$branch" ]; then \
		echo "BRANCH is required"; \
		exit 1; \
	fi; \
	paths="$$(git worktree list --porcelain | awk -v b="refs/heads/$$branch" '/^worktree /{p=substr($$0,10)} /^branch /{if ($$2==b) print p}')"; \
	count="$$(printf '%s\n' "$$paths" | grep -c . || true)"; \
	if [ "$$count" -eq 0 ]; then \
		echo "worktree not registered for branch: $$branch"; \
		exit 1; \
	fi; \
	if [ "$$count" -gt 1 ]; then \
		echo "multiple worktrees registered for branch: $$branch"; \
		exit 1; \
	fi; \
	main="$$(cd "$$(git rev-parse --path-format=absolute --git-common-dir)/.." && pwd)"; \
	case "$$paths" in \
		"$$main"/.worktrees/*) ;; \
		*) \
			echo "worktree path is outside .worktrees/: $$paths"; \
			exit 1; \
			;; \
	esac; \
	echo "worktree verified: $$paths"

merge-queue-status:
	@$(MERGE_QUEUE_SCRIPT) $(MERGE_QUEUE_ARGS) status

merge-queue-enqueue:
	@branch="$(BRANCH)"; \
	if [ -z "$$branch" ]; then \
		echo "BRANCH is required"; \
		exit 1; \
	fi; \
	$(MERGE_QUEUE_SCRIPT) $(MERGE_QUEUE_ARGS) enqueue --branch "$$branch"

merge-queue-claim:
	@branch="$(BRANCH)"; \
	if [ -z "$$branch" ]; then \
		echo "BRANCH is required"; \
		exit 1; \
	fi; \
	$(MERGE_QUEUE_SCRIPT) $(MERGE_QUEUE_ARGS) claim --branch "$$branch"

merge-queue-require-active:
	@branch="$(BRANCH)"; \
	if [ -z "$$branch" ]; then \
		echo "BRANCH is required"; \
		exit 1; \
	fi; \
	$(MERGE_QUEUE_SCRIPT) $(MERGE_QUEUE_ARGS) require-active --branch "$$branch"

merge-queue-require-stage:
	@branch="$(BRANCH)"; \
	stage="$(STAGE)"; \
	if [ -z "$$branch" ] || [ -z "$$stage" ]; then \
		echo "BRANCH and STAGE are required"; \
		exit 1; \
	fi; \
	$(MERGE_QUEUE_SCRIPT) $(MERGE_QUEUE_ARGS) require-stage --branch "$$branch" --stage "$$stage"

merge-queue-advance:
	@branch="$(BRANCH)"; \
	stage="$(STAGE)"; \
	if [ -z "$$branch" ] || [ -z "$$stage" ]; then \
		echo "BRANCH and STAGE are required"; \
		exit 1; \
	fi; \
	$(MERGE_QUEUE_SCRIPT) $(MERGE_QUEUE_ARGS) advance --branch "$$branch" --stage "$$stage"

merge-queue-mark-root-merged:
	@branch="$(BRANCH)"; \
	if [ -z "$$branch" ]; then \
		echo "BRANCH is required"; \
		exit 1; \
	fi; \
	$(MERGE_QUEUE_SCRIPT) $(MERGE_QUEUE_ARGS) mark-root-merged --branch "$$branch"

merge-queue-root-merged-checklist:
	@branch="$(BRANCH)"; \
	if [ -z "$$branch" ]; then \
		echo "BRANCH is required"; \
		exit 1; \
	fi; \
	$(MERGE_QUEUE_SCRIPT) $(MERGE_QUEUE_ARGS) root-merged-checklist --branch "$$branch"

merge-queue-finish:
	@branch="$(BRANCH)"; \
	if [ -z "$$branch" ]; then \
		echo "BRANCH is required"; \
		exit 1; \
	fi; \
	$(MERGE_QUEUE_SCRIPT) $(MERGE_QUEUE_ARGS) finish --branch "$$branch"

merge-queue-drop:
	@branch="$(BRANCH)"; \
	if [ -z "$$branch" ]; then \
		echo "BRANCH is required"; \
		exit 1; \
	fi; \
	$(MERGE_QUEUE_SCRIPT) $(MERGE_QUEUE_ARGS) drop --branch "$$branch"

merge-queue-release-after-merge:
	@$(MERGE_QUEUE_SCRIPT) $(MERGE_QUEUE_ARGS) release-after-merge \
		--branch "$(BRANCH)" --commit "$(COMMIT)" --manifest "$(MANIFEST)" --base-branch "$(BASE)"

# 合并门禁（手动全量）：全量检查 + 客户端检查 + 三档线框图，并把产物复制到主检出。
deliver-verify:
	$(MAKE) --no-print-directory check
	$(MAKE) --no-print-directory client-check
	$(MAKE) --no-print-directory ui-wireframe-all
	$(MAKE) --no-print-directory deliver-wireframes

# 交付自检：Python 侧配置、队列、脚本与文档测试；Rust 由 server 模块覆盖。
deliver-test:
	$(PYTHON) -m unittest discover -s tests

# 视图相关路径：命中才重新生成线框图；背景图不参与布局，不计入。
VIEW_CHANGED_REGEX ?= ^(client/(pages|ui|scenes|autoload)/|client/assets/common/fonts/|client/project\.godot$$|client/tests/wireframe_probe\.(gd|tscn)$$|scripts/ui_wireframe\.py$$)

# 共享视图路径：改动会影响全部页面，线框图退回全量；其余改动只重生成命中的页面。
WIREFRAME_SHARED_REGEX ?= ^(client/(ui|scenes|autoload)/|client/assets/common/fonts/|client/project\.godot$$|client/tests/wireframe_probe\.(gd|tscn)$$|scripts/ui_wireframe\.py$$)

# 合并门禁用：分支相对 BASE 有视图改动时才生成线框图并复制到主检出。
# 只有 client/pages/<页面>/ 改动时只生成这些页面的三档；共享视图改动时生成全部页面。
# 生成前清空 output/wireframes，复制到主检出的产物只包含本次改动页面。FORCE=1 强制全量；
# PATH_FILTER 仅供测试注入改动路径，正常调用不传。
deliver-wireframes-if-view-changed:
	@if [ -n "$(FORCE)" ]; then \
	  echo "FORCE=1：强制重新生成全部页面三档线框图"; \
	  $(MAKE) --no-print-directory ui-wireframe-all && \
	  $(MAKE) --no-print-directory deliver-wireframes; \
	  exit $$?; \
	fi; \
	if [ -n "$(PATH_FILTER)" ]; then \
	  changed="$$(printf '%s\n' "$(PATH_FILTER)" | tr ' ' '\n' | sort -u)"; \
	else \
	  changed="$$( (git diff --name-only "$(BASE)...HEAD"; git diff --name-only HEAD; git ls-files --others --exclude-standard) | sort -u )"; \
	fi; \
	if ! printf '%s\n' "$$changed" | grep -Eq '$(VIEW_CHANGED_REGEX)'; then \
	  echo "视图文件未改动，跳过线框图"; \
	  exit 0; \
	fi; \
	if printf '%s\n' "$$changed" | grep -Eq '$(WIREFRAME_SHARED_REGEX)'; then \
	  echo "共享视图文件有改动，重新生成全部页面三档线框图"; \
	  pages="ALL"; \
	else \
	  pages="$$(printf '%s\n' "$$changed" | sed -n 's#^client/pages/\([^/]*\)/.*#\1#p' | sort -u | paste -sd, -)"; \
	  if [ -z "$$pages" ]; then \
	    echo "未解析出改动页面，重新生成全部页面三档线框图"; \
	    pages="ALL"; \
	  else \
	    echo "改动页面：$$pages，只生成这些页面的三档线框图"; \
	  fi; \
	fi; \
	rm -rf output/wireframes; \
	for device in desktop tablet phone; do \
	  if [ "$$pages" = "ALL" ]; then \
	    $(MAKE) --no-print-directory ui-wireframe ALL=1 DEVICE=$$device || exit 1; \
	  else \
	    $(MAKE) --no-print-directory ui-wireframe PAGES="$$pages" DEVICE=$$device || exit 1; \
	  fi; \
	done; \
	$(MAKE) --no-print-directory deliver-wireframes

# 合并门禁按改动路径选择 data-check 分组：内容、成就、纹理各自独立，改到数据工具时跑全量。
# FORCE=1 强制全量；PATH_FILTER 仅供测试注入改动路径，正常调用不传。
data-check-if-changed:
	@if [ -n "$(FORCE)" ]; then \
	  echo "FORCE=1：执行全量 data-check"; \
	  $(MAKE) --no-print-directory data-check; \
	  exit $$?; \
	fi; \
	if [ -n "$(PATH_FILTER)" ]; then \
	  changed="$$(printf '%s\n' "$(PATH_FILTER)" | tr ' ' '\n' | sort -u)"; \
	else \
	  changed="$$( (git diff --name-only "$(BASE)...HEAD"; git diff --name-only HEAD; git ls-files --others --exclude-standard) | sort -u )"; \
	fi; \
	if printf '%s\n' "$$changed" | grep -Eq '$(DATA_CHECK_TOOLING_REGEX)'; then \
	  echo "数据工具或 Make 配置有改动，执行全量 data-check"; \
	  $(MAKE) --no-print-directory data-check; \
	  exit $$?; \
	fi; \
	ran=0; \
	run_group() { \
	  echo "$$1"; \
	  $(MAKE) --no-print-directory "$$2" || exit 1; \
	  ran=1; \
	}; \
	printf '%s\n' "$$changed" | grep -Eq '$(DATA_CHECK_CONTENT_REGEX)' && run_group "内容文档有改动，执行 data-check-content" data-check-content; \
	printf '%s\n' "$$changed" | grep -Eq '$(DATA_CHECK_ACHIEVEMENT_REGEX)' && run_group "成就文档有改动，执行 data-check-achievements" data-check-achievements; \
	printf '%s\n' "$$changed" | grep -Eq '$(DATA_CHECK_TEXTURE_REGEX)' && run_group "客户端或纹理登记有改动，执行 data-check-textures" data-check-textures; \
	[ "$$ran" -eq 1 ] || echo "无对应内容改动，跳过 data-check"

# 合并门禁按改动路径选择服务端测试 crate：只跑改动 crate 与其依赖方（见 scripts/select_changed_crates.py）。
# workspace 清单、卡牌数据等无法定位到单个 crate 的改动跑全量；无服务端改动时跳过。
# 确定性测试包含在 `cargo test -p sim` 内，不再单独执行。FORCE=1 强制全量；PATH_FILTER 仅供测试注入。
server-test-if-changed:
	@if [ -n "$(FORCE)" ]; then \
	  echo "FORCE=1：执行全量服务端测试"; \
	  $(MAKE) --no-print-directory test-no-ai; \
	  exit $$?; \
	fi; \
	if [ -n "$(PATH_FILTER)" ]; then \
	  crates="$$($(PYTHON) scripts/select_changed_crates.py --changed "$(PATH_FILTER)")"; \
	else \
	  crates="$$($(PYTHON) scripts/select_changed_crates.py --base "$(BASE)")"; \
	fi; \
	case "$$crates" in \
	  "") echo "服务端无改动，跳过测试"; exit 0 ;; \
	  --all) echo "服务端有全量级改动，执行全量测试"; $(MAKE) --no-print-directory test-no-ai; exit $$? ;; \
	esac; \
	pkgs=""; for crate in $$crates; do pkgs="$$pkgs -p $$crate"; done; \
	echo "服务端改动涉及 crate：$$(printf '%s' "$$crates" | tr '\n' ' ')"; \
	cd server && cargo test $$pkgs

# 把当前任务 worktree 的线框图复制到主检出，worktree 清理后仍可查看。
deliver-wireframes:
	@branch="$$(git symbolic-ref --short HEAD)"; \
	main="$$(cd "$$(git rev-parse --path-format=absolute --git-common-dir)/.." && pwd)"; \
	dst="$$main/output/wireframes-$$(printf '%s' "$$branch" | tr / -)"; \
	rm -rf "$$dst"; \
	mkdir -p "$$dst"; \
	cp -R "$(CURDIR)/output/wireframes/." "$$dst"/; \
	echo "wireframes -> $$dst"

# 任务 worktree 与合并队列。
# 创建/清理复用 .worktrees/ 约定；合并队列目标供 .yongchun/worktree-merge-queue.toml 调用，
# 由 YongChun 的 delivery_helper.py 串联验证与本地合并。

BASE ?= develop
BRANCH ?=
STAGE ?=
COMMIT ?=
MANIFEST ?=
WORKTREES_DIR ?= ./.worktrees
TASK_BRANCH_PREFIXES ?= feature/ fix/
MERGE_QUEUE_STAGES ?= verified,root-merged
MERGE_QUEUE_SCRIPT := $(PYTHON) ./.yongchun/scripts/merge_queue.py
MERGE_QUEUE_ARGS := --stages $(MERGE_QUEUE_STAGES) $(if $(MERGE_QUEUE_STATE_FILE),--state-file $(MERGE_QUEUE_STATE_FILE),)

.PHONY: worktree-create worktree-clean worktree-list worktree-test
.PHONY: merge-queue-status merge-queue-enqueue merge-queue-claim merge-queue-require-active
.PHONY: merge-queue-require-stage merge-queue-advance merge-queue-mark-root-merged
.PHONY: merge-queue-root-merged-checklist merge-queue-finish merge-queue-drop merge-queue-release-after-merge
.PHONY: deliver-verify deliver-test deliver-wireframes

worktree-create:
	@branch="$(BRANCH)"; \
	base="$(BASE)"; \
	if [ -z "$$branch" ]; then \
		echo "BRANCH is required"; \
		exit 1; \
	fi; \
	current_branch="$$(git rev-parse --abbrev-ref HEAD 2>/dev/null || true)"; \
	current_root="$$(git rev-parse --show-toplevel 2>/dev/null || true)"; \
	current_is_task=0; \
	for prefix in $(TASK_BRANCH_PREFIXES); do \
		case "$$current_branch" in \
			"$$prefix"*) current_is_task=1 ;; \
		esac; \
	done; \
	if [ "$$current_is_task" -eq 1 ] && [ "$$current_branch" != "$$branch" ]; then \
		echo "already in task worktree ($$current_branch): $$current_root"; \
		echo "reuse it instead of creating $$branch"; \
		exit 1; \
	fi; \
	registered="$$(git worktree list --porcelain | awk -v b="refs/heads/$$branch" '/^worktree /{p=substr($$0,10)} /^branch /{if ($$2==b) print p}' | head -1)"; \
	if [ -n "$$registered" ]; then \
		echo "worktree already exists: $$registered"; \
		exit 0; \
	fi; \
	slug="$$(printf '%s' "$$branch" | tr / -)"; \
	path="$(WORKTREES_DIR)/$$slug"; \
	mkdir -p "$(WORKTREES_DIR)"; \
	abs_path="$$(cd "$(WORKTREES_DIR)" && pwd)/$$slug"; \
	if [ -e "$$path" ]; then \
		echo "path already exists and is not a registered worktree: $$path"; \
		exit 1; \
	fi; \
	if git show-ref --verify --quiet "refs/heads/$$branch"; then \
		git worktree add "$$path" "$$branch"; \
	else \
		git worktree add "$$path" -b "$$branch" "$$base"; \
	fi; \
	echo "worktree created: $$abs_path"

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
	branch_is_task=0; \
	for prefix in $(TASK_BRANCH_PREFIXES); do \
		case "$$branch" in \
			"$$prefix"*) branch_is_task=1 ;; \
		esac; \
	done; \
	if [ "$$branch_is_task" -ne 1 ]; then \
		echo "branch cleanup skipped (not a task branch): $$branch"; \
		exit 0; \
	fi; \
	if git show-ref --verify --quiet "refs/heads/$$branch"; then \
		git branch -d "$$branch"; \
	fi

worktree-list:
	@git worktree list

worktree-test:
	@git rev-parse --git-common-dir >/dev/null
	@git worktree list >/dev/null
	@echo "worktree support ready"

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

# 把当前任务 worktree 的线框图复制到主检出，worktree 清理后仍可查看。
deliver-wireframes:
	@branch="$$(git symbolic-ref --short HEAD)"; \
	main="$$(cd "$$(git rev-parse --path-format=absolute --git-common-dir)/.." && pwd)"; \
	dst="$$main/output/wireframes-$$(printf '%s' "$$branch" | tr / -)"; \
	rm -rf "$$dst"; \
	mkdir -p "$$dst"; \
	cp -R "$(CURDIR)/output/wireframes/." "$$dst"/; \
	echo "wireframes -> $$dst"

# 内容、协议、资产与文档生成/校验。由根 Makefile include。
# 依赖根 Makefile 的 PYTHON、JOBS。

ASSET_COMPRESS_DIR := tools/asset-compress
ASSET_COMPRESS_QUALITY ?= standard
ASSET_COMPRESS_BACKEND ?= auto
ASSET_MAP ?= client/assets/common/characters/portraits/asset_map.json
ASSET_COVERS ?= output/effect-covers/generated
FONT_SOURCE ?= output/fonts/NotoSansSC[wght].ttf
FONT_SOURCE_URL ?= https://github.com/google/fonts/raw/main/ofl/notosanssc/NotoSansSC%5Bwght%5D.ttf
FONT_TOOLS_VENV ?= output/fonttools-venv

.PHONY: audit data data-check data-check-content data-check-achievements data-check-textures data-check-images data-check-pool texture-check docs-render assets assets-covers sfx font-source font-subset balance-report \
	protocol protocol-check protocol-rs protocol-rs-check asset-compress asset-compress-check

audit:
	$(PYTHON) scripts/audit_effects.py

data:
	$(PYTHON) scripts/run_parallel.py $(if $(JOBS),--jobs $(JOBS),) \
		"$(PYTHON) scripts/gen_card_data.py" \
		"$(PYTHON) scripts/gen_client_data.py" \
		"$(PYTHON) scripts/gen_achievement_data.py" \
		"$(PYTHON) scripts/gen_text.py"
	$(PYTHON) scripts/gen_server_text.py

# data-check 的九项校验按输入分组：全量入口不变，合并门禁只跑与改动相关的组。
DC_JOBS = $(if $(JOBS),--jobs $(JOBS),)
DC_DOCS = "$(PYTHON) scripts/validate_docs.py"
DC_CARDS = "$(PYTHON) scripts/gen_card_data.py --check" "$(PYTHON) scripts/gen_client_data.py --check"
DC_ACHIEVEMENTS = "$(PYTHON) scripts/gen_achievement_data.py --check"
DC_EFFECTS = "$(PYTHON) scripts/audit_effects.py"
DC_TEXT = "$(PYTHON) scripts/gen_text.py --check" "$(PYTHON) scripts/gen_server_text.py --check"
DC_RENDER = "$(PYTHON) scripts/render_docs.py --check"
DC_TEXTURES = "$(PYTHON) scripts/validate_textures.py"
DC_IMAGES = "$(PYTHON) scripts/validate_image_requirements.py"
DC_RELATIONS = "$(PYTHON) scripts/validate_relations.py"

data-check:
	$(PYTHON) scripts/run_parallel.py $(DC_JOBS) \
		$(DC_DOCS) $(DC_CARDS) $(DC_ACHIEVEMENTS) $(DC_EFFECTS) $(DC_TEXT) $(DC_RENDER) $(DC_TEXTURES) $(DC_IMAGES) $(DC_RELATIONS)

# 内容文档、卡牌数据与文本/派生小节校验。
data-check-content:
	$(PYTHON) scripts/run_parallel.py $(DC_JOBS) \
		$(DC_DOCS) $(DC_CARDS) $(DC_EFFECTS) $(DC_TEXT) $(DC_RENDER) $(DC_RELATIONS)

# 上线池配额硬门禁：单玩法进池上限与任意 5 玩法单局池区间。
# 默认 data-check 只打印告警；正式挑卡或发版前跑本目标。
data-check-pool:
	$(PYTHON) scripts/validate_docs.py --strict-pool

# 成就文档与成就映射校验。
data-check-achievements:
	$(PYTHON) scripts/run_parallel.py $(DC_JOBS) $(DC_DOCS) $(DC_ACHIEVEMENTS)

# 客户端纹理使用点、登记册与图片生成需求校验。
data-check-textures:
	$(PYTHON) scripts/run_parallel.py $(DC_JOBS) $(DC_TEXTURES) $(DC_IMAGES)

# 图片生成需求列表与素材一致性校验。
data-check-images:
	$(PYTHON) scripts/run_parallel.py $(DC_JOBS) $(DC_IMAGES)

# 合并门禁的路径分组：命中哪组只跑哪组；改到生成/校验工具时跑全量。
DATA_CHECK_CONTENT_REGEX ?= ^(docs/current/product/|server/data/current/(relations|client-text)\.json)
DATA_CHECK_ACHIEVEMENT_REGEX ?= ^docs/versions/v0\.2/product/content/achievements/
DATA_CHECK_TEXTURE_REGEX ?= ^(client/|docs/current/technical/client/(textures\.md|image-generation/))
DATA_CHECK_TOOLING_REGEX ?= ^(Makefile$$|make/(content|ai)\.mk$$|scripts/(validate_docs|validate_relations|gen_card_data|gen_client_data|gen_achievement_data|gen_server_text|audit_effects|gen_text|render_docs|validate_textures|validate_image_requirements|run_parallel)\.py$$)

# 纹理使用点与 docs/current/technical/client/textures.md 的登记表比对。
texture-check:
	$(PYTHON) scripts/validate_textures.py

# 重写技能实例与卡牌的派生小节（效果正文、属性派生行、技能索引文本列）。
docs-render:
	$(PYTHON) scripts/render_docs.py

# 美术素材后处理：对映射内的源立绘去水印，派生头像与卡面并重写清单。
assets:
	@[ -f "$(ASSET_MAP)" ] || { echo "assets 需要映射文件 $(ASSET_MAP)（card_id → 源立绘文件名）" >&2; exit 1; }
	$(PYTHON) scripts/process_assets.py --map "$(ASSET_MAP)" \
		--portraits client/assets/common/characters/portraits \
		--avatars client/assets/common/characters/avatars \
		--faces client/assets/common/cards/faces \
		--manifest client/assets/common/asset_manifest.json \
		$(if $(JOBS),--jobs $(JOBS),)

# 效果牌封面后处理：对 <card_id>/*.png 去水印，缩放到 448×584 写入客户端卡面。
assets-covers:
	@[ -d "$(ASSET_COVERS)" ] || { echo "assets-covers 需要封面目录 $(ASSET_COVERS)（<card_id>/*.png）" >&2; exit 1; }
	$(PYTHON) scripts/process_assets.py --covers "$(ASSET_COVERS)" \
		--faces client/assets/common/cards/faces \
		--manifest client/assets/common/asset_manifest.json \
		$(if $(JOBS),--jobs $(JOBS),)

# 默认占位音效：合成波形写入 client/assets/common/audio/，逐卡覆盖不在此生成。
sfx:
	$(PYTHON) scripts/gen_sfx.py

# 源字体（Google Fonts 的 Noto Sans SC 变量字体，OFL）：缺失时下载到 output/ 缓存。
font-source:
	@mkdir -p "$(dir $(FONT_SOURCE))"
	@[ -f "$(FONT_SOURCE)" ] || { \
		echo "下载源字体：$(FONT_SOURCE_URL)"; \
		curl -fL --retry 3 -o "$(FONT_SOURCE)" "$(FONT_SOURCE_URL)"; \
	}

# 内置中文字体子集：字符集取文本表 + ASCII + GB2312；fontTools 缺失时自动建 output/fonttools-venv。
font-subset: font-source
	@if "$(PYTHON)" -c 'import fontTools' >/dev/null 2>&1; then \
		py="$(PYTHON)"; \
	else \
		py="$(FONT_TOOLS_VENV)/bin/python"; \
		if ! "$$py" -c 'import fontTools' >/dev/null 2>&1; then \
			echo "准备 fontTools 环境：$(FONT_TOOLS_VENV)"; \
			"$(PYTHON)" -m venv "$(FONT_TOOLS_VENV)" && \
				"$(FONT_TOOLS_VENV)/bin/pip" install -q --upgrade pip fonttools || exit 1; \
		fi; \
	fi; \
	"$$py" scripts/subset_font.py --text-dir client/text \
		--source "$(FONT_SOURCE)" --output client/assets/common/fonts/NotoSansSC-Regular-subset.ttf

balance-report:
	$(PYTHON) scripts/balance_report.py

protocol:
	$(PYTHON) scripts/run_parallel.py $(if $(JOBS),--jobs $(JOBS),) \
		"$(PYTHON) scripts/gen_protocol_gdscript.py" \
		"$(PYTHON) scripts/gen_protocol_docs.py"

protocol-check:
	$(PYTHON) scripts/run_parallel.py $(if $(JOBS),--jobs $(JOBS),) \
		"$(PYTHON) scripts/validate_protocol.py" \
		"$(PYTHON) scripts/gen_protocol_gdscript.py --check" \
		"$(PYTHON) scripts/gen_protocol_docs.py --check"

protocol-rs:
	cd server && cargo run -q -p protocol-gen

protocol-rs-check:
	cd server && cargo run -q -p protocol-gen -- --check

# 重新生成 client/assets 下全部 PNG 的 VRAM 压缩产物（BPTC + ASTC）。
# 源图未变时按 source_md5 跳过，因此重复执行是增量空跑。
asset-compress:
	cd $(ASSET_COMPRESS_DIR) && cargo run --release -- --input ../../client/assets \
	  --quality $(ASSET_COMPRESS_QUALITY) --backend $(ASSET_COMPRESS_BACKEND)

# 工具自身的测试、静态检查与 60 张卡面的 BC7 质量门禁。
asset-compress-check:
	cd $(ASSET_COMPRESS_DIR) && cargo test --release && cargo clippy -- -D warnings
	cd $(ASSET_COMPRESS_DIR) && cargo run --release -- --input ../../client/assets/common/cards/faces \
	  --quality standard --backend gpu --check

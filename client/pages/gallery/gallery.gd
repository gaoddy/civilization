extends Control
## 卡牌图鉴页：大厅入口，浏览全部卡牌，返回大厅。
##
## 卡牌数据由 `CardDB` 从服务端下载；未就绪时展示加载或失败提示，
## 失败时提供重试，数据到达后重建目录。

var _gallery: CardGallery
var _status_root: GalleryContentStatus
## 已渲染的内容版本：版本未变时不重建目录，避免重连刷新重置筛选。
var _rendered_version := ""


func _ready() -> void:
	UILayout.safe_area(self, PageBackgrounds.surface("gallery"))
	# 页面自带整屏背景，图鉴组件不再叠一层；安全区只约束内容。
	add_child(UIControls.background(PageBackgrounds.ambient("gallery")))
	_gallery = CardGallery.new()
	_gallery.set_anchors_preset(Control.PRESET_FULL_RECT)
	_gallery.set_background_visible(false)
	add_child(_gallery)
	_gallery.closed.connect(_on_closed)
	_gallery.suggestion_submit_requested.connect(_on_suggestion_submit_requested)
	GameStore.suggestion_submitted.connect(_on_suggestion_submitted)
	GameStore.suggestion_failed.connect(_on_suggestion_failed)
	_status_root = GalleryContentStatus.new()
	_status_root.retry_requested.connect(CardDB.fetch)
	add_child(_status_root)
	FrameMaterial.dress_page(self)

	CardDB.content_changed.connect(_refresh)
	CardDB.content_failed.connect(_on_content_failed)
	_refresh()


func _refresh() -> void:
	_gallery.visible = CardDB.is_loaded()
	if CardDB.is_loaded():
		var version := CardDB.content_version()
		if version != _rendered_version:
			_gallery.set_catalog(CardDB.cards.keys(), tr("ui.gallery.back_lobby"))
			_rendered_version = version
	_sync_status()


func _on_content_failed(reason: String) -> void:
	if CardDB.is_stale():
		push_warning("图鉴内容刷新失败，继续使用缓存：%s" % reason)
	else:
		push_warning("图鉴内容不可用：%s" % reason)
	_sync_status()


func _sync_status() -> void:
	var loaded := CardDB.is_loaded()
	_gallery.visible = loaded
	_status_root.set_state(loaded, CardDB.has_failed())


## 建议弹窗提交：网络请求统一走 GameStore，结果经信号回到本页。
func _on_suggestion_submit_requested(
	category: String, target_id: String, content: String
) -> void:
	GameStore.submit_suggestion(category, target_id, content)


func _on_suggestion_submitted() -> void:
	_gallery.finish_suggestion_success()


func _on_suggestion_failed(code: String) -> void:
	_gallery.finish_suggestion_error(code)


func _on_closed() -> void:
	UINavigation.navigate(self, UINavigation.PAGE_LOBBY)


## Android 系统返回：图鉴的筛选面板、详情抽屉由 SystemBack 先收起；
## 没有打开的子浮层时执行与页面返回按钮相同的动作，回大厅。
func system_back() -> bool:
	_on_closed()
	return true

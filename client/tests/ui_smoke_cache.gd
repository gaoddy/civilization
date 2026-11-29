extends Node
## 内容缓存写入落点：临时文件与正式缓存都必须在 user://，不能写进工程目录。
##
## 缓存的临时文件用裸文件名时会被 Godot 解析到 res://；本用例直接调用
## `CardDB._write_cache`，同时断言正式缓存可读、临时文件不残留。

const CACHE_PATH := "user://content_cache.json"
const CACHE_TMP_PATH := "user://content_cache.json.tmp"
const PROJECT_TMP_PATH := "res://content_cache.json.tmp"

var _failures := 0


func _ready() -> void:
    var backup := ""
    var had_cache := FileAccess.file_exists(CACHE_PATH)
    if had_cache:
        backup = FileAccess.get_file_as_string(CACHE_PATH)
    _remove(CACHE_PATH)
    _remove(CACHE_TMP_PATH)
    _remove(PROJECT_TMP_PATH)

    var payload := "{\"version\":\"cache-smoke\",\"cards\":{}}"
    CardDB.call("_write_cache", payload)

    _check(not FileAccess.file_exists(PROJECT_TMP_PATH), "缓存临时文件不应写进 res://")
    _check(FileAccess.file_exists(CACHE_PATH), "写入后应生成 user:// 正式缓存")
    _check(
        FileAccess.get_file_as_string(CACHE_PATH) == payload,
        "正式缓存内容应与写入原文一致"
    )
    _check(not FileAccess.file_exists(CACHE_TMP_PATH), "写入完成后不应残留 user:// 临时文件")

    _remove(CACHE_PATH)
    _remove(CACHE_TMP_PATH)
    _remove(PROJECT_TMP_PATH)
    if had_cache:
        var file := FileAccess.open(CACHE_PATH, FileAccess.WRITE)
        if file != null:
            file.store_string(backup)
            file.close()

    if _failures > 0:
        get_tree().quit(1)
        return
    print("UI_SMOKE_OK")
    get_tree().quit(0)


func _remove(path: String) -> void:
    if FileAccess.file_exists(path):
        DirAccess.remove_absolute(path)


func _check(ok: bool, label: String) -> void:
    if not ok:
        push_error("CACHE_SMOKE_FAIL: " + label)
        _failures += 1

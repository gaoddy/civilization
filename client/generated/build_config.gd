class_name BuildConfig
# 本文件随仓库提交：SERVER_URLS 是各环境默认服务端地址，改地址只改这张表。
# 构建期由 scripts/gen_build_config.py 只改写下面的常量与构建元数据，不改 SERVER_URLS；
# 构建结束由 make 恢复为提交版默认值（空地址、local 环境、空构建元数据）。

const SERVER_URLS := {
	"local": "",
	"dev": "wss://civilization.satori.host/ws",
	"prod": "",
}

## 构建时写入的当前环境地址；为空时使用 SERVER_URLS 中 BUILD_ENV 对应的默认值。
const SERVER_URL := "wss://civilization.satori.host/ws"
const STEAM_APP_ID := 0
const BUILD_ENV := "dev"
const GIT_COMMIT := "a65acede"
const GIT_DIRTY := false
const BUILD_TIME := "2026-12-18T12:31:26Z"


## 当前构建实际使用的服务端地址；空字符串表示回落到平台调试地址。
static func server_url() -> String:
	var baked := SERVER_URL.strip_edges()
	if baked != "":
		return baked
	return str(SERVER_URLS.get(BUILD_ENV, ""))

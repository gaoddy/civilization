# 按管理平台文档构建后启动训练报缺少 ai-train 二进制

状态：已修复待验证

## 现象与复现

- 按文档执行 `make admin-build` 与 `make admin-server-run` 后，在管理客户端点「启动训练」，接口返回 500：`spawn_failed：缺少 ai-train 二进制 server/target/release/ai-train，请先执行 cargo build --release -p ai-train --features train`。
- 稳定复现：`server/target/release/ai-train` 不存在时提交启动训练。

## 影响范围

- 所有经 `admin-build` / `admin-server-run` 启动的训练提交；卡牌浏览与客户端其余功能不受影响。

## 根因

- 所在层：`make/admin.mk` 的 `admin-build` 与 `admin-server-run` 目标。
- 执行管理者启动训练前做 preflight（`server/crates/train-orchestrator/src/orchestrator.rs` 的 `preflight`），要求 release 版 `ai-train` 二进制存在；但两个入口只构建 `admin-server`、`admin-app`、`train-orchestrator`，漏掉 `ai-train --features train`，按文档操作必然触发该失败。

## 修复方案

- `admin-build` 与 `admin-server-run` 增加 `cd server && cargo build --release -p ai-train --features train`。
- 同步 `docs/current/technical/tools/admin-platform.md` 与 `AGENTS.md` 的构建说明。

## 验证方式

- `make admin-build` 后 `server/target/release/ai-train` 存在，启动训练通过 preflight。
- 文档描述与目标一致。

# Rattune 迁至独立仓库

## 决策

把 `tools/rattune` 从文明战旗仓库迁出，放到独立仓库 `/Users/gaoddy/Projects/Rattune`；组件库与主题工具在该仓库内同仓演进。

- 卡牌查看工具保留在本仓库，通过绝对路径 `/Users/gaoddy/Projects/Rattune/crates/rattune` 引用同一份源码，不复制组件与令牌。
- 本仓库移除 `tools/rattune`、`make rattune-check` 与 `docs/current/technical/tools/rattune.md`；组件库检查入口改在新仓库的 `make check`。
- 两边固定同一 Rune rev；升级 Rune 时同步修改卡牌查看工具清单与新仓库根清单。
- 新仓库同时承载主题工具与主题需求，不再把主题相关内容放进本仓库的 `tools/`。

## 原因

- Rattune 定位为通用 Rune 组件库，不再只服务文明战旗；独立仓库让组件、主题工具与文档拥有独立生命周期。
- 主题工具需要独立的版本、运行与发布节奏，放在游戏仓库的开发工具目录里会持续膨胀。
- 使用方引用同一份源码，避免复制导致的组件与令牌分叉。

## 排除的替代方案

- **留在 `tools/rattune`**：主题工具与组件库继续占用游戏仓库的目录与检查入口，无法独立演进。
- **复制快照到本仓库**：两边各自维护，组件与令牌会分叉；与「同一份源码」的要求冲突。
- **发布为 crates.io 或 git 依赖**：当前没有远端仓库与发布流程；先用本地路径，待远端建立后再评估版本化依赖。

## 影响

- 构建卡牌查看工具时，本机需要同时存在 `Civilization` 与 `Rattune` 两个同级目录。
- 本仓库的 `make check` 不再覆盖 Rattune；组件库检查在独立仓库执行。
- 主题工具与主题需求由新仓库维护；本仓库只保留卡牌查看工具与对 Rattune 的引用。
- 历史决策 0013 仍成立；本决策只改变它的仓库落点与检查入口。

## 相关文档

- [决策 0013：采用 Rattune 作为 Rune app 的组件系统](0013-rattune-component-system.md)
- [卡牌查看工具](../current/technical/tools/card-viewer.md)
- 独立仓库：`/Users/gaoddy/Projects/Rattune`（`docs/current/technical/rattune.md`、`docs/requirements/rattune-theme-tool.md`）

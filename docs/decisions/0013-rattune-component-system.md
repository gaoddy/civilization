# 采用 Rattune 作为 Rune app 的组件系统

## 决策

新建共享 crate `tools/rattune`，在 Rune 原语之上提供本项目的组件系统。所有组件都是自由函数，第一个参数是 `Tokens`，返回值是 Rune 的 `El`；控件负责主题外观、触控尺寸、文本对齐与无障碍语义。

- 当前 Rune app（`tools/card-viewer`）全部改用 Rattune 控件，不再直接拼按钮、输入框、页签与芯片的样式链。
- 项目规则写入 `AGENTS.md`：Rune app 优先使用 Rattune 组件。
- 外观以现有 card-viewer 为基线，令牌值取自现有实现，不随本次抽取改版。
- Rune 版本与 card-viewer 固定同一 rev，由 Rattune 单测校验两份 `Cargo.toml` 的 `rev` 集合一致。

## 原因

- 视觉值（颜色、间距、圆角、触控尺寸、文本对齐）散落在 `view.rs`，同一控件在桌面与手机各写一遍；居中缺陷的根因是 `.center()` 只对齐子元素，文本叶子仍按 `Align::Start` 排，同类问题会反复出现。
- 第二个 Rune app 出现时不必重新拼控件；共享 crate 让「优先使用自己的组件」有明确载体。
- 自由函数与 Rune 的函数式 `El` 构建一致，调用点比结构体 builder 更短，比扩展 trait 更能表达「使用组件而不是裸原语」。

## 排除的替代方案

- **基于 `rune-kit` 封装**：`rune-kit` 自带一套 Kit 主题与 macOS 尺寸，和 card-viewer 的深色工具视觉冲突，会引入第二套设计语言。
- **放在 `tools/card-viewer/src/ui/`**：只能在单个 app 内复用，无法承载项目级规则；出现第二个 Rune app 时还要再抽一次。
- **El 扩展 trait 或结构体 builder**：扩展 trait 让调用方仍从裸原语开始，规则约束弱；结构体 builder 样板多，与 Rune 现有写法差异大。

## 执行

- 组件以当前 card-viewer 界面为界：容器、按钮、图标按钮、输入框、页签、芯片、徽章、列表行与状态/空态；不提前实现未使用的控件。
- 新增控件先补令牌与组件测试，再迁移调用点。
- 校验入口：`make rattune-check`、`make card-viewer-check`。

> 2026-12-11 起 Rattune 迁至独立仓库；`tools/rattune` 与 `make rattune-check` 不再存在，组件库改在新仓库执行 `make check`，见[决策 0014](0014-rattune-standalone-repo.md)。

## 相关文档

- [决策 0014：Rattune 迁至独立仓库](0014-rattune-standalone-repo.md)
- [卡牌查看工具](../current/technical/tools/card-viewer.md)

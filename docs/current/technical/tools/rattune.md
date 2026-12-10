# Rattune

> 代码：`tools/rattune`、`make/tool.mk`
> 验收：`make rattune-check`

Rune app 的项目组件系统。所有组件是自由函数，第一个参数是 `Tokens`，返回 Rune 的 `El`；控件负责主题外观、触控尺寸、文本对齐与无障碍语义。

## 1. 结构

```text
tools/rattune/
  src/tokens.rs     // Tokens / Colors / Space / Radius / Typography / Sizes / Motion
  src/layout.rs     // screen / bar / panel / sheet / scroll / split
  src/controls.rs   // button / icon_button / text_field / tab / tab_bar / chip / badge / row_surface / list_row
  src/feedback.rs   // status / empty_state / section_title / field_row / placeholder
  tests/            // 居中、触控尺寸、无障碍语义与 Rune rev 一致性
```

## 2. 令牌

`Tokens::new(dark)` 生成一套令牌：

- 颜色：`bg`、`surface`、`border`、`text`、`muted`、`accent`、`danger`、`shadow`、`hover`、`press`；前五项沿用 `rune::tok::theme(dark)`，强调色取 `tok::accent(0)`，错误色取 `tok::accent(2)`。
- 间距：`xs` 2、`sm` 4、`md` 8、`lg` 12、`xl` 16、`xxl` 24。
- 圆角：`badge` 5、`row` 4、`sm` 6、`chip` 10、`md` 8、`lg` 12、`xl` 14、`xxl` 16、`sheet` 22。
- 字体：`body`、`label`、`title`、`section`、`mono`，取 `rune::tok::type_`。
- 尺寸：`control` 32、`touch` 44、`row` 34、`phone_row` 64、`tab_bar` 56、`screen_pad` 16。
- 动效：`tok::motion::SNAPPY`。

## 3. 组件行为

- `button`、`icon_button`、`TabStyle::Fill` 页签默认水平与垂直居中；`text_field` 默认垂直居中，文本从左起排。
- 触控控件最小高度 44；`icon_button` 为 44×44。
- `button` 与 `icon_button` 使用 `role("button")`，无障碍名默认取按钮文案或传入的标签；页签使用 `role("tab")` 与 `a11y_selected`。
- 选中态统一取强调色与表面色；未选中态使用背景色与弱化文本；`hover` / `press` 使用主题覆盖色。
- `list_row` 在触控形态追加 `›`；`row_surface` 只提供可点行外观，内容由调用方追加。

## 4. 使用

```rust
let t = Tokens::new(cx.system_dark());
controls::button(&t, "连接", ControlSize::Touch, |s: &mut State| s.connect())
    .key("connect");
```

- 控件返回 `El`，调用方继续链式设置 `key`、宽度与事件。
- 安全区、窗口尺寸与键盘回避仍由 app 计算，Rattune 只提供容器与控件。
- 当前组件清单以已有界面为界；新增未使用的控件前先有页面需求。

## 5. Rune 版本

`tools/rattune/Cargo.toml` 与 `tools/card-viewer/Cargo.toml` 固定同一 Rune rev，并各自带相同的 `[patch.crates-io]` 宿主依赖。`tests/manifests.rs` 读取两份清单，断言 `rev` 集合一致；任一侧升级都要同步另一侧。

## 6. 校验

- `make rattune-check`：`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test`。
- 组件测试覆盖居中、触控尺寸与无障碍 role/label；manifest 测试覆盖 Rune rev 一致性。

## 相关

- [卡牌查看工具](card-viewer.md)
- [决策记录 0013](../../../decisions/0013-rattune-component-system.md)

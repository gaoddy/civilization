# 启动画面

> 状态：已实现
> 成品：`client/boot_splash.png`（640×360、RGBA、透明底）
> 源文件：`client/boot_splash.svg`（矢量，`viewBox` 640×360）
> 画面基线与验收：见[图片素材索引](../assets.md) §2.7

## 1. 构图

- 透明底 640×360，由 `client/project.godot` 的 `application/boot_splash/bg_color` 铺深墨 `#070a0f`（`color-bg`）；图片默认 `stretch_mode=Keep` 居中按窗口等比缩放，`use_filter=true`。不显示 Godot 默认标志。
- 主形取应用图标 `client/icon.svg` 的断环、暖铜盘面与星，去掉方形背景、颗粒层与圆角；外径约占画布高度 55%，中心位于 (320, 132)。
- 主形后叠一圈低透明度金色径向晕（`#f0c66b`，中心不透明度 0.16 过渡到 0）。
- 下方是「文明战旗」字标：内置 Noto Sans SC 子集转为轮廓路径，填充图标同款金色渐变（`#ffeec0 → #a2761f`），字号 46、字距 8、基线 y=280；再下一行英文副标 `CIVILIZATION BANNER`，字号 11.5、字距 5.2、基线 y=312、色值 `#8494ac`（`color-text-muted`）。
- 无多余装饰；主形与字标整体居中，三端窗口比例下都不裁切。

## 2. 导出

1. 以 `client/boot_splash.svg` 为唯一源，按 640×360、透明背景渲染 PNG，覆盖 `client/boot_splash.png`；SVG 内的文字已转为路径，不依赖系统字体。
2. `client/project.godot` 保留启动画面配置：

```ini
boot_splash/bg_color=Color(0.027451, 0.0392157, 0.0588235, 1)
boot_splash/show_image=true
boot_splash/image="res://boot_splash.png"
boot_splash/use_filter=true
```

3. 启动画面不在 `make asset-compress` 范围内；替换后运行 `make client-import`，再重跑需要的导出目标。

## 3. 验收

- `make client-run` 启动时窗口先显示深墨底、居中品牌主形与字标，不出现 Godot 默认标志；背景色 `#070a0f` 与页面背景衔接，无黑边或白边。
- 导出的客户端包启动同样显示该启动画面。
- 透明 PNG 在深色底上没有方形噪点、滤镜区域色块或边缘硬线；主形与字标在 1280×720 窗口下清晰可读。

## 4. 版本记录

| 版本 | 日期 | 内容 | 结果 |
| --- | --- | --- | --- |
| v1 品牌启动画面 | 2026-12-18 | 断环托星主形 + 暖铜盘面 + 「文明战旗」金渐变字标与英文副标，接替 Godot 默认启动画面 | 当前成品 |

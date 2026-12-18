# Godot 客户端

本文是客户端技术文档的入口，列出本目录文档与代码位置；不重复正文。

| 文档 | 内容 | 代码位置 |
| --- | --- | --- |
| [Godot 客户端](client.md) | 工程结构、`GameStore`/`Net`/`CardDB` 职责、六场景、生成物与命令、运行方式、验收、桌面端与移动端导出、美术素材层与音效层 | `client/`、`Makefile` |
| [纹理登记册](textures.md) | 运行时纹理槽、铺纹理的组件、替换与新增流程、自动校验 | `client/assets/`、`scripts/validate_textures.py` |
| [图片生成](image-generation/README.md) | 图片生成任务与需求列表、生成工具、四套资源包 prompt、卡面/技能图标/应用图标/启动画面 | `client/assets/`、`client/icon.svg`、`client/boot_splash.svg`、`scripts/` |
| [跨设备一致性](cross-device-consistency.md) | 桌面、iPhone 与 iPad 的布局、内容框、安全区与页面背景行为 | `client/ui/base/layout.gd`、`client/autoload/screen_profile.gd` |
| [客户端发布](release.md) | 三端商店发布入口、fastlane lane、凭证文件、版本号规则与排查 | `fastlane/`、`make/release.mk`、`scripts/android_version_code.py` |

客户端为 Godot 4 + GDScript，页面入口见 [Godot 客户端](client.md)；遗留事项见 [v0.1 待确认事项](../../../versions/v0.1/open-questions.md)。

## 相关文档

- [技术现状索引](../README.md)
- [客户端 UI](../../product/ui/README.md)

# Apple 签名与公证

本文登记「Apple 签名与公证」需求；不描述接口、表结构与实现方案。

## 编号、状态与实现版本

- 编号：R-PLAT-REL-007
- 类型与模块：平台与发行 / 发行与商店
- 状态：待确认
- 实现版本：待定
- 历史编号：R007、PLAT-07

## 背景与目标

macOS 产物需要 Developer ID 签名与公证后才能直接分发；相关账号与证书尚未准备。

## 需求规则与验收

- Apple Developer ID 与公证账号就绪
- macOS 签名证书配置
- 产物通过公证并可直接打开

验收：macOS 产物完成签名与公证，用户双击可打开且无安全提示阻断。

## 排除项

- 不做 iOS App Store 与 TestFlight 分发

## 待定夺事项

| 编号 | 事项 | 影响 | 提出日期 |
| --- | --- | --- | --- |
| Q001 | 签名主体与公证账号归属 | 影响 macOS 分发与后续版本签名连续性 | 2026-11-25 |

## 定夺记录

无

## 关联文档

- [v0.2 版本入口](../versions/v0.2/README.md)
- [移动端适配（iOS）](../current/product/ui/mobile-adaptation.md) §7
- [TestFlight 内测分发](testflight-distribution.md)（R-PLAT-REL-055）
- [客户端发布（Fastlane）](../current/technical/client/release.md)

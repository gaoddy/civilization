# TestFlight 内测分发

本文登记「TestFlight 内测分发」需求；只写产品规则与验收，不描述接口、表结构与实现方案。

## 编号、状态与实现版本

- 编号：R-PLAT-REL-055
- 类型与模块：平台与发行 / 发行与商店
- 状态：已确认
- 实现版本：v0.2

## 背景与目标

iOS 已能导出真机开发包；需要一个不进入 App Store 正式审核的内测分发通道，让测试成员通过 TestFlight 安装构建。

## 需求规则与验收

- TestFlight 内测分发通过 `make release-ios-testflight ENV=dev|prod` 构建 App Store 签名 IPA 并上传。
- 构建号默认取当前 TestFlight 最新构建号 +1；可用 `CIVILIZATION_IOS_BUILD_NUMBER` 指定。
- 上传使用 App Store Connect API Key，凭证不进入仓库。
- 只做 TestFlight 内测分发，不做 App Store 正式提交与审核。
- 与 `R-PLAT-REL-007` 的 macOS 公证互不替代：TestFlight 不覆盖 macOS 分发，macOS 公证也不构成 iOS 分发。

验收：`make release-ios-testflight ENV=<dev|prod>` 成功退出，App Store Connect 的 TestFlight 出现本次构建（处理完成后），并可分配给内测组。

## 排除项

- App Store 正式提交与审核。

## 待定夺事项

无

## 定夺记录

无

## 关联文档

- [客户端商店发布](../current/technical/client/release.md)
- [Apple 签名与公证](apple-signing-notarization.md)
- [Google Play 发布配置](google-play-release.md)

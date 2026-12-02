# 文档索引

本文是仓库文档总索引，列出目录职责、版本入口与跨版本文档；不重复正文内容。

## 目录职责

| 路径 | 职责 |
| --- | --- |
| [versions/](versions/README.md) | 未实现版本的规划与目标形态 |
| [current/](current/README.md) | 当前代码已实现的状态；只写现状，不复制版本规划 |
| [releases/](releases/README.md) | 已发布版本的更新内容 |
| [decisions/](decisions/README.md) | 跨版本的已采用决策与已否决请求 |
| [requirements/](requirements/README.md) | 全部产品需求的总表与单个需求文档 |
| [content-backlog/](content-backlog/README.md) | 未排期的内容素材、设计库存与参考名单 |
| [assets/](assets/README.md) | 素材原始文件：设计参考用的矢量源与深底预览，不进入运行时 |
| `plan/` | 实施计划，本地保留、不提交 |

仓库根目录 `.superpowers/` 存放 superpowers 生成的设计、计划与报告，本地保留、不提交；不属于 `docs/` 结构。

## 版本

| 版本 | 状态 | 文档 |
| --- | --- | --- |
| v0.1 | 已完成 | [v0.1](versions/v0.1/README.md) |
| v0.2 | 规划中 | [v0.2](versions/v0.2/README.md) |
| v0.3 | 规划中 | [v0.3](versions/v0.3/README.md) |

版本状态与后续版本的内容增量见[版本总览](versions/README.md)。

## 跨版本文档

| 文档 | 内容 |
| --- | --- |
| [版本路线与风险](version-roadmap.md) | 开发顺序、里程碑、各版本内容增量、风险与止损线 |
| [销量预测](sales-forecast.md) | 分档销量预测、四层预测方法与达成目标的执行清单 |
| [销量预测外部数据](sales-forecast-sources.md) | 预测引用的外部数据、原始值、获取方式与已知偏差 |

## 数据与校验

卡牌实体文档是唯一数据源，索引于[卡牌索引](current/product/content/entities/cards/README.md)；32 张英雄卡在 `content/entities/heroes/` 单独索引于[英雄卡索引](current/product/content/entities/heroes/README.md)；一致性由 `python3 scripts/validate_docs.py` 校验。

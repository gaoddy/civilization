# 个人主页

> 状态：已实现
> 场景：`client/pages/profile/profile.tscn`
> 脚本：`client/pages/profile/profile.gd`
> 验证：`make client-smoke SMOKE=ranked`（`client/tests/ui_smoke_ranked.tscn`）

## 1. 目的、入口与返回

- 目的：展示玩家的当前段位、当前积分、历史最高段位、前 4 名比例与最近 10 局名次。
- 入口：
  - 大厅右栏的玩家卡，查看本人主页，返回页为大厅。
  - 排行榜页点击任意一行，查看该玩家主页，返回页为排行榜。
- 返回：页头「返回」按钮或 Android 系统返回，回到进入时的页面。

## 2. 结构层级

```text
软件背景 PageBackground（bg_profile.png，整窗 cover）
└─ 页面容器 PageBody → PageSurface（结构框架 bg_profile_surface.png，设计画布尺寸）
└─ 外边距 space-2xl
   └─ 纵向根容器（间距 space-lg）
      ├─ ProfileHeader：标题「个人主页」绝对居中，BackButton「返回」贴右
      └─ ProfileScroll（纵向滚动，禁用横向滚动）
         └─ ProfileContent（至少铺满可视高度）
            ├─ ProfileStatusWrap / ProfileStatus：加载态提示
            └─ ProfileColumns（桌面横向两栏，手机纵向单列，间距 space-lg）
               ├─ ProfileIdentityCard（raised，桌面吸收左栏整高）
               │  ├─ ProfileAvatar：玩家头像，桌面 76 / 手机 56
               │  ├─ ProfileName：显示名
               │  └─ 「当前段位」+ ProfileTier：段位名，金字强调
               └─ ProfileMain（纵向，吸收剩余高度）
                  ├─ ProfileStats：三格等宽数据格（sunken）
                  │  ├─ 「当前积分」ProfileRating
                  │  ├─ 「历史最高段位」ProfileHighestTier
                  │  └─ 「前 4 名比例」ProfileTop4
                  └─ ProfileRecentCard（raised，吸收剩余高度）
                     ├─ 标题「最近 10 局」+ 右侧「共 N 局」
                     └─ 不可见 / 空态提示，或 ProfileRecent
                        └─ ProfileRecentRow（逐行战绩，row 面板）
                           ├─ Placement「第 N 名」：冠军金色、二至三名高亮、其余次要文本
                           ├─ Delta「+Δ 分」：正数绿色、负数红色
                           └─ After「结算后积分」：右对齐次要文本
```

- 加载态只显示 `ProfileStatus`；资料就绪后整块替换为 `ProfileColumns`，两种状态不并存。
- 区块由共享 `PageHeader`（`client/ui/base/page_header.gd`）与 `client/pages/profile/` 下的组件承载：`ProfileIdentityCard`（身份卡）、`ProfileStatsRow`（数据三联）、`ProfileRecentCard`（最近战绩卡与单局行）、`ProfileLoadingHint`（加载态）；页头节点名仍为 `ProfileHeader`，与上图一致，页面入口只做骨架、装配与状态订阅。
- 桌面为「身份卡 + 数据与战绩」两栏：身份卡占左栏整高，右栏数据三联固定在上、战绩卡吸收剩余高度。
- 手机为单列：身份卡改横向一行（头像 + 名称与段位），数据三联与战绩卡依次向下，整页滚动。
- 最近战绩不可见时只显示「最近战绩仅本人与好友可见」，前 4 名比例显示占位「—」；没有战绩时显示「暂无最近战绩」。
- 返回按钮与图鉴头部统一为方角工具栏按钮（`ToolbarButton`，方角、无引导流光），见 [toolbar-button.md](../components/toolbar-button.md)。

## 3. 状态清单

| 状态 | 触发 | 表现 |
| --- | --- | --- |
| 加载中 | 进入页面且尚无目标玩家资料 | 显示「正在加载个人主页」 |
| 本人或好友 | `recentVisible = true` | 展示当前段位、积分、历史最高段位、前 4 名比例与最近 10 局 |
| 非好友 | `recentVisible = false` | 展示基础段位与积分；最近战绩隐藏，前 4 名比例显示占位 |
| 无最近战绩 | `recentVisible = true` 且 `recent` 为空 | 显示「暂无最近战绩」 |
| 收到他人旧结果 | `PlayerProfile.playerId` 与目标不一致 | 保持加载态，不串号展示 |

## 4. 数据来源

| 数据 | 来源 |
| --- | --- |
| 目标玩家 | `GameStore.profile_target`；为空时服务端按本人返回 |
| 昵称、积分、段位、最高段位 | `PlayerProfile.displayName`、`rating`、`tier`、`highestTier` |
| 头像 | `PlayerProfile.avatarId`，按 id 取本地素材，缺失回退默认头像（[头像块](../components/user-avatar.md)） |
| 最近战绩可见性 | `PlayerProfile.recentVisible` |
| 前 4 名比例 | `PlayerProfile.top4Ratio`（0–1），页面按百分数展示 |
| 最近战绩 | `PlayerProfile.recent[]`：`placement`、`ratingDelta`、`ratingAfter`、`finishedAt`（页面展示前三项） |

- 统计口径、可见性与最近 10 局截断全部由服务端决定；客户端只做字段搬运与百分数格式化。
- 段位展示经 `ui.tier.<id>` 取文案；历史最高段位按服务端按当前配置计算的结果下发。

## 5. 适配

- 页面内容固定 16:9 居中；桌面与 iPad 以 1280×720、iPhone 以 960×540 为设计基准。
- 桌面两栏：左栏身份卡宽度取 `profile-side-width`，右栏吸收剩余宽度；手机单列，两栏改纵向堆叠。
- 内容至少铺满可视高度，资料不足一屏时身份卡与战绩卡仍撑开；超过一屏时整页纵向滚动，手机档位不裁切。
- 头像、数据格高度与战绩列宽走 `UITheme.stage_metric`：手机取 `<令牌>-compact`，桌面取原值。
- 资料在每次收到 `PlayerProfile` 时重建；返回页由进入入口写入并保持不变。

## 6. 关联

- 排行榜：[leaderboard.md](leaderboard.md)
- 结算页：[result.md](result.md)
- 通用交互：[interactions.md](../interactions.md)

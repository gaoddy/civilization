# 玩家头像

> 状态：已实现
> 入口：`UserAvatar.create(avatar_id, size, border_color)`，`client/ui/business/user_avatar.gd`

## 用途

表示一名玩家的头像：继承 [头像框](avatar-frame.md) 的圆角裁切与描边，按头像 id 取本地 `ua_<id>.png` 素材铺满。玩家头像与英雄头像分属两套资源，不显示名字首字；空 id 或素材缺失时回退默认头像 `ua_default.png`，因此任何玩家都有可显示的头像。

## 属性

| 属性 / 方法 | 类型 | 说明 |
| --- | --- | --- |
| `create(avatar_id, size := 48, border_color := null)` | `UserAvatar` | 构建头像块；`border_color` 为 `null` 时取 `color-border-strong`，选中态由调用方传 `color-accent` |
| `path_for(avatar_id)` | `String` | 按 id 拼 `res://assets/common/characters/user_avatars/ua_<id>.png`；空 id 或文件缺失时回退 `ua_default.png` |
| `texture_for(avatar_id, size)` | `Texture2D` | 指定像素尺寸的纹理，供按钮图标等非 `AvatarFrame` 位置使用；按 `id@size` 缓存缩放结果 |

- 尺寸由调用方 `custom_minimum_size` 决定，组件内部子节点全部用满幅锚点，不参与容器布局。
- 素材为 256×256 方形；头像图按 `STRETCH_KEEP_ASPECT_COVERED` 铺满并由框的 `radius-md` 圆角裁切。

## 变体与状态

- 无变体；描边色随入参变化：常态 `color-border-strong`，选中与本人 `color-accent`。
- 封面底色固定取 `color-surface-raised`，与深色主题一致。
- 不使用玩法色与名字首字：没有「无素材」的可见状态，默认头像始终可加载。

## 事件

无。

## 禁用场景

- 不用于英雄、随从与法术，那些位置使用 [头像块](avatar.md) 或英雄卡。
- 不承载点击、选择与业务数据；选中态由所在页面（如头像弹窗网格）另行处理。
- 不显示对局内的准备、淘汰与血量信息，这些由所在页面叠加。

## 使用者

- 账号页「头像」板块：当前头像 64px（accent 描边）+ 名称 + 「更换头像」；弹窗网格内 56px，选中项 accent 描边。
- [大厅](../pages/lobby.md) 玩家卡：本人头像取 `GameStore.avatar_id`，accent 描边。
- [房间等待页](../pages/room.md) 座位格：26px，本人 accent 描边、他人 `color-border-strong`；空位不使用本组件，改为虚线框加号。
- [个人主页](../pages/profile.md) 头部：56px 头像 + 昵称。
- [排行榜](../pages/leaderboard.md) 行：24px 图标，取 `texture_for` 并置于文字左侧。
- 好友列表、好友申请与最近对手行（`client/ui/business/social/`）：28px 头像置于行首。

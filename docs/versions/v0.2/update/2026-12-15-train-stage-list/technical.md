# 训练启动阶段列表：技术方案

> 状态：已实现
> 代码：`admin/admin-server`、`admin/admin-app`

产品规则见同目录 [product.md](product.md)。参数仍存全 run 一份的 `run-meta.params`，本次不改数据模型与启动协议；改动集中在启动表单结构、旧数据候选来源与新增一个只读接口。

## 1. 服务端

### 1.1 新增 `GET /api/reuse-options`

- 扫描 `ai-runs/<当前卡表指纹>/` 下全部分支与 run，读取 `run-meta.json`，用现有 `stages::reuse_candidates` 判定六个产物阶段的产物是否齐备；只把 `available` 的候选纳入结果。
- 响应：

```json
{
  "catalog_hash": "<当前卡表指纹>",
  "stages": [
    {
      "stage": "board-pairs",
      "name": "棋盘对",
      "options": [
        {"run_id": "s15", "branch": "develop", "created_at": "2026-12-11 10:00:00", "path": "/…/board-value/pairs.jsonl"}
      ]
    }
  ]
}
```

- `stages` 固定为六个可复用阶段，顺序与阶段表一致，无候选时 `options` 为空数组。
- 阶段内按 `created_at` 倒序；其他卡表指纹目录不扫描，旧 run 无 `run-meta.json` 时跳过。
- 读取任一 run 失败只跳过该 run，不让整表失败。
- 同一份产物被多个 run 引用（新 run 复用了旧 run 的某阶段）时只保留产物所在的那个 run：按「产物在自己目录里」优先去重，再按创建时间倒序展示，避免同一路径出现两个候选。

### 1.2 移除 `GET /api/runs/{id}/reuse-sources`

唯一消费者是启动表单的来源 run 芯片，随本次改动一并移除；`POST /api/runs` 的 `reuse` 仍按路径接收，`resolve_reuse` 校验不变。

### 1.3 启动校验

- 不新增校验规则：`stages::validate_selection` 仍是「启用阶段与复用路径互斥」「被启用阶段依赖的未启用产物阶段必须有来源」。
- 客户端把「启用」映射为 `stages` 数组、「选了旧数据」映射为 `reuse.<key>`，三态中的跳过我两者都不写。

## 2. 客户端

### 2.1 状态

- `State` 增加 `reuse_options: Vec<StageReuseOptions>`、`reuse_options_seq`；`StageReuseOptions { stage, options: Vec<ReuseOption{run_id, created_at, path}> }`。
- `show_start_sheet` 打开抽屉时拉取 `/api/reuse-options`；失败写 `form.reuse_notice`，表单仍可编辑。
- `select_reuse(stage_key, Option<path>)`：选路径时写入 `form.reuse[..].path` 并把该阶段设为不启用；`None` 清空路径、阶段保持不启用（跳过）。
- 删除 `form.reuse_source`、`select_reuse_run`、`apply_reuse_sources`、`clear_reuse`、`form.advanced_open`。

### 2.2 表单结构

```
[启动训练]                    [参数说明] [取消]
RUN_ID [____]        [默认] [快速诊断]
── 滚动 ──
阶段卡片 ×10
  [开关 阶段名]                        本次执行 / 复用旧数据 / 跳过
  启用：参数行（按阶段归属）
  不启用：旧数据 [不共用] [s15 · 12-11] …
[启动训练]
```

- 卡片用 `container::card()`；启用用 `controls::toggle`（无障碍名即阶段名），旧数据候选用 `controls::chip`，横排可横滚。
- 参数网格沿用 `auto_fit_columns(320.0)`，窄窗口回落单列。
- 「参数说明」开关沿用 `form.help_open`，控制每个参数行下方的说明。

### 2.3 阶段与参数归属

| 阶段 | 数字参数 | 选择参数 |
| --- | --- | --- |
| 棋盘对 | 棋盘对局数、种子 | 特征消融 |
| 棋盘估值 | 种子 | — |
| 教师演示 | 教师演示局数、演示分片局数、种子 | 特征消融 |
| 行为克隆 | 行为克隆轮数、种子 | — |
| 行为克隆门槛 | — | — |
| 单座位构筑 | 单座位构筑局数、每批局数、构筑评测种子、种子 | 特征消融、续跑模式 |
| 八人完整对局 | 完整对局局数、每批局数、种子 | 势函数、特征消融、续跑模式 |
| 快照评选 | 快照评测种子 | 特征消融 |
| 最终评测 | 最终评测种子、锚点 | 特征消融 |
| 报告 | — | — |

- 共用参数读同一份 `form` 字段，任一卡片内修改即时反映到其他卡片。
- 参数标签、占位与说明沿用现有文案。

## 3. 验证

- 服务端：`/api/reuse-options` 集成测试覆盖「只列当前卡表指纹」「只列产物齐备的阶段」「按时间倒序」。
- 客户端：无头渲染测试覆盖三档宽度不横向溢出、开关态切换参数区与旧数据区、选择旧数据后阶段不启用且路径写入请求体、共用参数同步；`make admin-check`。
- 文档：`docs/current/technical/tools/admin-platform.md`、`docs/current/technical/ai-bot-training.md` 与需求文档同步。

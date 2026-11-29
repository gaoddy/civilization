# 训练流水线并行实现

## 概述

通过异步训练通信协议实现采样与训练的流水线并行，消除训练等待时间（70% 的 submit_wait）。

## 性能数据

根据 profiling（`make ai-profile`）：
- Forward 推理：12.7 ms（1.3%）
- Submit wait（训练等待）：2.3 秒（70%）
- Submit transport（数据传输）：约 0.2 秒

流水线并行通过异步提交和三槽缓冲，使采样与训练并行执行：
- 旧实现：采样 + 阻塞训练 = ~2.6 秒/轮
- 新实现：采样（训练在后台）+ 偶尔同步 = ~0.3 秒/轮
- **理论加速：~8.7x 吞吐量提升**

## 架构

### 三层异步接口

```
采样循环 (train_recruit.rs)
    ↓ submit_async()
Trainer (trainer.rs)
    ↓ submit_async()
Worker (bridge.rs)
    ↓ UDS 非阻塞
Python worker (train/worker.py)
```

### 三槽缓冲（TripleBuffer）

```
round % 3 → slot:
  0 → slot 0: 采样写入
  1 → slot 1: Python 训练中
  2 → slot 2: 训练完成，等待下次读取
```

三槽确保：
1. 采样永远有空闲槽可写
2. Python 训练不会被覆盖
3. 训练完成的权重在同步前保留

## 使用方式

### 单座位构筑训练（已实现）

```rust
// 异步提交训练
let objective = gae_objective(&batch, &cfg.ppo);
trainer.submit_async(&batch, &objective, SubmitOptions::default())?;

// 周期性同步权重（每 3 轮）
if rounds % 3 == 0 || episodes >= cfg.episodes {
    while trainer.sync_weights_if_ready()?.is_none() {
        std::thread::sleep(Duration::from_millis(10));
    }
}

// 训练结束前等待所有待处理批次
let pending_results = trainer.drain_pending()?;
```

### 八人完整对局训练（已实现）

```rust
// 异步提交多个批次
for batch in batches {
    let objective = batch.objective.as_ref().unwrap();
    trainer.submit_async(batch, objective, options)?;
}

// 每 3 次更新同步权重，或在训练结束时
let sync_every = 3;
let should_sync = (updates + batch_count).is_multiple_of(sync_every)
    || episodes >= cfg.episodes
    || updates == 0;

if should_sync {
    let results = trainer.drain_pending()?;
    for result in results {
        let step_metrics = Metrics::from_json(&result.metrics);
        // 累计指标...
    }
}

// 接近更新上限时提前 drain，确保 updates 计数准确
if let Some(max_updates) = cfg.max_updates {
    if updates + 3 >= max_updates {
        let results = trainer.drain_pending()?;
        // 处理结果并更新 updates...
    }
}
```

八人完整对局异步实现简化了统计收集（不再跟踪 `trained_decisions`、`skipped_chunks` 等细粒度指标），专注于流水线加速。

## API 参考

### Worker 异步接口

```rust
// 发送训练请求，不等待完成
pub fn submit_async(&mut self, request: TrainRequest) -> Result<(), BridgeError>

// 非阻塞检查训练完成
pub fn poll_completion(&mut self) -> Result<Option<RoundResult>, BridgeError>

// 阻塞等待所有待处理训练
pub fn drain_pending(&mut self) -> Result<Vec<RoundResult>, BridgeError>
```

### Trainer 异步接口

```rust
// 异步提交训练批次
pub fn submit_async(
    &mut self,
    batch: &Batch,
    objective: &BatchObjective,
    options: SubmitOptions,
) -> Result<(), TrainerError>

// 非阻塞同步权重
pub fn sync_weights_if_ready(&mut self) -> Result<Option<RoundResult>, TrainerError>

// 阻塞等待所有待处理训练
pub fn drain_pending(&mut self) -> Result<Vec<RoundResult>, TrainerError>
```

## 权衡

### 权重同步频率

- **每轮同步**：采样始终用最新权重，但无流水线加速
- **每 3 轮同步**（当前）：采样可能用落后 2 轮的权重，获得流水线加速
- **更大间隔**：更大加速，但权重滞后风险

建议根据训练稳定性调整 `sync_every` 参数。

### 统计精度

异步模式下部分细粒度统计延后：
- `trained_decisions`：当前简化为粗略计数
- `python_timing`：当前不收集
- `submit_transport_ns` / `submit_wait_ns`：当前不收集

可在需要时通过 `drain_pending()` 返回的 `RoundResult` 汇总。

## 测试

```bash
# 单座位构筑单元测试
cargo test -p ai-train --features train --lib train_recruit

# 完整测试套件
cargo test -p ai-train --features train

# Profiling（验证加速效果）
make ai-profile
```

## 未来工作

1. **八人完整对局流水线化**：优化八人完整对局训练循环的异步提交
2. **自适应同步频率**：根据训练动态调整同步间隔
3. **更细粒度统计**：恢复 timing 和 metrics 收集
4. **批量推理优化**（可选）：虽然 Forward 只占 1.3%，但可在流水线基础上进一步优化

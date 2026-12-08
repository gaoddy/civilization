# 战斗演出推进读取已释放的原卡报 freed instance

状态：已修复待验证

## 现象与复现

- 战斗演示播放期间控制台报 `SCRIPT ERROR: Trying to assign invalid previously freed instance.`，堆栈落在 `CombatFx._advance_flashes`（同类条目在受击回弹时落在 `_advance_punches`）。
- 触发条件是命中反馈尚未结束时目标阵亡：固定节拍 320ms 下，攻击在 320ms 命中并开启 180ms 闪光与 280ms 受击回弹，阵亡动作在 640ms 落地，条目在阵亡帧之后仍留在演出层。
- 用例：`ui_smoke_combat` 的 `_check_flash_after_card_free` 按 50ms 小步推进并在步间 `await get_tree().process_frame`，让阵亡卡的 `queue_free()` 在帧末真正执行，再推进一帧即复现；修复前日志中出现上述 SCRIPT ERROR。

## 影响范围

- 客户端战斗演示的命中反馈（闪光、受击回弹）与复生 / 召唤淡入；不影响规则结算、动作序列与网络协议。
- 同根因的三处条目一并覆盖：`_advance_flashes`、`_advance_punches`、`_advance_appears`，以及命中时取目标的 `_strike`。
- 演出只是报错中断，画面继续推进；不改变对外行为。

## 根因

- 所在层：`client/pages/game/combat_fx.gd` 的逐帧推进循环。
- 这些条目直接保存阵容行持有的原卡引用。阵亡动作落地后，`GameCombatView._render_combat_rows` → `_reconcile_row` 对不再存活的卡执行 `remove_child` + `queue_free()`，节点在当前帧末真正释放。
- 下一帧 `advance` 把 `entry["node"]` 直接赋给带类型变量（`var card: Control = flash_entry["node"]`）。GDScript 对已释放实例的带类型赋值本身就会抛错，因此写在赋值之后的 `is_instance_valid(card)` 永远不会执行，条目也无法被丢弃。
- 缺失的校验：有效性判断必须在赋值之前、对字典里的 `Variant` 做；此前冒烟用例用大步长同步调用 `_process`，帧间没有让 `queue_free()` 执行，覆盖不到该场景。
- 用户堆栈落在 `_advance_flashes`、冒烟先命中 `_advance_punches`，只是阵亡帧与条目剩余时长的时间边界不同，属于同一根因。

## 修复方案

- `combat_fx.gd` 的 `_advance_flashes`、`_advance_punches`、`_advance_appears`：先 `is_instance_valid(entry["node"])` 校验，失败即移除条目并跳过，再赋给 `Control` 局部变量。
- `_strike` 同样先校验 `flight["target"]`，目标已释放时不产生闪光、冲击与飘字。
- 只改演出层；`clear()`、`reset()` 与阵容行回收路径不变。

## 验证方式

- 失败用例（修复前失败、修复后通过）：`_check_flash_after_card_free`。修复前 `make client-smoke SMOKE=combat` 日志出现 SCRIPT ERROR 并以非 0 退出；修复后打印 `UI_SMOKE_OK`、退出 0。
- 回归：`make client-smoke SMOKE=combat` 全部用例；`make client-check TESTS=test_client_style,test_client_boundary`。

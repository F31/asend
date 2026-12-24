# M0.4t 文件数据错误通过 STATE 原因上报

- 日期：2026-12-22
- 范围：M0.4t（WRITING 数据语义错误时暂停任务并通过 C 发送 STATE(PAUSED, route_epoch, reason)；纯 IO/断开仍静默暂停）
- 工作目录：`/mnt/e/projects/asend`（Git，分支 `main`，基线 `ced306f`，本次改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**票据/OPEN 错误 STATE、REJECT 帧、三次摘要错误终止、CHECK/READY/COMMITTING 超时、RESUME 重放/并发 BUSY、正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/transfer/receive.rs`：WRITING 数据循环 Err(error) 分支：
  - 保留 `pause_on_disconnect` 暂停与后续等待 D/RESUME；
  - 仅当错误为语义错误（BadBlock/OutOfOrder/BlockHashMismatch/IdConflict/MissingBlock）时构造并发送 `State { transfer_id, state, route_epoch: epoch, reason: Some(error.to_string()), failed_file_id: None }`；
  - IO/TLS 断开错误不发送额外 STATE，保持原有断开暂停行为。
- 新增 `crates/asend-core/tests/m0_4_file_errors.rs`；更新 `WORK.md` 与 OpenSpec。

## 过程说明

先新增摘要错误测试运行，失败于 500ms 控制读超时（接收端静默暂停），确认红灯；实现后首次全量测试中既有 `resume_control_after_data_disconnect_status_paused_and_stale_epoch` 失败：数据 EOF 也发送了 STATE，导致测试后续读到多余状态帧；将 STATE 上报限定为语义错误（契约要求的 OUT_OF_ORDER/BLOCK_HASH_MISMATCH/MISSING_BLOCK/ID_CONFLICT/BadBlock），断开仍静默暂停，既有测试与新增测试均通过。未放宽协议逻辑。

## 覆盖内容

- 摘要错误上报：发送 OPEN + 首个 BLOCK（digest 与内容不匹配，4096 字节）；接收端返回并发送 `State(PAUSED, epoch=1, reason 含 BLOCK_HASH_MISMATCH)`；发送端 500ms 超时内收到；接收端等待新 D/控制断开后返回错误；重新打开 FileManager 验证任务状态 `Paused`。
- 回归：数据断开后 STATUS(PAUSED)/STALE_EPOCH 恢复、正常传输、等待 D/写入并发控制与全部 80 个测试通过。

## 命令与结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 80 通过（新增 m0_4_file_errors 1） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 32 passed, 0 failed |

## 未测项与已知限制

- 仅数据循环内的语义错误上报；OPEN/ticket 失败、缺失票据、三次摘要错误终止（契约要求连续三次摘要错误终止）未实现上报/终止策略。
- 未发送 REJECT 帧（接收端当前自动 Accept，未暴露拒绝路径）；`failed_file_id` 未填；`CHECK`/`READY`/`COMMITTING` 超时器与恢复报告 30s 未接入。
- RESUME 同 resume_id 重放、并发不同 RESUME 返回 BUSY、票据三次失败关闭 D 未实现。
- 正式 10 GB/10000/3 轮基准、双机/断电/Windows/NFC/K06/独立实现/M0 复核 NOT_RUN。
- 回退：移除语义错误 STATE 上报与新测试、还原 OpenSpec/WORK 勾选并删除本证据。

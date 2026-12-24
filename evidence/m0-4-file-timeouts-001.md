# M0.4s 文件控制状态机超时（清单页/进度/READY）

- 日期：2026-12-22
- 范围：M0.4s（`TransferTimeouts` 可配置；MANIFEST 页 30s、传输进度 60s、READY 60s 默认值；拒绝未接受邀请不落库；READY 超时转 PAUSED）
- 工作目录：`/mnt/e/projects/asend`（Git，分支 `main`，基线 `ced306f`，本次改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**人工确认 300s、恢复报告 30s、CHECK 异步检查 60s、错误帧/REJECT、同 resume_id 重放、并发 RESUME BUSY、票据三失败关闭 D、正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/transfer/common.rs`：新增 `pub struct TransferTimeouts { manifest_page, progress, ready }`，默认 30s/60s/60s。
- `crates/asend-core/src/transfer.rs`：导出 `TransferTimeouts`；原 `receive_file_transfer` 与 `receive_file_transfer_scheduled` 保持签名并使用默认超时；新增 `receive_file_transfer_with_timeouts` 与 `receive_file_transfer_scheduled_with_timeouts` 供调用方覆盖。
- `crates/asend-core/src/transfer/receive.rs`：
  - MANIFEST 下一页等待加 `manifest_page` 超时；超时返回 `FileError::Io("manifest timeout")`，此前不创建任务；
  - 数据连接 OPEN 后设置 `data.set_read_timeout(timeouts.progress)`，无进展由现有数据错误分支 `pause_on_disconnect` 暂停；
  - READY 等待 COMMIT 加 `ready` 超时；超时调用 `mgr.pause_on_disconnect(&key)` 并返回 `FileError::Io("ready timeout")`；
  - 保持等待 D/WRITING 并发 STATUS/CANCEL 逻辑。
- 新增 `crates/asend-core/tests/m0_4_file_timeouts.rs`（2 测试）；更新 `WORK.md` 与 OpenSpec。

## 过程说明

先新增超时测试与 with_timeouts API 调用，运行退出 101（缺少 `TransferTimeouts`/`receive_file_transfer_with_timeouts`），确认红灯；实现后两测试首次通过；清理测试中冗余的未使用导入/占位代码后全量通过。

## 覆盖内容

- 清单页超时：Offer 后不发送 Manifest，manifest_page=50ms；接收返回 `Io("manifest timeout")`；存储任务状态 `Unknown`（无任务行）。
- READY 超时：完整数据（2×4096 块 + DATA_END）后不发 COMMIT，ready=80ms；接收返回 `Io("ready timeout")`，任务状态 `Paused`。
- 回归：默认超时下的正常 scheduled/直接传输、恢复、取消、写入并发、等待 D 并发与全部 79 个测试通过。

## 命令与结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 79 通过（新增 m0_4_file_timeouts 2） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 31 passed, 0 failed |

## 未测项与已知限制

- 人工确认 300s 未实现：当前接收端在清单完整后自动 accept；没有人工等待状态。
- 恢复报告 30s 限时、CHECK 异步检查 60s（当前 data_end 同步快速）、COMMITTING 状态超时未实现。
- 进度超时作为数据读超时（默认60s）覆盖整个数据阶段；等待 D 的 ARMED 阶段未有 60s 超时；数据阶段超时后返回错误并暂停，未发送显式 STATE/错误帧。
- 未实现错误帧/REJECT 发送、同 resume_id 重放、并发 RESUME BUSY、票据三失败关闭 D。
- 正式 10 GB/10000 消息/3 轮基准、双机/断电/Windows/NFC/K06/独立实现/M0 复核 NOT_RUN。
- 回退：移除 TransferTimeouts/with_timeouts 与超时分支、删除新测试与 OpenSpec/WORK 勾选并删除本证据。

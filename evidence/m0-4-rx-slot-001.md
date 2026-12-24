# M0.4ab D 接收 Rx 槽位背压

- 日期：2026-12-22
- 范围：attach_load 的数据通道在接收 OPEN 预留 Rx 文件槽、槽满拒绝不消费票据、Drop 自动归还
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**高层 `receive_file_transfer*` 未默认挂接 LoadControl（调用方显式 attach_load 才生效）、接收 CREDIT/字节窗口、暂停恢复重新入轮、2 MiB 清单全局预算、正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/data.rs`：新增 `RxFileSlot`（Arc<LoadControl>，Drop 调 `release_file_slot(Rx)`）；DataReadHalf 新增 load/target/rx_slot 与 `attach_load`；`receive_open` 在 `consume_ticket` 前检查 Stopped/撤权并 `try_acquire_file_slot(Rx,1)`，失败不消费票据；DataChannel::attach_load 同时挂接读写半部。
- `crates/asend-core/tests/m0_4_load.rs`：新增 `data_receiver_rx_slot_backpressure_and_release`（先红灯：满槽仍成功 OPEN）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 90 通过（新增 1 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 40 passed, 0 failed |

## 未测项与已知限制

- 高层 `receive_file_transfer*` 未接收/挂接 LoadControl，实际文件接收流程目前未自动应用 Rx 槽背压；需调用方对 DataChannel 显式 `attach_load`。
- Rx 槽按每通道 1 槽计数，未按块/预读字节计费；接收端 CREDIT/窗口背压未实现。
- 槽满时读到的 OPEN 帧被消费后丢弃通道，未发送 BUSY/背压反馈；发送端需重试。
- 未做暂停恢复重新入轮、2 MiB 清单全局缓冲预算。
- 正式基准/双机/断电/Windows/NFC/K06/M0 复核 NOT_RUN。
- 回退：还原 data 与测试改动，删除新 OpenSpec 变更、本证据并还原 WORK/勾选。

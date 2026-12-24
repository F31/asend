# M0.4bj 默认接收入口强制挂接 LoadControl

- 日期：2026-12-22
- 范围：backlog 2.3c2b2b3，默认文件接收入口强制共享 LoadControl
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**发送端仍未强制挂载共享 LoadControl；未接 stream_v1 CREDIT；未实现 64MiB 流式清单索引；正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/transfer/receive.rs`：`receive_file_transfer_io` 的 load 参数由 `Option<(Arc<LoadControl>, Subject)>` 改为必填 `(Arc<LoadControl>, Subject)`；清单每页始终预留 2MiB 预算，D accept 后、receive_open 前始终 attach_load，失败/丢弃由 RAII 归还 Rx 槽。
- `crates/asend-core/src/transfer.rs`：所有默认入口 `receive_file_transfer` / `_scheduled` / `_with_timeouts` / `_scheduled_with_timeouts` / `_with_policy` / `_scheduled_with_policy` 追加必填 `load: Arc<LoadControl>, load_target: Subject`；删除冗余 `_with_load` / `_scheduled_with_load`。
- 测试与 `asend-bench/src/m0.rs`：调用方传入共享 LoadControl 与本地接收 Subject；`receive_with_load_uses_rx_slot_and_releases` 改走默认 `receive_file_transfer`。先改调用触发 E0061 红灯，再实现并恢复全绿。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 122 通过（默认入口 Rx 槽测试继续覆盖） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 73 passed, 0 failed |

## 未测项与已知限制

- API 不兼容旧调用：默认接收函数现在必须传 `Arc<LoadControl>` 与本地 Subject；未提供旧签名兼容层。
- 只强制文件接收入口；发送端/群组/响应流未强制挂接 LoadControl。
- 未实现接收 CREDIT/字节窗口与传输接线；Rx 仍按每通道 1 槽计，不按文件大小计费。
- 未做 4 槽并发占满时默认入口的独立网络测试（底层 Rx 槽测试已存在，默认入口测试证明峰值 rx_slots=1 且归还）。
- 未做正式基准、双机、断电、Windows/NFC/K06、M0 复核（NOT_RUN）。
- 回退：还原 `transfer.rs`、`transfer/receive.rs`、测试与 bench 调用，删除本变更/证据并还原 `WORK.md` 与 backlog 勾选。

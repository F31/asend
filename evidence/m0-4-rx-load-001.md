# M0.4ah 高层接收挂接 LoadControl 与 Rx 槽

- 日期：2026-12-22
- 范围：`receive_file_transfer_with_load` / scheduled 变体在 D OPEN 前挂接 LoadControl，使 Rx 槽背压生效
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**现有默认 `receive_file_transfer*` 入口仍传 `None`，默认不挂载 LoadControl；接收 CREDIT/字节窗口、2 MiB 清单全局预算、暂停重入轮、正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/transfer/receive.rs`：`receive_file_transfer_io` 末尾增加 `load: Option<(Arc<LoadControl>, Subject)>`；D accept 成功后立即 `attach_load` 再 `receive_open`。
- `crates/asend-core/src/transfer.rs`：现有接收入口传 `None`；新增 `receive_file_transfer_with_load`、`receive_file_transfer_scheduled_with_load`。
- `crates/asend-core/tests/m0_4_file_timeouts.rs`：新增 `receive_with_load_uses_rx_slot_and_releases`（先红灯：缺 API），完整接收文件并断言 Rx 槽峰值=1、结束=0、输出保存。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 97 通过（新增 1 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 46 passed, 0 failed |

## 未测项与已知限制

- 新入口仅支持默认超时；未提供 `_with_timeouts + load` 组合入口；默认入口未强制挂载。
- 当 Rx 槽满时 receive_open 返回 FileError::Load 并使接收函数返回错误，未向发送端发送 BUSY/背压帧；未单独写高层满槽测试（底层 M0.4ab 已测）。
- 接收 CREDIT/字节窗口、按文件大小计费、2 MiB 清单全局预算、暂停重入轮未实现。
- 正式基准/双机/断电/Windows/NFC/K06/M0 复核 NOT_RUN。
- 回退：还原 receive/transfer 与测试改动，删除新 OpenSpec 变更、本证据并还原 WORK/勾选。

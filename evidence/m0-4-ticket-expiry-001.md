# M0.4ar 票据过期区分与接收处理

- 日期：2026-12-22
- 范围：票据过期返回独立错误；接收端过期票据关闭当前 D 且保持控制面
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**未在控制面发送过期 STATE 提示；原 C 身份严格绑定、人工确认 300s、CHECK 异步 60s、COMMITTING 本地阶段保护、正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/files.rs`：新增 `FileError::TicketExpired`；`consume_ticket` 区分 base_ok/expired，过期仍累计 failures/三次作废；其他失败保持 TicketInvalid。
- `crates/asend-core/src/transfer/receive.rs`：`receive_open` 的 TicketExpired 与 TicketInvalid 同样丢弃当前 D 并 `continue 'outer`。
- `crates/asend-core/tests/m0_3_files_wire.rs`：过期票据断言改为 TicketExpired（先红灯）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 105 通过（修改既有断言，无新增测试数） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 55 passed, 0 failed |

## 未测项与已知限制

- 仅错误类型区分；控制面未对过期票据发送 STATE reason 提示。
- 网络级未新写过期票据恢复测试；复用既有 FileManager 断言与接收分支逻辑。
- 过期失败仍计失败次数并可能触发三次作废；该行为保留但未单独断言过期三次场景。
- 原 C 身份严格绑定、人工确认 300s、CHECK 异步 60s、COMMITTING 本地阶段保护未实现。
- 正式基准/双机/断电/Windows/NFC/K06/M0 复核 NOT_RUN。
- 回退：还原 files/receive 与测试改动，删除新 OpenSpec 变更、本证据并还原 WORK/勾选。

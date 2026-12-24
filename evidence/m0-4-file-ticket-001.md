# M0.4u 票据失败关闭新 D 并保持控制通道

- 日期：2026-12-22
- 范围：M0.4u（`TicketInvalid` 仅在 D OPEN 校验失败时丢弃当前 D 并继续等待，不关闭控制面；固定三次失败作废票据语义）
- 工作目录：`/mnt/e/projects/asend`（Git，分支 `main`，基线 `ced306f`，本次改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**票据错误 STATE 提示/reason 区分、OPEN 其他错误处理、并发 RESUME/同 resume_id 重放、正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/transfer/receive.rs`：外层等待 D 循环中 `data.receive_open` 若返回 `TicketInvalid`，丢弃当前 D 并 `continue 'outer`（保留控制连接与已有等待/控制 select 逻辑）；其他 OPEN 错误仍返回。
- `crates/asend-core/tests/m0_4_file_ticket.rs`（新）：错误票据 D → 控制 STATUS 仍 ARMED → 正确票据新 D OPEN → 状态 WRITING。
- `crates/asend-core/tests/m0_3_files_wire.rs`：补充三次错误票据后正确票据也被拒绝的断言。
- 更新 `WORK.md` 与 OpenSpec。

## 过程说明

先新增票据失败恢复测试运行，失败于错误票据后控制连接被关闭（`Io("peer closed connection without sending TLS close_notify...")`），确认红灯；实现 TicketInvalid 继续外层循环后通过；三次失败作废断言通过。

## 覆盖内容

- 错误票据后：发送方用错误 ticket `[0xee;32]` 连接 D 并 OPEN；接收端丢弃该 D；控制通道 STATUS 返回 `State(ARMED, epoch=1)`；使用正确 ticket 连接新 D 并 OPEN 后 STATUS 返回 `State(WRITING, epoch=1)`。
- 三次失败作废：`FileManager.consume_ticket` 连续三次错误票据后，再使用原正确票据返回 `TicketInvalid`。
- 回归：数据错误 STATE、超时、等待 D/写入并发、RESUME 与全部 81 个测试通过。

## 命令与结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 81 通过（新增 m0_4_file_ticket 1） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 33 passed, 0 failed |

## 未测项与已知限制

- 票据失败未发送 STATE 原因提示；连续第三次失败后未主动关闭控制或转 FAILED，仅票据作废；后续需 RESUME/管理动作。
- `data.receive_open` 其他错误（epoch/stale/ticket 过期均映射 TicketInvalid，实际包含过期）会继续等待；`StaleEpoch` 等非 Ticket 错误直接返回。
- 三次失败后正确票据拒绝测试在 FileManager 层验证；未做三次网络 OPEN 失败后控制行为网络级测试。
- 未实现票据绑定当前 C 的严格校验、同 resume_id 重放、并发 RESUME BUSY、人工确认 300s、恢复报告 30s、CHECK 异步 60s。
- 正式 10 GB/10000/3 轮基准、双机/断电/Windows/NFC/K06/独立实现/M0 复核 NOT_RUN。
- 回退：还原 receive.rs 外层 `?` 行为、移除新测试/断言与 OpenSpec/WORK 勾选，删除本证据。

# M0.4az 过期票据 STATE 提示与实时时钟校验

- 日期：2026-12-22
- 范围：OPEN 校验使用当前时间判断票据过期；过期发送 STATE reason 并保持控制面
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**未提供可注入时钟；原 C 身份严格绑定、人工确认 300s、CHECK 异步 60s、正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/transfer/receive.rs`：`data.receive_open` 使用 `current_ms()`；TicketExpired 发送 `STATE {state, route_epoch, reason:"TICKET_EXPIRED"}` 后 `continue 'outer`；TicketInvalid 保持静默继续；其他错误返回。
- `crates/asend-core/tests/m0_4_file_timeouts.rs`：新增 `expired_ticket_sends_state_and_keeps_control`（先红灯：旧实现用初始 now_ms 误认为未过期，读取超时）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 110 通过（新增 1 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 63 passed, 0 failed |

## 未测项与已知限制

- accept 仍使用调用方传入 now_ms 与 receive_open 使用 realtime current_ms 混用；正常调用一致，但确定性测试/时钟回退需注意。
- TicketInvalid 仍不发送原因；只有 TicketExpired 发 STATE。
- 测试仅验证收到 STATE(TICKET_EXPIRED)；未再次使用有效票据继续完成传输或验证多次过期提示。
- 原 C 身份严格绑定、人工确认 300s、CHECK 异步、COMMITTING 超时未实现。
- 正式基准/双机/断电/Windows/NFC/K06/M0 复核 NOT_RUN。
- 回退：还原 receive 与测试改动，删除新 OpenSpec 变更、本证据并还原 WORK/勾选。

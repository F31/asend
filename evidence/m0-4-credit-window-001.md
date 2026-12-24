# M0.4bi 接收 CREDIT/字节窗口

- 日期：2026-12-22
- 范围：backlog 2.3c2b2b2，P11 累计 CREDIT 与字节窗口状态机
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**仅实现纯内存窗口状态机；未接入 stream_v1 响应流会话/自动补发 CREDIT/D 文件接收叠加窗口；默认接收入口强制挂 LoadControl（2.3c2b2b3）未做；正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/credit.rs`：新增 `CREDIT_WINDOW=65536`、`CreditError::FlowError`、`CreditUpdate{Equal,Advanced,Regressed}`、`CreditWindow{limit,used,anomalies}`；`grant()` 等值忽略、回退忽略并计异常、增长校验 `used+65536` 与溢出；`consume()` 校验累计已用不超上界并返回剩余额度。
- `crates/asend-core/src/lib.rs`：导出 `pub mod credit`。
- `crates/asend-core/tests/m0_4_credit.rs`：读取参考 `contracts/test-vectors/credit.json` 5 条向量逐条比对；额外测试等值/回退异常计数、字节消费、越窗与 u64 溢出回滚。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 122 通过（新增 3 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 72 passed, 0 failed |

## 未测项与已知限制

- CreditWindow 尚未接入任何网络会话/响应流；没有调用方自动在消费者释放后发送 CREDIT。
- 未实现 STREAM_OPEN/DATA/FIN/RESET 或 stream_v1 响应流传输（M1a 范围）。
- 文件 D 接收未叠加字节窗口（当前仅 Rx 文件槽 + manifest 预算）。
- 未做并发 CREDIT 重放/乱序/高并发压力、正式基准、双机、断电、Windows/NFC/K06、M0 复核（NOT_RUN）。
- 回退：删除 `credit.rs`、`tests/m0_4_credit.rs`、本 OpenSpec 变更与证据，并还原 `lib.rs`、`WORK.md`、backlog 勾选。

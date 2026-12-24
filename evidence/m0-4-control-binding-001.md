# M0.4bl 原 C 身份严格绑定

- 日期：2026-12-22
- 范围：backlog 2.2b2b2b2b，票据与 RESUME 重放绑定原控制连接
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**未做多 C 服务端接续/resume 编排、跨重启 C 重连令牌、真实 UI；正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/business.rs`：BusinessConnection 新增 `connection_id()` = negotiated.initiator_nonce || responder_nonce（双端一致、每次握手随机）。
- `crates/asend-core/src/connection_io.rs`：ConnectionIo 转发 connection_id。
- `crates/asend-core/src/files.rs`：transfers 与 transfer_resumes 增 `control_id` 列（默认 32 零）；新增 `accept_on` / `accept_resume_on` / `consume_ticket_on` / `resume_at_on`；旧 `accept` / `accept_resume` / `consume_ticket` / `resume_at` 传零兼容。accept/accept_resume 绑定 owner；consume_ticket_on 校验 owner；resume_at_on 新恢复写入 owner，重放要求 resume owner 与票据 owner 均匹配当前 control_id，否则 InvalidState。
- `crates/asend-core/src/data.rs`：新增 `receive_open_on` 使用 `consume_ticket_on`；旧 `receive_open` 传零兼容。
- `crates/asend-core/src/transfer/receive.rs`：接收捕获当前 C control_id，ACCEPT/恢复 ACCEPT/OPEN/重放全部走 `_on` 入口。
- `crates/asend-core/tests/m0_3_files.rs`：新增 `resume_replay_and_ticket_bind_original_control_identity`（先红灯缺方法），覆盖原 C 重放、错 C 重放拒绝、错 C 消费票据 TicketInvalid、新 C 新 resume 绑定与旧 C 重放拒绝。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 127 通过（新增 1 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过（TicketRowRaw 类型别名消除 type_complexity） |
| `openspec validate --all --strict --no-interactive` | 0 | 75 passed, 0 failed |

## 未测项与已知限制

- 网络层每次 `receive_file_transfer*` 仍只服务单个 C；控制断开后由新 C 接续执行的完整多连接编排未实现。
- control_id 为会话内 nonce 对，不跨重启/重连保持；重连需新 resume_id，符合当前单 C 流程但未做跨进程重连令牌。
- 数据库为新建表带 control_id；未写旧库 ALTER 迁移（旧库需重建或补列）。
- 直接单测旧 API 使用全零 control_id 保持兼容；网络接收一律使用真实 control_id。
- 正式基准、双机、断电、Windows/NFC/K06、M0 复核 NOT_RUN。
- 回退：还原 `business.rs`、`connection_io.rs`、`data.rs`、`files.rs`、`transfer/receive.rs` 与测试，删除本变更/证据并还原 `WORK.md` 与 backlog 勾选。

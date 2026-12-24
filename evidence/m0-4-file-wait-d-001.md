# M0.4q 文件接收等待 D 时并发处理 STATUS/CANCEL

- 日期：2026-12-22
- 范围：M0.4q（等待数据通道期间 pin `DataChannel::accept` 并并发处理控制帧；STATUS 回复继续等待；CANCEL 落库 CANCELLED 回 STATE 后结束；业务 write_frame 补 flush）
- 工作目录：`/mnt/e/projects/asend`（Git，分支 `main`，基线 `ced306f`，本次改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**WRITING/CHECK/READY 并发控制、30s/60s 状态机超时器、错误帧/REJECT 发送、RESUME 重放/并发 BUSY、正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/transfer/receive.rs`：等待 D 时使用 `tokio::pin!` 保存 `DataChannel::accept` future，内层循环 `select!`（accept 分支优先）：
  - STATUS 匹配当前 transfer_id 时调用 `reply_status`（当前状态）后继续轮询同一 accept future；
  - CANCEL 匹配时 `mgr.cancel`、发送 `STATE(CANCELLED)` 后返回 `InvalidState` 结束；其他控制帧拒绝；
  - 不重新发起 accept，不丢失进行中的数据连接等待进度。
- `crates/asend-core/src/business.rs`：`write_frame` 在 `write_all` 后执行 `flush`（同一 10s 超时预算），避免发送控制帧后立即关闭连接时 TLS 尾帧未推出。
- 新增 `crates/asend-core/tests/m0_4_file_wait_d.rs`；更新 `WORK.md` 与 OpenSpec。

## 过程说明

先新增等待 D 时 STATUS/CANCEL 测试运行，失败于发送 STATUS 后 30 秒读超时（`Io("read timeout")`），因接收端仅 await D；确认为行为红灯后实现 select。首轮全量测试中既有 `resume_control_after_data_disconnect_status_paused_and_stale_epoch` 出现竞态（STATUS 被优先处理返回 ARMED 而非 PAUSED）；将 select 改为 accept 分支优先，使已到达的 D 先完成 Open/接收并在断开后转 PAUSED 再处理 STATUS，连续 3 次相关测试通过，保持旧语义。未放宽产品逻辑。

## 覆盖内容

- 等待 D 期间：
  - Offer/Manifest 后收到 ACCEPT(epoch 1)，不连接 D；
  - 发送 STATUS 收到 `State(ARMED, epoch 1)`，连接仍保持等待；
  - 发送 CANCEL 收到 `State(CANCELLED, epoch 1)`；接收任务返回 `Err(InvalidState)`；存储任务状态为 `Cancelled`。
- 回归：原有本地数据断开后 STATUS(PAUSED)、STALE_EPOCH RESUME、正常文件传输与全部 76 个测试通过；相关测试重复运行 3 次稳定。

## 命令与结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 76 通过（新增 m0_4_file_wait_d 1） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 29 passed, 0 failed |

## 未测项与已知限制

- 仅在等待 D（ARMED）期间处理 STATUS/CANCEL；WRITING/CHECK/READY/COMMITTING 期间未并发 select 控制帧。
- 30s 清单页超时、300s 人工确认、60s CHECK/READY 超时器及错误帧/REJECT 发送未实现；恢复报告 30s 限时、无进展 60s 暂停未实现。
- `DataChannel::accept` 未来 pin 但未设置等待 D 超时；控制帧到达后若数据连接同时就绪按 accept 优先，可能需要后续再次查询才看到最新状态（与既有顺序语义一致）。
- 业务 write_frame flush 使用原 10s 握手/写超时；业务写超时恢复/多发送者并发未测。
- 未做正式 10 GB/10000/3 轮/双机/断电/Windows/NFC/K06/独立实现/M0 复核；NOT_RUN。
- 回退：还原 receive.rs 接收循环、移除 write_frame flush 与新测试、还原 OpenSpec/WORK 并删除本证据。

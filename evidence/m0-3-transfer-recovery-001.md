# M0.3d 文件控制面恢复、状态与终态保护

- 日期：2026-12-22
- 范围：M0.3d（控制面 RESUME/RESUME_STATE 续传、STATUS 查询、PAUSED 暂停、SAVED 后取消/恢复不回退、CANCEL/REJECT 终态守卫、DATA 断开自动暂停）
- 工作目录：`/mnt/e/projects/asend`（非 Git 仓库）
- 工具链：rustc/cargo 1.96.0；无新增依赖
- 边界：**双机验收、真实断电耐久、Windows x64、NFC/K06 仍 NOT_RUN；控制面在等待 D 首连期间对提前 CANCEL/REJECT 的并发处理未覆盖。**

## 变更文件

- 修改 `crates/asend-core/src/files.rs`（`pause_on_disconnect`、`cancel`、`reject`、`TransferState::as_str`）
- 修改 `crates/asend-core/src/transfer.rs`（`resume_file_transfer`、`receive_file_transfer` 在 DATA 断开后转 PAUSED 并等待 RESUME/STATUS/CANCEL、ResumeState 区间列表与标记、`accept_resume` 新代次票据、STATUS 回复 Saved/State、过时 RESUME 回 STATE 原因 STALE_EPOCH、SAVED 后 Cancel/Resume 仍回原 SAVED 的循环）
- 修改 `crates/asend-core/tests/m0_3_transfer_control.rs`
- 更新 `WORK.md` 与 OpenSpec M0.3d 变更

## 过程说明

本卡在实现控制面恢复/状态逻辑后补充测试；2 个新增测试首次运行通过（既有测试同步调整为先 `drop(conn)` 再等待接收端退出），未保留实现前失败测试记录（流程偏差）。

## 覆盖内容

- DATA 断开自动暂停：首传只发送 1 个块后关闭 D 连接（无 DATA_END），接收端 `receive_and_apply` 错误后调用 `pause_on_disconnect` 进入 PAUSED，保留 confirmed_end 检查点，继续等待控制面消息。
- STATUS：
  - PAUSED 时发送 Status(31) 收到 State(34) `state=PAUSED`、`route_epoch=1`（不伪造 SAVED）。
  - SAVED 后发送 Status 收到 Saved(29) 原提交四字段（transfer_id/manifest_id/final_digest/route_epoch）。
- RESUME/RESUME_STATE：
  - 过时 last_epoch 的 Resume 返回 State(34) 且 `reason` 含 `STALE_EPOCH`，epoch 保持 1。
  - 合法 Resume 返回 ResumeState（file_id=2、start=4096、end=10000 的区间行 + 末尾 `file_id=start=end=0,last=1` 标记），随后 Accept 新代次 epoch=2 与一次性票据。
  - `resume_file_transfer` 在 D 通道新连接以 epoch=2/ticket OPEN，仅发送区间缺失块（4096..8192 满块 + 8192..10000 末块），DATA_END 后 DataReady→Commit→Saved；最终接收状态 SAVED、epoch=2、输出文件 10,000 字节与源一致、双方 CommitEcho 相等。
  - ResumeState 帧经协议编码/解码往返核对字段。
- 终态保护（直接 FileManager 测试）：
  - LIST 时 `reject` → REJECTED，之后 `accept` 返回 INVALID_STATE。
  - WRITING 时 `pause_on_disconnect` → PAUSED；`cancel` → CANCELLED；CANCELLED 后 `commit_prepare` 返回 INVALID_STATE；`cancel` 对 CANCELLED 幂等。
  - 控制面在 SAVED 后收到 Cancel 仍回复原 Saved（终态不回退），不重新提交/不重复发布。
- 既有端到端 Offer/Manifest/Accept→D→DataReady→Commit/SAVED 测试保持通过，并新增 SAVED 后 STATUS 与 CANCEL 断言。

## 命令与结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 50 通过（含 m0_3_transfer_control 3） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `git diff --check` | 不适用 | 非 Git 目录 |

## 未测项与已知限制

- 接收端在 ACCEPT 后等待 D 连接时阻塞于 DataChannel::accept，未同时对控制面 CANCEL/REJECT/STATUS 做 select 并发处理；LIST/ARMED 阶段取消的控制面条目未做端到端测试。
- 清单/Offer 校验失败仍以本地错误返回，未统一发送 Reject(23)/STATE 错误帧；REJECT 帧只在协议层往返覆盖。
- CHECK/READY 60 秒超时器、RESUME 30 秒报告限时、同 resume_id 重放不加代次、并发不同 RESUME 的 BUSY、票据三次失败关闭新 D 的会话级动作未实现/未测。
- 未做 D 通道背压槽位、并发多任务公平轮转、SOURCE_CHANGED 源快照复核、提交/取消并发竞态完整矩阵。
- 双机同局域网、真实断电/介质耐久、Windows x64、NFC/K06、独立实现互通保持 NOT_RUN；M0.4 混合负载未开始。
- 回退：回退 files.rs 三个方法与 as_str 可见性、transfer.rs 恢复/状态循环与 resume_file_transfer、测试增补并还原 `WORK.md`/OpenSpec 勾选。

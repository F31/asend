# M0.4e D 通道调度驱动、消息分类与周期压力采样

- 日期：2026-12-22
- 范围：M0.4e（K05.13 消息分类与帧长计费；独立 D 数据队列与 Tx 文件槽额度；真实 DataChannel 批次驱动；K05.5 周期采样组件）
- 工作目录：`/mnt/e/projects/asend`（Git，分支 `main`，基线提交 `ced306f`，本次改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**仅完成调度/驱动组件层；`transfer.rs`、`group.rs` 高层发送 API 仍直发；多任务 D 公平、双工读写循环、后台定时任务、每端点独立额度队列/DRR 借用/超时回收、正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/protocol/mod.rs`：统一 `MAX_DATA_FRAME`；新增 `Message::is_data_channel()` 与 `message_frame_len()`（按实际编码帧长计费）。
- `crates/asend-core/src/data.rs`：复用协议层 `MAX_DATA_FRAME`，移除重复常量。
- `crates/asend-core/src/load.rs`：`NodeBudget` 新增 `try_acquire_file_slot`/`release_file_slot` 原始额度接口，`reserve_file_slot` 复用之，避免重复校验逻辑。
- `crates/asend-core/src/scheduler.rs`：
  - 新增 `priority_for_message`（P0：CREDIT/RECEIPT/CANCEL；P2：其余控制/消息默认；P4：MANIFEST/OPEN/BLOCK/DATA_END，符合 K05.13 默认策略，P1 等授权覆盖仍由 `submit_app_message` 显式指定）。
  - 新增 `submit_classified_message`：计算帧长、校验 D/非 D 路由；D 帧进独立 FIFO `data` 队列，按 Tx 文件槽预留（Block 用 payload 长度，其余用帧长），拒绝 Stopped/非 Running 的 Block/撤权目标；提交控制/应用时拒绝 D 帧避免误入。
  - 新增 `drain_data_batch`；`complete` 识别 D 帧归还 Tx 槽；`revoke`/`pause_queued_on_shutdown` 清理数据队列并归还槽位；`sample_pressure` 计入数据队列项/字节/最老等待；`QueueStats` 增加 `data_items`。
- `crates/asend-core/src/driver.rs`：新增 `pump_data_once` 从数据队列取批并写入真实 `DataChannel`；共享 `work_allowed` 复检 Stopped/撤权/通道类型/Block 需 Running；修正 `pump_business_once` 在 Stopped 下仍可能发送非 Envelope 的问题；批后采样压力。
- `crates/asend-core/src/sampler.rs`（新）：`PressureSampler::poll` 按间隔调用 `sample_pressure`，时钟回退不采样；无后台任务/共享所有权改动。
- `crates/asend-core/src/lib.rs`：导出 `sampler`。
- `crates/asend-core/tests/m0_4_data_driver.rs`（新，3 测试）；更新 `openspec` 与 `WORK.md`。

## 行为测试先失败记录

1. 先写 `tests/m0_4_data_driver.rs` 并运行 `cargo test -p asend-core --test m0_4_data_driver`：退出 101，编译失败（缺失 `pump_data_once`、`message_frame_len`、`MAX_DATA_FRAME`、`sampler`、`priority_for_message`、`submit_classified_message`），确认新行为尚未实现。
2. 首轮实现后：`periodic_sampler...`、`data_driver...` 通过；`message_classification...` 失败于撤权后再次向同一目标提交返回 `Revoked`（测试应使用新目标验证暂停清理），修正测试目标后通过；产品逻辑未放宽。

## 覆盖内容

- 分类与计费：
  - 验证 CREDIT/RECEIPT/CANCEL→P0，OFFER/PING/ENVELOPE→P2，MANIFEST/OPEN/BLOCK/DATA_END→P4。
  - `message_frame_len` 与 `encode_message`/`encode_message_with_limit(MAX_DATA_FRAME)` 帧长一致，包含 70,000 字节块。
  - OPEN+BLOCK+DATA_END 进数据队列（`data_items=3`、`tx_slots=3`），CANCEL 进控制、OFFER 进应用；撤权目标清理 3 项并归还槽位；新目标提交占 1 槽；`pause_queued_on_shutdown` 清理全部队列并归零 control/app/tx 槽。
- 真实 D 通道：
  - 两个独立身份经 `asend-data/1` TLS 回环；OPEN、4096B BLOCK、17B BLOCK、DATA_END 经 `submit_classified_message` 入队（4 槽）；`pump_data_once` 发送 4 项；对端按顺序收到完全相同的 4 帧；完成后队列/在途/control/app/tx 槽均为 0，峰值 tx=4。
- 周期采样：
  - 满端点 64×4096 队列；`PressureSampler(1s)` 在 t0 采样、t0+500ms 多次不采样、t0+1s 采样、t0+2s 第三次采样晋升 L4 且并发 8→4；时钟回退调用返回 None 不采样。

## 命令与结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 63 通过（新增 3 个 m0_4_data_driver） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 17 passed, 0 failed |

## 未测项与已知限制

- 高层 `send_file_transfer`/`resume_file_transfer`/`receive_file_transfer` 与 `dispatch_fixed_group` 仍直接调用 `BusinessConnection.send`/`DataChannel.send`；尚未改为默认经调度器发送（已拆为 `m0-residual-backlog` 1.6）。
- 数据队列为全局 FIFO，多任务间公平轮转、按任务顺序分组、D 背压槽位与超时回收未实现；D 帧的 OPEN/DATA_END 也暂占 Tx 文件槽以约束未写队列，与“仅 BLOCK 占文件槽”的纯数据槽语义有差异。
- `PressureSampler` 需由调用循环轮询，未启动后台定时任务；未与接收双工循环整合。
- 未做进程信号/句柄/定时器回收、真实 RSS/慢消费者、每端点独立额度队列/DRR 借用、正式 10 GB/10000 条/3 轮/P99/资源基准、双机/断电/Windows/NFC/K06、独立实现互通与 M0 复核；均 NOT_RUN。
- 回退：回退上述协议/数据/额度/调度/驱动/采样与测试增补，删除 `evidence/m0-4-data-driver-001.md`，还原 `WORK.md`/OpenSpec 勾选。

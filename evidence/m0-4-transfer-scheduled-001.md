# M0.4f 文件传输经调度器发送与 transfer 模块拆分

- 日期：2026-12-22
- 范围：M0.4f（文件控制面与 D 数据块经调度器发送；新增 scheduled 发送/恢复/接收 API；驱动错误清理；transfer 拆分）
- 工作目录：`/mnt/e/projects/asend`（Git，分支 `main`，基线 `ced306f`，本次改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**group 高层调度、调用方默认切换、单连接端点过滤/隔离、多任务公平、双工循环、后台定时采样、正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- 新增 `crates/asend-core/src/transfer_io.rs`（106 行）：`TransferIo` 统一直发/调度模式。
  - 控制消息经 `submit_classified_message` + `pump_business_once`；数据消息经 `submit_classified_message` + `pump_data_once`。
  - 泵后复检 Stopped、Block 需 Running、目标撤权，避免被驱动跳过后误报成功；`From<BusinessError> for FileError` 保留错误传递。
- 修改 `crates/asend-core/src/transfer.rs` 并拆分为：
  - `transfer.rs`（169 行）：8 个公开 API 包装（direct/scheduled × send/resume/receive）。
  - `transfer/common.rs`（86 行）：ID/校验/清单辅助/控制接收/状态消息。
  - `transfer/send.rs`（263 行）：范围发送、提交、发送与恢复编排。
  - `transfer/receive.rs`（279 行）：状态回复与接收编排。
- 修改 `crates/asend-core/src/driver.rs`（84 行）：业务/数据驱动发送失败后仍完成同批剩余工作并释放额度，再返回首个错误，避免批次泄漏。
- 修改 `crates/asend-core/src/lib.rs`：注册 `transfer_io` 私有模块。
- 新增 `crates/asend-core/tests/m0_4_transfer_scheduled.rs`（1 测试）；更新 `WORK.md` 与 OpenSpec。

## 过程说明

本卡未先写失败测试即实现 scheduled API（流程偏差）；首次运行测试失败为测试错误假定发送侧应有控制峰值（实际发送侧仅 Offer/Manifest/Commit，均为应用队列），修正断言后通过；未放宽产品逻辑。拆分子模块后重新运行全量验证。

## 覆盖内容

- 调度路径端到端：
  - 两个独立节点、独立 `LoadControl`/`TrafficScheduler`，收发均用 scheduled API；10,000 字节文件（4096 块，含目录项）最终状态 SAVED，输出逐字节一致。
  - 发送/接收后 `control_items/app_items/data_items/in_flight` 均为 0，当前 control/app/tx 槽额度为 0；发送峰值 app_items≥1、tx_slots≥1（发送侧无 P0 控制，control 峰值为 0）。
- 既有直发路径：原 `m0_3_transfer_control`/`m0_3_transfer_recovery` 测试继续通过，兼容包装未改变行为。
- 驱动错误清理：实现对剩余批次 complete 后再返回错误（本卡无专门失败注入测试，列入后续）。

## 命令与结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 64 通过（新增 m0_4_transfer_scheduled 1） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 18 passed, 0 failed |

## 未测项与已知限制

- `resume_file_transfer_scheduled`/`receive_file_transfer_scheduled` 编译通过但尚无专项行为测试（现有恢复测试走直发包装）；已列 `m0-4-transfer-scheduled` 2.3。
- `group.rs` 高层仍未接入调度器，调用方尚未默认切换（余项 1.6b）。
- 调度模式假设传给文件的 scheduler 中没有其他连接的并发项；驱动批次未按 endpoint 过滤，跨连接共用全局 scheduler 时可能路由到错误连接（余项 3.2）。
- 驱动错误清理未做失败注入测试；TransferIo 的“泵后复检”依赖单线程调用，并发撤权发生在泵内仍按跳过处理并返回错误。
- 未做进程信号/句柄/定时器、真实 RSS/慢消费者、多任务公平、双工循环、正式 10 GB/10000/3 轮/P99/资源基准、双机/断电/Windows/NFC/K06、独立实现与 M0 复核；NOT_RUN。
- 回退：移除 `transfer_io.rs` 与 `transfer/` 子模块拆分（恢复单文件）、还原 driver/lib/test/OpenSpec/WORK 并删除本证据。

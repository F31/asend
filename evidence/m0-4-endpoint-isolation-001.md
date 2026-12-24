# M0.4g 调度器与驱动按端点隔离

- 日期：2026-12-22
- 范围：M0.4g（`drain_batch_for`/`drain_data_batch_for` 端点过滤；`pump_business_for`/`pump_data_for`；`TransferIo` 使用端点范围泵送）
- 工作目录：`/mnt/e/projects/asend`（Git，分支 `main`，基线 `ced306f`，本次改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**group 高层调度、调用方默认切换、多任务 D 公平、双工读写循环、后台定时采样、正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/scheduler.rs`：
  - 新增 `drain_batch_for(endpoint, limit)` 与 `drain_data_batch_for(endpoint, limit)`；内部取批函数接受 `Option<[u8;16]>` 过滤器，保留原 `drain_batch`/`drain_data_batch` 全局行为。
  - 过滤取批保持 P0 burst、P1～P4 DRR 赤字、端点轮转、字节/槽位归还；控制/应用/数据队列仅按匹配端点取项，无匹配时停止，不消费其他端点。
- `crates/asend-core/src/driver.rs`：
  - 重构为 `pump_business_batch`/`pump_data_batch` 内层函数，新增 `pump_business_for`/`pump_data_for` 端点范围泵送；原 `pump_business_once`/`pump_data_once` 保持全局语义。
- `crates/asend-core/src/transfer_io.rs`：调度模式改用 `pump_business_for`/`pump_data_for`，确保 scheduled 文件传输不会消费其他端点的工作。
- 新增 `crates/asend-core/tests/m0_4_endpoint_isolation.rs`；更新 `m0_4_transfer_scheduled.rs`。
- 更新 `WORK.md` 与 OpenSpec。

## 过程说明

先写 `m0_4_endpoint_isolation` 测试并运行，退出 101（`drain_batch_for`/`drain_data_batch_for` 不存在），确认红灯。首轮实现后测试断言失败：未 complete 在途项时比较了预算快照（预算包含在途项），修正测试先 complete 再核对预算；未放宽产品逻辑。另在 scheduled 传输测试预置其他端点 PING，验证其未被发送连接消费。

## 覆盖内容

- 调度器隔离：
  - 同调度器为 A/B 端点分别提交控制 PING、应用项、D BLOCK；`drain_batch_for(A)` 仅取 A 控制+应用 2 项；complete 后 B 控制/应用仍在队列与预算中，数据两项保留，tx_slots=2。
  - `drain_data_batch_for(B)` 仅取 B 数据，complete 后 A 数据保留，tx_slots=1；未知端点返回空；取尽 B 业务项后 A 数据可取尽，预算 control/app/tx 全归零。
- scheduled 传输端点隔离：
  - 发送侧预置另一端点控制 PING；执行 scheduled 文件传输（endpoint [1;16]）成功且文件 SAVED/字节一致；传输结束后其他端点 PING 仍在队列与预算（control_items=1），未在发送连接上被消费；随后 revoke 该目标归还额度。

## 命令与结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 65 通过（新增 m0_4_endpoint_isolation 1） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 19 passed, 0 failed |

## 未测项与已知限制

- 全局 `pump_business_once`/`pump_data_once` 仍不按端点过滤（保留既有测试/调用语义）；生产连接应使用 `*_for` 或 TransferIo scheduled 模式。
- `drain_batch_for` 按队列顺序查找匹配端点，跨端点全局公平性/借用份额未重新定义；多连接并发调度、每端点独立额度队列、DRR 未用份额借用未实现。
- group 高层调度 / 调用方默认切换未完成；多任务 D 公平、双工读写循环、后台定时采样、错误注入测试未做。
- 正式基准、双机/断电/Windows/NFC/K06、独立实现与 M0 复核 NOT_RUN。
- 回退：还原 scheduler/driver/transfer_io/测试与 OpenSpec/WORK 勾选，删除本证据。

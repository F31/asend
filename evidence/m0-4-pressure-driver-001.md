# M0.4d 自动压力采样与调度驱动实际业务连接

- 日期：2026-12-22
- 范围：M0.4d（`TrafficScheduler::sample_pressure` 自动由队列/字节/在途/端点/最老等待计算 U 并驱动 L0～L4；带负载 `Message` 的排队项；`pump_business_once` 将调度批次实际写入 `BusinessConnection`，发送前复检退出/撤权，完成后释放额度）
- 工作目录：`/mnt/e/projects/asend`（非 Git 仓库）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部组件/服务
- 边界：**调度驱动仅接入 `BusinessConnection`（C/M 帧）；尚未接入 D 通道/群组/文件控制面的自动发送循环，也尚无周期定时采样任务；正式 10 GB/10000/3 轮基准、双机、断电/Windows/NFC/K06、独立实现互通仍 NOT_RUN。**

## 变更文件

- 修改 `crates/asend-core/src/load.rs`（`NodeBudget::max_endpoint_usage` 供压力采样端点占用）
- 修改 `crates/asend-core/src/scheduler.rs`（WorkItem/ScheduledWork 携带可选 `Message` 与 `queued_at`；`submit_*_message`；queued bytes 跟踪；`sample_pressure(now)` 计算 queue/bytes/endpoint/in-flight/oldest-wait 压力并调用 `observe_pressure`）
- 新增 `crates/asend-core/src/driver.rs`（`pump_business_once`：`drain_batch` → 复检生命周期与撤权 → 实际 `conn.send` → `complete` 释放；每批后采样压力）
- 修改 `crates/asend-core/src/lib.rs`
- 修改 `crates/asend-core/tests/m0_4_scheduler.rs`、新增 `crates/asend-core/tests/m0_4_driver.rs`
- 更新 `WORK.md` 与 OpenSpec M0.4d 变更

## 过程说明

本卡先实现后测试；首轮 driver 测试失败为断言顺序（P0 控制先发，客户端应先收到 Pong 再 Receipt），修正顺序后通过；自动压力测试首版只调用一次迟到窗口导致未达三窗晋升，修正为三窗后通过；未放宽产品阈值。未保留实现前失败测试记录（流程偏差）。

## 覆盖内容

- 自动压力采样：
  - `sample_pressure(now)` 取控制/应用/单端点项目占用率的最大值、控制/应用/单端点字节占用率最大值、在途/当前并发、最老排队项相对 2 秒等待，经 `pressure_value` 得 U 并调用 `observe_pressure`。
  - 测试：单端点 64 项×4096 字节（端点项/字节 100%）连续 3 个窗口晋升 L4，并发 8→4；`revoke` 清空后 10 窗口严格低于 95-10 降至 L3，再 10 窗口降至 L2。
  - 最老交互等待：控制队列项等待 4000ms（超过 2s 预算）连续 3 窗口晋升 L4。
- 调度驱动真实业务连接：
  - `pump_business_once(&mut conn, &mut sched, limit)` 从调度器取批（受拥塞并发上限裁剪），对每项发送前复检生命周期（Stopped 拒绝全部 / 非 Running 拒绝 Envelope）与目标撤权；发送成功后 `complete` 归还额度；批后 `sample_pressure`。
  - 测试：提交 2 条应用（目标 receiver 与 revoked_target）+1 条控制（PING），撤权 revoked_target 清理 1 项；驱动实际发送 2 项（P0 PING 先于 P1 Envelope），服务端收到并回 Receipt/Pong；客户端收到 Pong、Receipt；统计队列/在途/当前额度归零，峰值应用/控制均 ≥1；未发送项目标未收到。
  - 退出：再提交 1 条应用后 `begin_shutdown`，新应用提交返回 Busy；`pause_queued_on_shutdown` 转暂停 1 项且不发送（pump 返回 0）；保存检查点后 finish 成功为 Stopped，之后控制提交也 Busy；服务端计数保持 1 条消息/1 个 Ping。

## 命令与结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 60 通过（含 m0_4_scheduler 5、m0_4_driver 1） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `git diff --check` | 不适用 | 非 Git 目录 |

## 未测项与已知限制

- 驱动仅覆盖 `BusinessConnection` 的发送；`DataChannel`/文件分块、群组分发、业务文件控制流尚未改为经调度队列自动泵送；接收端读取仍由调用方单独驱动，未做单连接读写双工的完整循环任务。
- 压力采样在 `pump_business_once` 每批后调用，没有独立周期定时器/窗口对齐；`sample_pressure` 使用当前时间，未在长时间空闲/运行中自动采样；未实现 RTT/回执 P99/落盘延迟/重传指标采样。
- 未做每端点独立额度队列、DRR 未用份额借用、超时自动回收（忘记 `complete` 仍会占额度）；调度项预算由调度器持有，`BusinessConnection` 同时 `attach_load` 会重复预留，驱动模式约定连接不附加同一 `LoadControl`（未强制校验）。
- 未做进程信号/线程/句柄/定时器回收、真实 RSS/慢消费者背压、长时间公平性；未做 10 GB 背景文件、10000 消息/控制样本、3 轮、P99 门槛、双机同局域网、真实断电/介质耐久、Windows x64、NFC/K06、独立实现互通与 M0 复核。
- 回退：回退 `load.rs` 端点占用方法、`scheduler.rs` 消息/时间/采样增补、移除 `driver.rs` 与 `m0_4_driver.rs`、还原 `lib.rs`、`WORK.md`/OpenSpec 勾选。

# M0.4c 有界调度队列、DRR 与拥塞并发联动

- 日期：2026-12-22
- 范围：M0.4c（`TrafficScheduler` 有界队列：P0 预留优先与最大连续突发、P1～P4 DRR 权重 8/4/2/1、每端点轮转、拥塞并发上限联动、撤权按目标清队列、退出暂停队列与额度回收）
- 工作目录：`/mnt/e/projects/asend`（非 Git 仓库）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部组件/服务
- 边界：**调度器为可测试队列核心；尚未替换/接入 `BusinessConnection`/`DataChannel` 的实时发送循环，压力采样仍由调用方驱动；正式 10 GB/10000/3 轮基准、双机、断电/Windows/NFC/K06、独立实现互通仍 NOT_RUN。**

## 变更文件

- 修改 `crates/asend-core/src/load.rs`（`NodeBudget::try_acquire_control/release_control`、`try_acquire_application/release_application` 供队列持有预留；峰值统计补齐）
- 新增 `crates/asend-core/src/scheduler.rs`（`Priority`、`ScheduledWork`、`QueueStats`、`TrafficScheduler`）
- 修改 `crates/asend-core/src/lib.rs`
- 新增 `crates/asend-core/tests/m0_4_scheduler.rs`
- 更新 `WORK.md` 与 OpenSpec M0.4c 变更

## 过程说明

本卡先实现调度队列再写测试；首轮 1 个测试失败为测试在单端点提交 75 项 4096 字节，先命中单端点 64 项上限 `PerEndpointLimit`；将权重样本缩小为 32/16/8/4（60 项、245760 字节 ≤ 端点额度）后通过，未放宽产品上限。未保留实现前失败测试记录（流程偏差）。

## 覆盖内容

- 有界队列与抢占：
  - P0 控制队列优先，连续最多 16 项后让出一个普通队列项（测试 20 项 P0 + 20 项 P1：前 16 为 P0，第 17 为 P1，后续剩余 4 项 P0）；完成项后当前额度归零，`peak_budget` 记录峰值控制 20 项/应用 20 项。
- DRR 与端点轮转：
  - P1～P4 权重 8:4:2:1，基础量子 4 KiB；60 项、每项 4096 字节时首轮 15 项精确为 8×P1、4×P2、2×P3、1×P4 且按优先级连续发完各自赤字；测试覆盖每项字节数占用赤字与多轮继续。
  - 同优先级不同端点间轮转：端点 A 两项、B 两项时出队顺序 A、B、A、B。
- 拥塞联动：
  - 观测 62、67、83 后进入 L2，并发上限由 8 降至 4；`drain_batch(10)` 只发出 4 项（in-flight 受并发限制），完成后下一批仍最多 4 项。
- 额度无部分预留与撤权/退出：
  - 单端点提交第 65 项返回 `PerEndpointLimit` 且队列仍 64 项；`revoke(target)` 丢弃该目标 64 项并归还应用额度（当前 0）。
  - 混合目标撤权只清目标队列（T1 2 项被清、T2 1 项保留并可出队）；控制与普通队列均按目标过滤。
  - `begin_shutdown` 后 `submit_app` 返回 `BUSY`；`pause_queued_on_shutdown` 将剩余 3 项转暂停并归还应用/控制额度；保存检查点后 `finish_shutdown` 成功，之后控制提交也返回 `BUSY`。

## 命令与结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 58 通过（含 m0_4_scheduler 4） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `git diff --check` | 不适用 | 非 Git 目录 |

## 未测项与已知限制

- 调度器尚未接入实时 `BusinessConnection`/`DataChannel` 发送循环：当前 `drain_batch` 产出工作项由调用方发送并调用 `complete`；若调用方忘记 `complete` 会保留额度/Tx 槽（设计约束），未做超时自动回收。
- 压力 `U` 未自动采样与自动升降级：`observe_pressure`/`force_l4` 仍由调用方驱动；未按队列项/字节/槽位/最老等待比值自动计算并注入。
- 未做每端点独立额度队列（端点在优先级内轮转，但预算仅全局应用+单端点提交上限）；未实现 P0 256 项/256 KiB 与普通队列预留借用细节的完整隔离（通过 NodeBudget 分账但调度器未额外预留）；未做 DRR 借用未用份额。
- 退出未接进程信号/线程/句柄/定时器回收，未在 `pause_queued_on_shutdown` 时持久化对象暂停状态（仅释放队列并计数）；业务/文件发送路径的撤权接入沿用 M0.4b 范围。
- 未做真实 RSS/慢消费者背压、跨目标与多任务争用压力、正式 10 GB/10000 样本/3 轮双机基准、真实断电/介质耐久、Windows x64、NFC/K06、独立实现互通、M0 复核。
- 回退：移除 `scheduler.rs` 与 `m0_4_scheduler.rs`、回退 `load.rs` 队列用 acquire/release 方法、还原 `lib.rs`、`WORK.md`/OpenSpec 勾选。

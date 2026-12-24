# M0.4bm 在途工作超时取消与多任务公平

- 日期：2026-12-22
- 范围：backlog 1.3b4，在途工作超时/取消与单调度器多任务公平
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**未实现协议层取消帧与真实网络在途取消端到端测试；1.6d2 默认 scheduled 切换未做；正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/scheduler.rs`：ScheduledWork 增 `started_at`；SchedulerInner 增 `in_flight_work: HashMap<u64, InFlightWork>` 与 `cancelled_in_flight`；drain 登记在途；`complete` 只释放已登记项（重复/迟到幂等）；新增 `cancel_in_flight(id)`、`expire_in_flight_at(now,max_age)`、`with_in_flight_timeout(max_age)` 并接入 `sample_pressure` 自动过期；QueueStats 增 `cancelled_in_flight`。
- `crates/asend-core/tests/m0_4_scheduler.rs`：新增在途超时/显式取消/迟到 complete 幂等与混合 P0/P2 多端点公平测试（先红灯缺字段/方法）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 129 通过（新增 2 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 76 passed, 0 failed |

## 未测项与已知限制

- 未实现协议取消帧传播；超时/取消仅回收本地调度器在途预算，不保证对端已停止处理。
- 公平测试为调度器层混合工作负载，不是真实单 TCP 连接上的端到端并发压测。
- 在途工作不持久化，进程重启丢失。
- 未做 1.6d2 调用方默认 scheduled 切换。
- 正式基准、双机、断电、Windows/NFC/K06、M0 复核 NOT_RUN。
- 回退：还原 `scheduler.rs` 与测试，删除本变更/证据并还原 `WORK.md` 与 backlog 勾选。

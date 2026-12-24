# M0.4am 每端点独立 DRR 队列与余额

- 日期：2026-12-22
- 范围：每个端点独立 app 队列、DRR 余额/借用/上限与端点轮转
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**定时自动回收触发、在途超时取消、端点内按目标轮转、进程信号/句柄/定时器回收、正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/scheduler.rs`：新增 `EndpointDrr`；SchedulerInner 以 `endpoint_apps: HashMap` + `endpoint_order` + `last_app_endpoint` 保存 app 状态；全局取批按端点轮转，定向取批只操作该端点；refill/pick 复用原 DRR 算法并保留借用与 65536 上限；revoke/shutdown/reclaim/stats/pressure 适配并移除空端点。
- `crates/asend-core/tests/m0_4_scheduler.rs`：新增 `endpoint_drr_deficits_are_isolated`（先红灯：旧共享余额使 B 首项为 P3）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 102 通过（新增 1 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 51 passed, 0 failed |

## 未测项与已知限制

- 未实现自动定时回收触发（`reclaim_expired` 仍需调用方）；未处理 in-flight 超时取消。
- 端点内仍 FIFO，未按目标 Subject 轮转。
- 端点轮转顺序为首次提交顺序；端点清空后重新提交会排到末尾。
- 未做大规模端点 map 清理/长时间内存压力测试。
- 正式基准/双机/断电/Windows/NFC/K06/M0 复核 NOT_RUN。
- 回退：还原 scheduler 与测试改动，删除新 OpenSpec 变更、本证据并还原 WORK/勾选。

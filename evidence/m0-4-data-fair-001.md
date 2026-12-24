# M0.4aa D 队列端点轮转公平

- 日期：2026-12-22
- 范围：全局 D 数据队列取批按端点轮转；保留端点定向取批
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**接收 Rx 槽位背压、暂停恢复重新入轮、2 MiB 清单全局预算、正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/scheduler.rs`：SchedulerInner 新增 `last_data_endpoint`；新增 `pick_data`，全局取批优先选择端点不同于上次的项，否则回退匹配；仅全局取批更新 last，定向取批保持只筛指定端点。
- `crates/asend-core/tests/m0_4_endpoint_isolation.rs`：新增 `global_data_batch_rotates_endpoints_round_robin`（先红灯：A/A/B 取3项得到 A/A/B，实现后为 A/B/A）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 89 通过（新增 1 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 39 passed, 0 failed |

## 未测项与已知限制

- 仅实现端点级轮转；同一端点内多任务仍 FIFO，未按 transfer/file 轮转或暂停后重新入轮。
- 未实现接收 Rx 槽位背压（NodeBudget Rx 槽仍未接入数据接收路径）。
- 未实现 2 MiB 全局清单处理缓冲预算/流式索引。
- 定向取批会改变队列结构但不更新 `last_data_endpoint`，其后的全局取批仍按上次全局端点继续；未做混合定向/全局序列公平性测试。
- 正式基准/双机/断电/Windows/NFC/K06/M0 复核 NOT_RUN。
- 回退：还原 scheduler 与测试改动，删除新 OpenSpec 变更、本证据并还原 WORK/勾选。

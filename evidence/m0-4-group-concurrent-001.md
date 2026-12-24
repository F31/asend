# M0.4bg 并发群分发

- 日期：2026-12-22
- 范围：固定群对在线目标并发握手/收发，按原顺序汇总结果与写入 deliveries
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**未实现并发上限/限流、共享 BindingStore 并发修改合并、批量 DB 事务；正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/group.rs`：dispatch_fixed_group_inner 使用 JoinSet 并发在线目标 connect+exchange（scheduled 路径预取端点 key）；任务返回 TargetOutcome{Offline,Failed,Connected(Box<Option<Message>>)} 与 idx；主流程按目标顺序激活绑定、begin_attempt、apply_receipt/mark_unknown；保留 prepare_group_outbound 前置与快照顺序。
- `crates/asend-core/tests/m0_2_discovery_group.rs`：honest_member 增加 delay 参数；新增 `fixed_group_dispatch_runs_target_handshakes_concurrently`（两成员延迟 400ms，断言总耗时 <700ms 且均 delivered）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 117 通过（新增 1 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 70 passed, 0 failed |

## 未测项与已知限制

- 并发目标数量无上限/信号量，成员很多时可能瞬时创建大量连接任务；未做压力测量。
- 每个任务使用克隆的 BindingStore，成功连接后在主流程对原 store 激活；未合并其他并发变更。
- deliveries/receipts 仍逐目标顺序写库，未批量事务；数据库写仍是串行瓶颈。
- 测试依赖 400ms 延迟与 <700ms 阈值证明并发，CI 极端负载下可能抖动；本机通过。
- 未做真实多机/慢网络/丢包并发群分发验收。
- 正式基准/双机/断电/Windows/NFC/K06/M0 复核 NOT_RUN。
- 回退：还原 group 与测试改动，删除新 OpenSpec 变更、本证据并还原 WORK/勾选。

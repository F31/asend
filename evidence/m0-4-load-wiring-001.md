# M0.4b 过载/撤权/退出接入实际发送路径

- 日期：2026-12-22
- 范围：M0.4b（`LoadControl` 接入 `BusinessConnection::send` 与 `DataChannel::send`；峰值预算统计；撤权按目标生效；退出拒绝新应用写；真实发送路径混合回环复测）
- 工作目录：`/mnt/e/projects/asend`（非 Git 仓库）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部组件/服务
- 边界：**仍为小样本回环观察，不是 10 GB/10000 样本/3 轮正式基准；双机、真实断电、Windows、独立实现互通仍 NOT_RUN。**

## 变更文件

- 修改 `crates/asend-core/src/load.rs`（`LoadControl` 统一持有 budget/congestion/revocation/shutdown；预算峰值统计 `peak_snapshot`）
- 修改 `crates/asend-core/src/business.rs`（`BusinessConnection::attach_load`；`send` 在应用/控制帧写入前检查 shutdown 生命周期、按目标 Subject 撤权、预留应用/控制额度，写完成后释放；新增 `BusinessError::Load`）
- 修改 `crates/asend-core/src/data.rs`（`DataChannel::attach_load`；`send` 在 Block 写入前检查 shutdown、目标撤权与 Tx 文件槽额度，写完成后释放；Open/DataEnd 检查撤权/停止）
- 修改 `crates/asend-core/src/files.rs`（`FileError::Load` 与 From<LoadError>）
- 修改 `crates/asend-core/tests/m0_4_load.rs`（混合回环改用真实连接/通道内建 LoadControl 路径）
- 更新 `WORK.md` 与 OpenSpec M0.4b 变更

## 失败到通过记录

1. 接入后首轮混合测试失败：`peak.app_items==0`，定位为 `NodeBudget::reserve_application/reserve_manifest` 峰值统计补丁未落（仅当前计数更新，未更新峰值字段）。补齐峰值更新后通过。
2. 最终 `cargo test --workspace --locked` 退出 0：54 个测试通过；`fmt`/`check`/`clippy -D warnings` 均退出 0。

## 覆盖内容

- `BusinessConnection` 接入：
  - `attach_load(Arc<LoadControl>)` 后每个 `send` 编码完成即检查：Stopped 拒绝全部新写；应用帧（Envelope）在非 Running 一律 `Load(Busy)`；按 peer 主体 Subject 检查撤权（单目标撤权不影响其他目标）；应用帧预留 application 额度、其他帧预留 control 额度，写入成功或失败均释放（RAII）。
  - 混合回环中 20 条持久 Envelope + 5 次 PING/PONG 全部经该路径；随后对 receiver 主体撤权，下一次 Envelope 返回 `BusinessError::Load(LoadError::Revoked)` 且未发送；开始退出后新 Envelope 返回 `Load(Busy)`；保存检查点并 finish 后 `Lifecycle::Stopped`，新 Envelope 仍 `Busy`；退出/撤权测试前所有 20 条消息与 5 个控制样本仍为 0 失败。
- `DataChannel` 接入：
  - `attach_load(load, target)` 后每个 Block 发送前检查 shutdown（非 Running 拒绝 Block）、目标撤权与 Tx 文件槽额度（≤4 MiB）；额度在写入后释放；Open/DataEnd 同样检查撤权与停止。
  - 混合回环文件发送循环第 5 块后对独立 `file_target` 撤权；后续 `send_block` 由 `DataChannel` 返回 `FileError::Load(LoadError::Revoked)` 并停止，实际成功写 5 块、撤权后授权写 0；接收端只落 5 块并转 PAUSED，与业务目标撤权互不影响（单目标原则）。
- 实测观察值（`--nocapture` 输出）：
```
M04_TIMELINE messages=20 controls=5 failures=0 p50_us=2727 p95_us=3009 p99_us=3206 control_p99_us=360 peak_app_items=1 peak_app_bytes=111 peak_control_items=1 file_blocks_written=5 writes_after_revoke=0 revoke_stop_us=3 peak_file_slots=1
```
  峰值由 `NodeBudget::peak_snapshot` 在真实发送预留路径记录；峰值应用 1 项/111 字节、控制 1 项、文件槽 1；暂停/撤权本地停发观测 3 微秒。上述数字仅为本机单次回环观察，不声称 PERF-20/P99 阈值达标。

## 命令与结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 54 通过（含更新后的 m0_4_load 4） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `git diff --check` | 不适用 | 非 Git 目录 |

## 未测项与已知限制

- 拥塞分级未自动驱动发送并发或队列暂停：`LoadControl::observe_pressure`/`force_l4` 仍由调用方驱动；`BusinessConnection`/`DataChannel` 仅使用生命周期/撤权/额度，未按 L1～L4 自动降并发或暂停批量。
- 未实现统一队列/调度器（DRR 权重、P0 连续 16 项、按端点轮转、队列峰值与排队 P99）；当前额度按每次发送帧预留与释放，不限制持久待发总队列。
- 退出未接进程信号/线程/句柄/定时器回收；`ShutdownController` 队列计数未与连接未决工作联动，未测退出超时/缺失依赖/进程退出；未接文件恢复/群组发送的撤权门（仅业务 Envelope/文件 Block 路径已接，群分发与业务文件控制帧经 BusinessConnection / DataChannel 已覆盖部分）。
- 未做真实 RSS 统计、慢消费者背压、跨目标公平、并发多任务压力、10 GB 背景文件、10000 消息/控制样本、3 轮基准、双机同局域网、真实断电/介质耐久、Windows x64、NFC/K06、独立实现互通与 M0 复核。
- 回退：回退 `load.rs` LoadControl/峰值、`business.rs` send 注入与 BusinessError::Load、`data.rs` send 注入、`files.rs` FileError::Load、测试改动并还原 `WORK.md`/OpenSpec 勾选。

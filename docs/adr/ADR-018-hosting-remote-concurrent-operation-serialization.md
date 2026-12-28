# ADR-018 远程托管请求同操作并发幂等串行化（HOST-57）

- 日期：2026-12-28
- 状态：已采纳（HOST-57 本地并发正确性收口：同一 `AppService`/进程内远程 ops 与会员取件请求在操作级临界区串行化，避免并发同 `operation_id` 重复计费或误报版本冲突）
- 范围：`AppService` 进程内远程操作锁、`process_hosting_remote_ops_request`、`process_hosting_remote_member_request`；不修改 wire/ALPN/schema/依赖
- 关联：`ADR-014-hosting-member-retrieval-replay-audit.md`、`ADR-015-hosting-member-replay-audit-transaction.md`、`ADR-016-hosting-platform-ops-replay-audit-transaction.md`、`ADR-017-hosting-remote-bounded-connections.md`、HOST-43、HOST-48、HOST-53、HOST-54、HOST-57

## 问题

HOST-48/HOST-53 的会员取件 replay 与投递审计已单事务保存，但处理流程仍是：

1. 读取持久 replay 记录；
2. 未命中时执行授权/撤销/摘要校验、读取内容并扣减带宽账本；
3. 再把 replay 记录与审计事件原子保存。

同一 `operation_id` 的多个并发请求可能同时在第 1 步未命中，再同时执行带宽扣减，随后在资源账本 `revision` 上冲突，导致本应幂等成功的请求返回 `HOSTING_VERSION_CONFLICT`（或潜在重复计费窗口）。平台只读运营通道也存在同类并发重放检查与保存窗口，虽然原子写入可防止重复审计，但应保持单次操作串行语义一致。

## 决定

1. **进程内操作锁**：`AppService` 新增共享 `Arc<Mutex<()>>`（`hosting_remote_lock`），提供 `lock_hosting_remote_operation()`；由于 `AppService` clone 共享同一把锁，所有 clone 看到同一临界区。
2. **覆盖两条远程处理路径**：`process_hosting_remote_ops_request` 与 `process_hosting_remote_member_request` 在完成纯逻辑/身份前置校验后获取该锁，并在“读取既有 replay 记录 → 执行/计费 → 原子保存 replay+审计”期间持有，函数返回时自动释放。
3. **保持既有语义**：首个请求执行真实取件并扣减带宽、写 `MEMBER_RETRIEVE_DELIVERED`；后续同操作同摘要请求命中持久 replay，走 `retrieve_hosting_object_for_replay`（仍完整执行撤销/降级/过期/摘要校验、仅跳过重复扣费）并写 `MEMBER_RETRIEVE_REPLAYED`；异摘要 `OPERATION_CONFLICT`、时钟回拨 `CLOCK_UNTRUSTED`、撤销拒绝均保持不变。
4. **边界与限制**：
   - 仅为单进程内所有远程请求的串行化临界区，不是分布式锁或多进程协调；多个进程共享同一数据目录时的并发同操作仍未演练（`NOT_RUN`）；
   - 仍不把带宽扣减、内容读取与 replay/审计放入同一 SQLite 事务；真实断电/kill -9、崩溃窗口、慢磁盘/ENOSPC/EIO、真实双机并发压力与独立安全审计仍 `NOT_RUN`；
   - 不修改 `hosting.sqlite` schema（仍 v2）、r2/X101/`Envelope`/ALPN/依赖；远程控制契约仍 `DRAFT_NOT_FROZEN`。

## 验证结果

- 先写失败行为测试 `hosting_remote_member::member_retrieval_concurrent_same_operation_is_idempotent_and_charged_once`：8 个线程经 barrier 同时调用同 `operation_id` 会员取件，修复前返回 `HOSTING_VERSION_CONFLICT` 失败退出 101（`evidence/HOST-57/red-concurrent-operation.log`）。
- 实现后：8 个并发请求全部返回成功且内容一致；带宽账本 `used_bytes` 仅一份对象大小、`revision=1`；`MEMBER_RETRIEVE_DELIVERED` 恰 1 条、`MEMBER_RETRIEVE_REPLAYED` 恰 7 条；其余定向/架构/fmt/clippy/真实双机/全量结果见 `evidence/HOST-57.md`。

## 可逆退出

删除本 ADR、`evidence/HOST-57*` 与 architecture 守卫；移除 `AppService.hosting_remote_lock`/`lock_hosting_remote_operation` 及两处调用；还原并发测试/WORK/计划/评审增补；不触碰既有 schema、历史证据或 `evidence/UI-GUIDE-01/`。

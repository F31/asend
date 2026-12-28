# ADR-019 平台远程事件读取先校验/预读再原子提交并本地构造 payload（HOST-58）

- 日期：2026-12-28
- 状态：已采纳（HOST-58 补齐 HOST-54 评审保留的“events 提交后读取失败窗口”：`PlatformEventsRead` 在保存 replay+审计前先完成事件读取，保存时返回持久审计事件 ID 并在内存中构造公开 payload，提交后不再读取事件列表）
- 范围：`HostingRepository::save_remote_request_with_event` 返回 `Option<u64>`、SQLite/内存合同、`AppService::save_hosting_platform_access_and_request` 返回已存事件、`process_hosting_remote_ops_request` 的 `PlatformEventsRead` 顺序与 payload 构造；不修改 wire/ALPN/schema/依赖
- 关联：`ADR-015-hosting-member-replay-audit-transaction.md`、`ADR-016-hosting-platform-ops-replay-audit-transaction.md`、`ADR-018-hosting-remote-concurrent-operation-serialization.md`、HOST-54、HOST-57、HOST-58

## 问题

HOST-54 将平台只读远程运营的 replay 与 `PlatformAccess` 审计放入同一事务，但 `PlatformEventsRead` 仍是：

1. 先原子保存 replay + `PLATFORM_EVENTS_READ` 审计；
2. 提交后再调用 `hosting_platform_events` 读取事件列表构造公开 payload。

若步骤 2 读取失败，请求向客户端返回 Unavailable，但 replay 记录与审计已经持久化；客户端以同一 `operation_id` 重试时会走 replay 分支只拿到元数据、不再有 payload，形成“已审计/已占用操作但无事件结果”的窗口。此外，读事件失败前已经写入审计也不符合“失败不留下成功状态”的本地目标。

## 决定

1. **存储合同返回事件 ID**：`HostingRepository::save_remote_request_with_event` 返回 `Result<Option<u64>, HostingError>`：
   - 新插入 replay + 审计事件成功时返回 `Some(stored_event_id)`（SQLite 为事件 INSERT 的 `last_insert_rowid()`）；
   - 同记录同摘要已存在且 replay 校验通过时返回 `None`（不追加事件）；
   - 冲突/非法仍不写任一表。
2. **应用层返回已持久化事件**：`AppService::save_hosting_platform_access_and_request` 构造草稿事件并调用仓库；新增时用返回 ID 补全为已存事件并 `validate_stored`，返回 `Some(HostingEvent)`；重放返回 `None`。
3. **`PlatformEventsRead` 先预读再保存**：处理函数在保存前调用 `hosting_platform_events` 读取当前事件列表（受 `event_limit` 限制，仍校验平台运营授权）；预读失败直接返回错误且不写 replay/审计。随后原子保存 replay+审计，使用返回的已存事件在内存中构造与原有列表语义一致的 payload：
   - 预读事件数量小于 `event_limit` 时把新 `PLATFORM_EVENTS_READ` 事件附加在末尾；
   - 已达 `event_limit` 时保持原 `ORDER BY event_id ASC LIMIT` 行为不包含新事件。
   提交后不再读取事件列表，因此不存在“已提交但无 payload”的读取失败窗口。若在已排除既有记录后保存意外返回 `None`，按内部错误 `HOSTING_REMOTE_EVENT_NOT_PERSISTED` 返回，不伪造成功 payload。
4. **边界与限制**：
   - 仍仅在单进程操作锁（HOST-57）内串行；其他进程/其他本地事件并发插入与预读之间仍可能存在非事务快照差异（`NOT_RUN` 多进程并发演练）；
   - 仍不把事件读取/内容读取/带宽扣减与 replay/审计放入同一 SQLite 事务；真实断电/kill -9、崩溃注入、ENOSPC/EIO、真实双机故障/弱网/容量、独立安全审计仍 `NOT_RUN`；
   - 不修改 `hosting.sqlite` schema（仍 v2）、r2/X101/`Envelope`/ALPN/依赖；平台远程控制仍 `DRAFT_NOT_FROZEN`/`NOT_FROZEN`。

## 验证结果

- 先写失败行为测试（test 注入 repository 故障）：
  - `remote_events_read_fault_after_atomic_save_keeps_success_payload_and_single_audit`：旧实现保存后读事件失败返回 Unavailable；新实现返回 Success 且 payload 含 `PLATFORM_EVENTS_READ`、replay 记录存在、审计恰 1 条；
  - `remote_events_read_precheck_failure_persists_neither_replay_nor_audit`：旧实现先保存后读失败留下 replay+审计；新实现预读失败不持久化任何 replay/审计。
  修复前两项均失败退出 101（`evidence/HOST-58/red-events-window.log`）。
- 实现后 `hosting_remote_ops` 7 passed；store 合同/迁移、会员回归、架构/fmt/clippy/真实双机/全量结果见 `evidence/HOST-58.md`。

## 可逆退出

删除本 ADR、`evidence/HOST-58*` 与 architecture 守卫；将 `save_remote_request_with_event`/`save_hosting_platform_access_and_request` 返回类型还原为 `()`，还原 `process_hosting_remote_ops_request` 的保存后读事件逻辑；还原测试/WORK/计划/评审增补；不触碰既有 schema、历史证据或 `evidence/UI-GUIDE-01/`。

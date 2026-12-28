# ADR-016 平台只读远程运营 replay 与审计单事务提交（HOST-54）

- 日期：2026-12-28
- 状态：已采纳（HOST-54 本地补齐：平台只读远程请求 `PlatformAccess` 审计与 `hosting_remote_requests` replay 记录在同一 `hosting.sqlite` 事务内提交）
- 范围：复用 HOST-53 的 `HostingRepository::save_remote_request_with_event`；补齐 HOST-42 评审“远程查询动作与 replay 记录保存不是单事务，崩溃窗口可能重复审计”的本地边界；不改 wire/schema/依赖
- 关联：`ADR-015-hosting-member-replay-audit-transaction.md`、HOST-41 replay/schema、HOST-42 平台只读远程运营通道、HOST-53、HOST-54

## 问题

HOST-42 平台只读远程通道在成功路径上先调用 `record_platform_operator_access` 追加 `PlatformAccess` 审计，再读取快照/事件并调用 `save_hosting_remote_request` 保存 replay 记录。两写不在同一事务：

- 审计已写但 replay 保存失败/崩溃时，重试会再次追加审计并重复执行查询；
- replay 已写但审计缺失时无法观察访问；
- 快照读取失败前已写审计，失败请求会留下成功访问审计痕迹。

HOST-53 已提供 `save_remote_request_with_event` 单事务端口；本卡将平台只读远程通道接入该端口。

## 决定

1. **应用服务原子方法**：`AppService::save_hosting_platform_access_and_request(caller, tenant_id, action, record)` 复核对配置独立服务主体/租户授权，构造 `HostingEventKind::PlatformAccess` 事件（结果码 `PLATFORM_STATUS_READ` 或 `PLATFORM_EVENTS_READ`，target 为平台租户，仅公开主体/租户/结果码/修订/时间），调用 `hosting.save_remote_request_with_event(record, &event)` 在同一事务写事件与 replay 记录。
2. **处理顺序**：
   - `PlatformStatusRead`：先读取公开状态快照并生成公开 payload/state；再原子保存审计+replay；最后返回 payload。快照读取失败不会留下成功审计或 replay；
   - `PlatformEventsRead`：先原子保存审计+replay（事件写入后同一事务提交），再读取公开事件列表生成 payload；payload 保持包含当前 `PLATFORM_EVENTS_READ` 公开事件；事件读取失败时 replay 已存在（后续同请求按 replay 返回无新 payload，不重复审计/查询）；该窗口在限制中诚实记录；
   - 其他动作仍拒绝；同 operation 异摘要仍由前置 replay 检查返回 `OPERATION_CONFLICT`，不触发新审计。
3. **幂等/冲突**：同操作同内容重放沿用既有路径：不再次写事件、不返回新快照 payload（`public_payload=None`）；`CLOCK_UNTRUSTED`/`OPERATION_CONFLICT` 仍拒绝。
4. **保留限制（NOT_RUN）**：真实断电/kill -9 注入与并发压力、payload 读取在事务提交后的失败窗口语义、平台控制写/接管/租约回收（仍 `NOT_FROZEN`）、外部存储/弱网/容量/独立安全审计仍不执行；不改 `hosting.sqlite` schema（仍 v2）或 r2/X101。

## 验证结果

- 先写失败 architecture 守卫 `hosting_platform_remote_replay_and_audit_commit_in_one_transaction`（缺 ADR/应用方法编译失败退出 101，`evidence/HOST-54/red-architecture.log`）。
- 实现后：`hosting_remote_ops` 4 项、`hosting_remote_ops_cli` 1 项、store 合同 5 项、`hosting_remote_member` 5 项、architecture、fmt/clippy/openspec/真实双机回归/全量 ci-check 结果见 `evidence/HOST-54.md`。

## 可逆退出

删除本 ADR、`evidence/HOST-54*` 与 architecture 守卫，移除 `save_hosting_platform_access_and_request` 与 `process_hosting_remote_ops_request` 原子接入，还原 WORK/计划/评审增补；不触碰既有 schema、历史证据或 `evidence/UI-GUIDE-01/`。

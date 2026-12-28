# ADR-015 会员取件 replay 与投递审计单事务提交（HOST-53）

- 日期：2026-12-27
- 状态：已采纳（HOST-53 本地补齐：会员取件首次成功时 replay 记录与 `MemberAccess` 投递审计在同一 `hosting.sqlite` 事务内提交）
- 范围：在 HOST-48 会员取件 replay/审计基础上，补齐 `hosting_remote_requests` 与 `hosting_events` 双写原子性；不修改 wire/schema/依赖
- 关联：`ADR-014-hosting-member-retrieval-replay-audit.md`、HOST-41 replay/schema、HOST-48 会员取件 replay/审计、HOST-53

## 问题

HOST-48 首次成功取件依次调用 `save_hosting_remote_request` 和 `record_hosting_member_access` 两个独立存储事务。若两者之间崩溃或存储失败，可能出现：

- replay 记录已存在但无投递审计事件；或
- 投递审计已追加但 replay 记录缺失，重试再次计费并再次追加审计。

HOST-48 评审将“replay 保存与审计追加不是单事务”列为保留风险；本卡在不改 schema 的前提下为首次成功路径提供单事务写入。

## 决定

1. **仓储原子端口**：`HostingRepository` 新增 `save_remote_request_with_event(record, event)`。实现必须先校验 `record` 与 `event`，在同一个事务/锁内完成：
   - 若同租户/operation_id 记录已存在，按 `verify_replay` 验证，幂等相同请求不重复追加事件；冲突返回 `OPERATION_CONFLICT`（不写事件）；
   - 校验 replay_nonce 租户内唯一；复用时返回 `OPERATION_CONFLICT`（不写事件/记录）；
   - 通过后同一事务写入 `hosting_events` 与 `hosting_remote_requests`，任一失败整体回滚；
   - 事件/记录校验失败（如 draft event_id 非零、记录期限非法）不写任何行。
2. **SQLite 单事务实现**：`HostingManager` 在单个 `TransactionBehavior::Immediate` 事务中完成 replay 查询/幂等校验、nonce 唯一性检查、事件 INSERT 与 remote request INSERT 后一次提交；复用既有表，不新增 schema/表/列、不修改 `messages.db`/`files.sqlite`。
3. **内存合同与端口一致**：`MemHostingRepository` 在同一互斥锁内先完成全部校验再写入，供 store 合同测试与 SQLite 对齐；`UnavailableHostingRepository` 返回存储不可用，不伪造成功。
4. **会员首次投递路径接入**：`AppService::save_hosting_member_retrieval` 构造 `MemberAccess` 事件（`MEMBER_RETRIEVE_DELIVERED`，公开 ID/主体/租户/修订/结果码，不含正文/路径/文件名/storage_ref），调用原子端口；`process_hosting_remote_member_request` 首次成功路径只调用该原子方法，重放路径仍调用 `record_hosting_member_access(..., true)` 追加 `MEMBER_RETRIEVE_REPLAYED` 审计（不写 replay 记录、不扣带宽）。
5. **保留限制（NOT_RUN）**：带宽扣减与内容读取仍在数据库事务之外；平台只读运营通道的审计/replay 双写尚未接入本方法；真实断电/崩溃注入/并发同 operation 压力未执行；整体跨机契约仍 `PROPOSED_NOT_FROZEN` / 远程控制 `NOT_FROZEN`。

## 验证结果

- 先写失败测试：`asend-store-sqlite/tests/hosting_contract.rs::memory_and_sqlite_remote_request_with_event_are_atomic`，实现前缺少端口方法编译失败退出 101（`evidence/HOST-53/red-store-atomic.log`）。
- 实现后：store 合同内存/SQLite 通过（首次成功同时落事件+记录；重复同记录幂等不重复事件；冲突 digest/复用 nonce/非法事件/非法记录均不写任何行）；`hosting_remote_member` 5 项回归通过；定向/架构/fmt/clippy/openspec/全量 ci-check/真实双机回归结果见 `evidence/HOST-53.md`。

## 影响与可逆退出

- 新增单一仓储端口方法、SQLite/内存实现、AppService 内部方法和测试；无新增依赖/网络/schema/协议变更，体积/运行影响可忽略。
- 可逆退出：删除本 ADR、HOST-53 证据/测试与 architecture 守卫，移除 `save_remote_request_with_event` 端口及实现、`save_hosting_member_retrieval` 与 `process_hosting_remote_member_request` 接入，还原 WORK/计划/评审记录；不触碰历史证据或 `evidence/UI-GUIDE-01/`。

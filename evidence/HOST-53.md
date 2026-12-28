# HOST-53 会员取件 replay 与投递审计单事务提交

2026-12-27，任务 **HOST-53**（补齐 HOST-48 评审保留风险：会员取件首次成功的 replay 记录与 `MemberAccess` 投递审计由两个独立事务改为同一 `hosting.sqlite` 事务；无 schema/wire/依赖改动）。工作区含 HOST-19～HOST-52 未提交改动；未提交、未推送。

## 1. 目标与边界

- 首次成功取件：`hosting_remote_requests` 与 `hosting_events` 单事务写入，避免“记录存在但无审计”或“审计存在但重试重复计费/重复审计”的崩溃窗口；
- 同操作同内容幂等重放：`verify_replay` 通过且不重复追加事件；异摘要冲突、nonce 复用、非法事件/非法记录均不写任何行；
- 复用既有表，不改 `hosting.sqlite` schema（仍 v2）、不改 `messages.db`/`files.sqlite`、不改 wire/r2/依赖；
- **仍保留**：带宽扣减/内容读取在数据库事务之外；平台只读运营通道的审计/replay 双写尚未接入该方法；真实断电/kill -9 注入、并发同 operation 压力、弱网/容量/独立审计仍 `NOT_RUN`。

## 2. 红灯（test-first）

- 在 `crates/asend-store-sqlite/tests/hosting_contract.rs` 新增 `memory_and_sqlite_remote_request_with_event_are_atomic`；实现前缺 `HostingRepository::save_remote_request_with_event` 编译失败退出 **101**（`evidence/HOST-53/red-store-atomic.log`）。

## 3. 最小实现

- kernel `hosting.rs`：`HostingRepository` 新增 `save_remote_request_with_event(record, event)` 合同（先验记录/事件；已有记录 `verify_replay` 幂等/冲突；nonce 租户唯一；原子写事件+记录）；
- store-sqlite `hosting_manager.rs`：单个 `TransactionBehavior::Immediate` 事务中完成已有记录检查、nonce 检查、`INSERT INTO hosting_events`、`INSERT INTO hosting_remote_requests` 与一次提交；任一失败回滚；
- store 合同测试 `MemHostingRepository`：同一互斥锁内先全部校验后写入，与 SQLite 对齐；
- core：
  - `AppService::save_hosting_member_retrieval` 构造 `HostingEventKind::MemberAccess` 事件（`MEMBER_RETRIEVE_DELIVERED`，仅公开 actor/服务主体/租户/对象 ID/修订/结果码）并调用原子端口；
  - `process_hosting_remote_member_request` 首次成功只走原子方法；重放分支仍调用 `record_hosting_member_access(..., true)` 追加 `MEMBER_RETRIEVE_REPLAYED` 审计，不写 replay 记录、不扣带宽；撤销/降级/摘要校验逻辑不变；
  - `UnavailableHostingRepository` 宏补充该端口返回存储不可用；
- 文档与守卫：新增 `docs/adr/ADR-015-hosting-member-replay-audit-transaction.md`、`cross-machine-contract-review.md` 第 11 节、architecture 新守卫（41 项）。

## 4. 验证结果

- `hosting_contract` **5 passed**（`evidence/HOST-53/store-regression.log`）：内存/SQLite 双合同均验证首次成功同时落事件+记录；同记录重复调用幂等且不重复事件；异摘要冲突/复用 nonce/非法 draft event/非法记录均不写事件/记录；
- `hosting_remote_member` **5 passed**、`hosting_remote_ops` **4 passed**（`core-regression.log`）；
- CLI `hosting_member_retrieve_cli` **1 passed**、`hosting_remote_ops_cli` **1 passed**（`cli-regression.log`）；
- architecture **41 passed**（`architecture.log`）；
- 真实双机回归（`evidence/HOST-53/run-real`）：HOST-42 PASS、HOST-43 PASS（落盘 SHA-256 `e6ee3d87...f0de`、账本重放不变）、HOST-44 PASS、HOST-43 撤销后重放 `HOSTING_ASSIGNMENT_REVOKED` 且账本不变；无残留隧道/服务；
- `fmt`、`clippy -D warnings`、`openspec validate --all --strict`（127 passed）、`git diff --check` 通过；
- 全量 `./scripts/ci-check.sh`：退出 **0**；122 个 cargo test result 全部 ok，**446 passed / 0 failed**；脚本自检通过；openspec **127 passed**（`evidence/HOST-53/ci-check.log`、`ci-check.exit`）。

## 5. 回退方式

删除 `ADR-015`、`evidence/HOST-53.md`、`evidence/HOST-53/`、store 合同新增测试与 architecture 新守卫；还原 kernel 端口方法、SQLite/Mem/Unavailable 实现、AppService `save_hosting_member_retrieval`/remote ops 首次成功接入、WORK/计划/评审增补；不改既有 schema、r2 协议、历史证据或 `evidence/UI-GUIDE-01/`。

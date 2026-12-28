# HOST-54 平台只读远程运营 replay 与审计单事务提交

2026-12-28，任务 **HOST-54**（补齐 HOST-42 评审“远程查询动作与 replay 记录保存不是单事务，崩溃窗口可能重复审计”的本地边界：复用 HOST-53 原子端口，把平台只读远程请求的 `PlatformAccess` 审计与 `hosting_remote_requests` replay 记录放在同一 `hosting.sqlite` 事务提交；无 schema/wire/依赖改动）。工作区含 HOST-19～HOST-53 未提交改动；未提交、未推送。

## 1. 目标与边界

- `AppService::save_hosting_platform_access_and_request`：校验平台独立服务主体/租户，构造 `HostingEventKind::PlatformAccess`（`PLATFORM_STATUS_READ` 或 `PLATFORM_EVENTS_READ`，target 为平台租户，公开主体/租户/结果码/修订/时间）并调用 `HostingRepository::save_remote_request_with_event` 单事务写入事件和 replay 记录；
- `PlatformStatusRead`：先读取公开快照并生成 payload/state，再原子保存审计+replay；快照读取失败不留下成功审计/replay；
- `PlatformEventsRead`：先原子保存审计+replay，再读取事件构造 payload，保持当前 `PLATFORM_EVENTS_READ` 出现在公开 payload 的既有行为；提交后读失败的窗口诚实记为限制；
- 同操作同内容重放不重复审计/不返回新快照 payload；`OPERATION_CONFLICT`/`CLOCK_UNTRUSTED` 语义不变；远程控制仍 `HOSTING_PLATFORM_CONTROL_NOT_FROZEN`；
- **保留限制（NOT_RUN）**：真实断电/kill -9、并发同 operation 压力、发布后读失败窗口故障注入、弱网/容量/独立安全审计、平台远程写/接管/租约回收仍不执行；不改 `hosting.sqlite` schema（仍 v2）/r2/X101/依赖。

## 2. 红灯（test-first）

- 先在 `crates/asend-core/tests/architecture.rs` 增加 `hosting_platform_remote_replay_and_audit_commit_in_one_transaction` 守卫；实现前缺 ADR-016/原子方法，编译失败退出 **101**（`evidence/HOST-54/red-architecture.log`）。

## 3. 最小实现

- core `crates/asend-core/src/app/hosting.rs`：新增 `save_hosting_platform_access_and_request`（构造 `PlatformAccess` 事件并调用 `save_remote_request_with_event`）；
- core `crates/asend-core/src/hosting_remote_ops.rs`：
  - `PlatformStatusRead` 先读快照/生成 payload，再原子保存，失败不写审计/replay；
  - `PlatformEventsRead` 先原子保存（state `EVENTS_READ`），再读事件构造 payload（保留当前事件出现在 payload）；
  - 移除旧的先 `record_platform_operator_access` 再 `save_hosting_remote_request` 双写；重放/冲突/时钟回拨路径不变；
- `hosting_remote_ops.rs` 测试补充断言 events payload 包含当前 `PLATFORM_EVENTS_READ`；
- 文档：新增 `docs/adr/ADR-016-hosting-platform-ops-replay-audit-transaction.md`、`cross-machine-contract-review.md` 第 12 节 HOST-54 评审记录；architecture 新守卫 42 项，并更新既有 remote ops 守卫指向原子方法。

## 4. 验证结果

- `hosting_remote_ops` **4 passed**（含 events payload 包含 `PLATFORM_STATUS_READ`/`PLATFORM_EVENTS_READ`、无 secret/`storage_ref`、重放不重复审计、异摘要冲突、时钟回拨）；
- `hosting_remote_member` **5 passed**、`hosting_platform_ops`（含审批拒绝/审计回归）通过（`evidence/HOST-54/core-regression.log`）；
- CLI `hosting_remote_ops_cli` **1 passed**、`hosting_member_retrieve_cli` **1 passed**（`cli-regression.log`）；
- store `hosting_contract` **5 passed**（原子端口内存/SQLite 合同回归，`store-regression.log`）；
- architecture **42 passed**（`architecture.log`）；
- `fmt`、`clippy -D warnings`、`openspec validate --all --strict`（127 passed）、`git diff --check` 通过；
- 真实双机回归：旧地址 `192.168.124.18` 离线时在 remote mkdir 前失败，记录在 `evidence/HOST-54/run-real/`（环境不可达，未冒充通过）；新网络 `10.0.0.142` 恢复后由 HOST-55 新包真实双机自动化复跑（`evidence/HOST-55/run-10-0-0-142/`）三项全部 PASS，完成 HOST-54 平台只读通道真实回归；
- 全量 `./scripts/ci-check.sh`：退出 **0**；122 个 cargo test result 全部 ok，**448 passed / 0 failed**；脚本自检通过；openspec **127 passed**（`evidence/HOST-54/ci-check.log`、`ci-check.exit`）。

## 5. 回退方式

删除 `ADR-016`、`evidence/HOST-54.md`、`evidence/HOST-54/`、architecture 新守卫与既有守卫 needle 改动；还原 `AppService::save_hosting_platform_access_and_request`、`process_hosting_remote_ops_request` 原双写逻辑、hosting_remote_ops 测试新增断言、WORK/计划/评审增补；不改既有 schema、r2 协议、历史证据或 `evidence/UI-GUIDE-01/`。

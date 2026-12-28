# HOST-27 过期租约显式 Expired 状态与禁止回拨解冻复活（HOST 2.3 时钟恢复/租约边界收口）

2026-12-27，任务 **HOST-27**（补齐 HOST-26 收口缺口：过期租约不能仅复用 `Frozen` 状态，否则时钟回拨后显式解冻仍可恢复旧写者；新增持久化 `HostingLeaseState::Expired`，过期租约不可解冻，恢复必须走显式迁移/旧主隔离/对账）。基线 `3140687`（工作区含 HOST-19～HOST-26 未提交改动）；本卡改动未提交、未推送。保留 `evidence/UI-GUIDE-01/` 与历史证据不动。

## 1. 发现的问题

HOST-26 把到期 `Held` 租约持久化为 `Frozen`。但 `unfreeze_hosting_lease` 只检查 `Frozen` 与当前时钟 `expires_ms > now`：

- 时钟回拨到原到期时间之前后，对已过期租约执行显式解冻会通过检查并恢复 `Held`，旧写者重新可写；
- 过期租约与普通迁移冻结共用 `Frozen`，无法区分“可回滚冻结”与“已过期不可复活”；
- 与 ADR-006 “时钟回拨不能放宽 revision/代次约束、不能静默复活旧写者”的边界不够严格。

## 2. 红灯与实现

### 红灯

更新 `crates/asend-core/tests/hosting_migration.rs`：

- `expired_held_lease_is_persisted_frozen_and_clock_rollback_cannot_revive_write`：
  - 过期扫描后租约状态期望 `HostingLeaseState::Expired`（revision+1、`EXPIRED` 事件）；
  - 时钟回拨后写入返回 `HOSTING_LEASE_EXPIRED`（而不是只依赖当前时间）；
  - 回拨后 `unfreeze_hosting_lease` 必须返回 `HOSTING_LEASE_EXPIRED` 且租约仍为 `Expired`；
  - 仍可经显式 `stage → activate(old_writer_isolated=true) → reconcile → complete` 迁移到新 generation 并恢复写入。
- `expired_lease_observed_by_write_or_renew_persists_frozen_without_sweep`：写入/续期观测到期后租约期望持久化为 `Expired`，事件仍仅一条 `EXPIRED`。
- 修复前编译失败退出 **101**：缺 `HostingLeaseState::Expired`（`evidence/HOST-27/red-lease-expired-state.log`）。

### 实现

- `crates/asend-kernel/src/hosting.rs`：`HostingLeaseState` 新增 `Expired`（`"EXPIRED"` 序列化/解析），领域校验沿用既有租约校验；`hosting_domain` 状态往返测试补该枚举。
- `crates/asend-core/src/app/hosting.rs`：
  - `persist_expired_lease` 把到期 `Held` 租约持久化为 `Expired`（revision+1、确定性 operation_id、`LeaseChanged(EXPIRED)` 事件）；
  - `authorize_hosting_write`、`renew_hosting_lease`、`freeze_hosting_lease`、`unfreeze_hosting_lease` 对 `Expired` 租约统一返回 `HOSTING_LEASE_EXPIRED`（不受当前时钟回拨影响，也不能解冻）；
  - `stage_hosting_lease` 与 `activate_hosting_lease` 允许前一租约为 `Frozen | Expired`，恢复仍要求显式目标租约、`old_writer_isolated=true` 与 reconciliation；旧 generation/旧 revision 校验与账本不变；
  - `unfreeze` 迁移目标扫描将 `Expired` 视为非活动旧租约；
  - 不改数据库 schema（租约状态为既有 TEXT 列）、协议、CLI/UI 或外部依赖。
- `docs/adr/ADR-006-hosting-grant-boundaries.md` 第 6 条改为“持久化 `Expired` 状态，回拨不得复活或解冻，恢复须显式迁移/旧主隔离/对账”。

## 3. 验证结果

- `cargo test -p asend-core --test hosting_migration --locked --offline`：退出 **0**，**4 passed**（`evidence/HOST-27/green-migration.log`）。
- 定向回归：core migration/revocation/contribution_lifecycle/handover_faults/acceptance/resource_ledger/platform/architecture 与 kernel、store-sqlite 全测通过（`evidence/HOST-27/core-regression.log`）。
- `cargo fmt --all -- --check`：退出 **0**（`evidence/HOST-27/fmt.log`）。
- `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`：退出 **0**（`evidence/HOST-27/clippy.log`）。
- `./scripts/ci-check.sh`：退出 **0**（`evidence/HOST-27/ci-check.log`、`ci-check.exit`）；**112 个测试结果合计 389 passed / 0 failed**；openspec **127 passed**、architecture **29 passed**、feature/依赖裁剪检查通过。
- `openspec validate --all --strict --no-interactive`、`git diff --check`：退出 **0**（`evidence/HOST-27/openspec.log`、`diff-check.log`）。

## 4. 边界状态与 NOT_RUN

- 本次为本地逻辑时钟/持久化状态模型验证，非真实系统时钟回拨、跨机/断电/睡眠恢复演练；真实跨机/异地网络取件、关机三天、成员协传网络分发/分片/多源/带宽调度、外部存储/CDN、附件 25 故障/容量实机演练、真实断电/满盘/弱网/睡眠恢复与平台远程控制面仍 **NOT_RUN**（远程控制面契约仍 `DRAFT_NOT_FROZEN`）。
- HOST 2.3 聚合任务保持未勾选：本地时钟/恢复/状态边界继续收口，真实故障/容量/平台项仍待环境与证据。

## 5. 回退方式

还原：

- `crates/asend-kernel/src/hosting.rs` `HostingLeaseState::Expired` 枚举/字符串映射与 `hosting_domain` 测试补充
- `crates/asend-core/src/app/hosting.rs` `persist_expired_lease` 状态、`Expired` 拒绝分支、stage/activate 允许前租约 `Expired`、unfreeze 目标扫描
- `crates/asend-core/tests/hosting_migration.rs` HOST-27 断言（恢复 HOST-26 的 `Frozen`/冲突预期）
- `docs/adr/ADR-006-hosting-grant-boundaries.md` 第 6 条
- `openspec/changes/m1-hosting-grant/tasks.md`、`implementation-plan.md` 与 `WORK.md` 本轮记录

删除：

- `evidence/HOST-27/`、`evidence/HOST-27.md`

不改数据库 schema，不删除历史记录/用户文件/租约记录，不触碰 `evidence/UI-GUIDE-01/` 与既有 HOST-19～HOST-26 改动。

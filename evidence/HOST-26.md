# HOST-26 过期租约持久化冻结与时钟回拨防静默复活（HOST 2.3 时钟恢复/租约边界）

2026-12-27，任务 **HOST-26**（补齐 HOST 2.3 时钟回拨/恢复边界：已到期租约必须持久化停止写权限，不能只在读取时比较当前时间；时钟回拨不得静默复活旧写者，恢复必须经显式迁移/旧主隔离/对账）。基线 `3140687`（工作区含 HOST-19～HOST-25 未提交改动）；本卡改动未提交、未推送。保留 `evidence/UI-GUIDE-01/` 与历史证据不动。

## 1. 发现的问题

租约到期原先只在 `authorize_hosting_write`/续期/冻结时临时比较 `expires_ms <= now`，不改变持久化状态：

- 到期租约保持 `Held`，一旦时钟回拨到 `expires_ms` 之前，旧写者会静默恢复写权限；
- 过期扫描 `expire_hosting_records` 只处理 grant/assignment/object/contribution，不处理租约，重启后到期租约仍可被回拨时钟“复活”；
- 到期后若无法通过显式流程迁移，Active assignment 可能长期卡在不可写状态。

## 2. 红灯与实现

### 红灯

在 `crates/asend-core/tests/hosting_migration.rs` 新增两项（并给测试时钟加 `rewind`）：

- `expired_held_lease_is_persisted_frozen_and_clock_rollback_cannot_revive_write`：
  - 到期扫描应返回 `expired_leases=1` 并把 `Held` 租约持久化为 `Frozen`（revision+1，写 `EXPIRED` 事件）；重复扫描 0 且不新增事件；
  - 时钟回拨 2s 后旧租约写入仍拒绝（`HOSTING_LEASE_CONFLICT`），不静默复活；
  - 随后可经显式 `stage → activate(old_writer_isolated=true) → reconcile → complete` 迁移到新 generation/revision 并恢复写入。
- `expired_lease_observed_by_write_or_renew_persists_frozen_without_sweep`：
  - 不经过期扫描，写入观测到到期返回 `HOSTING_LEASE_EXPIRED` 即持久化 `Frozen`，时钟回拨后仍不能写；
  - 续期观测到过期的同样持久化 `Frozen` 并只写一条 `EXPIRED` 事件。
- 修复前编译失败退出 **101**：`HostingExpiryOutcome` 缺 `expired_leases`（`evidence/HOST-26/red-lease-expiry.log`）。

### 实现

- `crates/asend-core/src/app/hosting.rs`：
  - `HostingExpiryOutcome` 新增 `expired_leases`；
  - 新增 `persist_expired_lease(lease, actor, now)`：仅对 `Held` 且 `expires_ms <= now` 的租约持久化 `Frozen`、revision+1、确定性操作 ID、写脱敏 `LeaseChanged(EXPIRED)` 事件；
  - `expire_hosting_records` 扫描全部租约并冻结到期 `Held` 租约（幂等，不重复事件）；
  - `authorize_hosting_write`（system actor）、`renew_hosting_lease`、`freeze_hosting_lease`（调用者 actor）在观测到租约到期时先持久化冻结再返回 `HOSTING_LEASE_EXPIRED`；
  - 已冻结且已过期的租约在写入/续期仍返回 `HOSTING_LEASE_EXPIRED`；时钟回拨到到期前时因状态为 `Frozen` 拒绝写入（`HOSTING_LEASE_CONFLICT`），需显式迁移/解冻操作；
  - 不改数据库 schema、协议、CLI/UI 或外部依赖。
- `docs/adr/ADR-006-hosting-grant-boundaries.md` 第 6 条补充到期持久冻结与回拨防复活边界。

## 3. 验证结果

- `cargo test -p asend-core --test hosting_migration --locked --offline`：退出 **0**，**4 passed**（`evidence/HOST-26/green-migration.log`）。
- 定向回归：`hosting_migration`（4）、`hosting_revocation`（4）、`hosting_contribution_lifecycle`（3）、`hosting_handover_faults`（3）、`hosting_acceptance`（4）、`hosting_resource_ledger`（2）、`architecture`（29）全部通过（`evidence/HOST-26/core-regression.log`）。
- `cargo fmt --all -- --check`：退出 **0**（`evidence/HOST-26/fmt.log`）。
- `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`：退出 **0**（`evidence/HOST-26/clippy.log`）。
- `./scripts/ci-check.sh`：退出 **0**（`evidence/HOST-26/ci-check.log`、`ci-check.exit`）；**112 个测试结果合计 389 passed / 0 failed**；openspec **127 passed**、architecture **29 passed**、feature/依赖裁剪检查通过。
- `openspec validate --all --strict --no-interactive`、`git diff --check`：退出 **0**（`evidence/HOST-26/openspec.log`、`diff-check.log`）。

## 4. 边界状态与 NOT_RUN

- 本次为本地逻辑时钟/持久化状态模型验证，非真实系统时钟回拨、跨机/断电/睡眠恢复演练；真实跨机/异地网络取件、关机三天、成员协传网络分发/分片/多源/带宽调度、外部存储/CDN、附件 25 故障/容量实机演练、真实断电/满盘/弱网/睡眠恢复与平台远程控制面仍 **NOT_RUN**（远程控制面契约仍 `DRAFT_NOT_FROZEN`）。
- HOST 2.3 聚合任务保持未勾选：本地时钟/恢复/状态边界继续收口，真实故障/容量/平台项仍待环境与证据。

## 5. 回退方式

还原：

- `crates/asend-core/src/app/hosting.rs` `expired_leases` 字段、`persist_expired_lease`、到期扫描与写入/续期/冻结观测分支
- `crates/asend-core/tests/hosting_migration.rs` 两项新增测试与 `rewind`
- `docs/adr/ADR-006-hosting-grant-boundaries.md` 第 6 条补充
- `openspec/changes/m1-hosting-grant/tasks.md`、`implementation-plan.md` 与 `WORK.md` 本轮记录

删除：

- `evidence/HOST-26/`、`evidence/HOST-26.md`

不改数据库 schema，不删除历史记录/用户文件/租约记录，不触碰 `evidence/UI-GUIDE-01/` 与既有 HOST-19～HOST-25 改动。

# HOST-05 托管撤销、过期、清理与脱敏审计

2026-12-26，任务 **HOST-05**（按 `openspec/changes/m1-hosting-grant/implementation-plan.md` 顺序；承接 HOST-04）。基线 `ca4f7b8`；分支 `main`；保留原有未跟踪 `evidence/UI-GUIDE-01/` 不动。本轮有 core/desktop/测试/架构守卫改动；未提交、未推送。

## 1. 目标与边界

实现撤销、过期、清理与审计：

1. 撤销立即停止签发新许可与新增提交：设备/群委派撤销级联撤销子运行许可、受影响分配并冻结当前 Held 租约；运行许可/分配也可显式撤销；写权限每次重新核验三层授权链；不自动改用其他来源或创建替代分配。
2. 过期扫描：按时间标记过期授权、父级过期运行许可、分配保留/授权链过期、对象保留到期；冻结分配租约并阻止新工作。
3. 清理：只允许已撤销/过期分配；停止其托管对象并移除受控副本元数据，但明确 `complete=false`、`user_local_copies_removed=false` 与未完成义务，不虚假声称完全删除用户本地/其他设备副本；重放幂等；不改变其他分配或创建新源。
4. 脱敏审计：记录固定结果码事件，仅包含公开主体/目标 ID/修订/租户/时间，不含操作号、存储引用/路径、正文、密钥或剪贴板；查询限制 1..=200。
5. 健康投影：Revoked/Expired/Blocked/Preparing/Degraded 分配在取件检查给出独立原因，不显示健康。

未实现 HOST-06+ 内容副本/发布/取件、桌面/CLI 撤销清理操作入口与 UI 向导、平台运营/租户真实部署/远程控制面。

## 2. 红灯（先写失败测试）

新增 `crates/asend-core/tests/hosting_revocation.rs`，真实 `DataDir`/`hosting.sqlite`/`AppService` 全链路 4 项行为测试。实现前运行 `cargo test -p asend-core --test hosting_revocation --locked --offline` 退出 **101**，缺 `HostingGrantRevokeRequest`/`HostingAssignmentRevokeRequest`/`HostingCleanupRequest` 与 `revoke_hosting_grant`/`expire_hosting_records`/`cleanup_hosting_assignment`/`hosting_events` 方法，日志 `evidence/HOST-05/red-core-revocation.log`。

## 3. 实现内容

- **撤销与级联**（`crates/asend-core/src/app/hosting.rs`）：
  - 新增 `HostingGrantRevokeRequest`、`HostingAssignmentRevokeRequest`、`HostingCleanupRequest`、`HostingExpiryOutcome`、`HostingCleanupOutcome` 并在 `app/mod.rs` 导出。
  - `revoke_hosting_grant`：校验设备许可 issuer 或群活跃操作者、`expected_revision` 与同 `operation_id` 幂等；写 `Revoked` 并记录 `GrantUpdated/REVOKED`；级联撤销子 `runtime_permit`（`PARENT_REVOKED`）及受影响 assignment（`Revoked`、冻结当前 Held lease、记录 `AssignmentUpdated/REVOKED` 与 `LeaseChanged/FROZEN`）；不创建替代许可/分配/租约。
  - `revoke_hosting_assignment`：群活跃操作者/espec revision/幂等；标记分配 `Revoked`、冻结当前 Held 租约并记录事件。
  - `authorize_hosting_write`：优先返回 `HOSTING_ASSIGNMENT_REVOKED`/`HOSTING_ASSIGNMENT_EXPIRED`/`HOSTING_ASSIGNMENT_BLOCKED`；每次写前重新核验 `device_allow` + `group_delegation` + `runtime_permit` 有效链（状态、范围、期限），撤销/过期后拒绝新增提交。
- **过期扫描**：
  - `expire_hosting_records`：按 `now_ms` 标记到期授权 `Expired`、父级过期的运行许可 `Expired`（`PARENT_EXPIRED`）、分配保留期/授权链过期 `Expired`（并冻结租约）、对象保留到期 `Expired`；确定性操作 ID 幂等，重复扫描返回零变更且不追加事件。
- **清理与诚实声明**：
  - `cleanup_hosting_assignment`：仅允许 `Revoked`/`Expired` 分配，否则 `HOSTING_CLEANUP_BLOCKED`；将其对象停止为 `Revoked` 或 `Expired`，受控副本记录标为 `Removed`（清除 `verified_at`）并记录 `ObjectUpdated`/`ReplicaRecorded`/`CleanupRecorded CLEANUP_PARTIAL`；返回 `complete=false`、`user_local_copies_removed=false` 及 `remaining_obligations=["USER_LOCAL_COPIES_NOT_VERIFIED","CONTROLLED_STORAGE_ERASURE_NOT_EXECUTED"]`；重放返回稳定计数且不重复事件；不碰其他分配、不创建新源。
- **脱敏审计**：
  - `hosting_events(limit)` 校验 1..=200 并查询 `hosting_events`；事件仅含 actor/service subject 可选、目标种类/ID、固定大写结果码、revision、tenant、at_ms；不接收自由文本消息/路径/操作号，不记录正文、密钥、口令、剪贴板或完整路径。
- **健康投影与启动**：
  - `hosting_retrieval_check` 对 `Revoked`/`Expired`/`Blocked`/`Preparing`/`Degraded` 分配给出 `HOSTING_ASSIGNMENT_*` 原因，不显示健康/可取件。
  - 桌面 `server.rs` 在 `recover_operations()`、`recover_hosting_state()` 后执行 `expire_hosting_records()`，失败拒绝启动。
- **架构守卫**：`architecture.rs` 增加 HOST-05 方法、错误码/义务码断言。

## 4. 验证结果

- `cargo fmt --all -- --check`：退出 **0**。
- `cargo test -p asend-core --test hosting_revocation --locked --offline`：退出 **0**，**4 passed**（`evidence/HOST-05/core-revocation.log`）：
  - 设备许可撤销停新许可/新分配/已有提交，级联撤销运行许可/分配/冻结租约，不换源且同操作重放幂等；
  - 过期扫描标记授权/分配/对象 Expired 与冻结租约，停写/停新许可，重复扫描零变更；
  - 分配撤销、清理过早期拒绝、越权拒绝、诚实部分完成声明、重放幂等、事件脱敏与查询上限；
  - 群委派撤销、runtime permit 直接撤销级联、审计事件与设备 issuer 越权拒绝。
- HOST-02/03/04 回归：
  - `hosting_grants`（core）1 passed、`hosting_migration` 2 passed、`hosting_capacity_health` 4 passed；
  - `hosting_grants`（desktop）1 passed、`hosting_health`（desktop）1 passed。
- `cargo test -p asend-core --test architecture --locked --offline`：退出 **0**，**24 passed**（`evidence/HOST-05/architecture.log`）。
- `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`：退出 **0**（`evidence/HOST-05/clippy.log`）。
- `./scripts/ci-check.sh`：退出 **0**；**89 个测试结果合计 332 passed、0 failed**；`openspec validate --all --strict` **127 passed**（`evidence/HOST-05/ci-check.log`、`ci-check.exit`）。
- `git diff --check`：退出 **0**。

## 5. 未测项（NOT_RUN）

- HOST-06+：内容副本/发布/取件、桌面/CLI 撤销清理动作入口与 UI 向导、平台租户运营/真实部署/远程控制面均未实现。
- 清理仅更新 `hosting.sqlite` 受控副本元数据，未删除真实磁盘内容，也未验证/声称删除用户本地或其他设备副本（`complete=false`、`user_local_copies_removed=false`）。
- 后台持续定时过期扫描未单独调度（当前由桌面启动与 `AppService::expire_hosting_records` 调用触发）。
- 撤销/清理中途真实断电、跨机撤销传播、真实满盘/弱网/Windows/macOS/移动/Tauri/时钟回拨/休眠唤醒仍 `NOT_RUN`。

## 6. 回退方式

删除：
- `crates/asend-core/tests/hosting_revocation.rs`
- `evidence/HOST-05/`、`evidence/HOST-05.md`

还原：
- `crates/asend-core/src/app/{hosting.rs,mod.rs}` HOST-05 撤销/过期/清理/审计增补
- `crates/asend-desktop/src/server.rs` 启动过期扫描
- `crates/asend-core/tests/architecture.rs` 守卫
- `openspec/changes/m1-hosting-grant/{tasks.md,implementation-plan.md}` 与 `WORK.md` 本轮记录

无既有 `messages.db`/`files.sqlite` schema 迁移；不触碰既有消息/文件库与 `evidence/UI-GUIDE-01/`。

## 7. 下一步

按计划执行 **HOST-06**：先写失败测试，实现最小托管内容副本 `PREPARING → HOSTED → PUBLISHED`、摘要/保留期/过期撤销拒绝、源离线取件与独立 `SAVED` 提交屏障；不实现 HOST-07+ UI/平台运营。本轮单卡停止，不自动提交、不推送。

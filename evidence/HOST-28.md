# HOST-28 平台远程控制写/租约回收/强制接管本地显式拒绝与审计（HOST 2.3 / 平台边界收口）

2026-12-27，任务 **HOST-28**（在不冻结远程控制 wire、不实现远程写操作的前提下，补齐“远程写/租约回收/强制接管当前未实现并保持拒绝”的可执行本地边界与拒绝审计）。基线 `3140687`（工作区含 HOST-19～HOST-27 未提交改动）；本卡改动未提交、未推送。保留 `evidence/UI-GUIDE-01/` 与历史证据不动。

## 1. 发现的问题

平台远程控制契约保持 `DRAFT_NOT_FROZEN`，快照已声明 `remote_control_enabled=false`、`force_takeover_enabled=false`，但此前没有本地可调用的显式拒绝入口：

- 平台服务主体尝试远程写/租约回收/强制接管时缺少统一、可审计的拒绝结果码；
- 拒绝尝试不会写入租户隔离审计事件，无法观察“有人尝试但被契约未冻结拒绝”；
- 现有本地 `activate_hosting_lease` 对平台服务主体拒绝已有测试，但缺少针对三类平台控制动作的统一本地边界。

## 2. 红灯与实现

### 红灯

在 `crates/asend-core/tests/hosting_platform_ops.rs` 新增：

- `platform_control_write_recovery_and_force_takeover_are_explicitly_refused_and_audited`：
  - 真实平台租户链（节点/双层授权/许可/Active 分配/Held 租约/Published 对象）下，平台服务主体依次请求 `LeaseRecovery`、`ForceTakeover`、`RemoteWrite`；
  - 期望均返回 `HOSTING_PLATFORM_CONTROL_NOT_FROZEN`；
  - 每次拒绝写入 `PlatformAccess` 租户审计事件，结果码分别为 `PLATFORM_LEASE_RECOVERY_REFUSED` / `PLATFORM_FORCE_TAKEOVER_REFUSED` / `PLATFORM_REMOTE_WRITE_REFUSED`，actor/service_subject/tenant 正确；
  - 分配与租约状态/revision 不变；快照 `remote_control_contract=NOT_FROZEN`、`remote_control_enabled=false`、`force_takeover_enabled=false`、`content_bytes_accessible=false`、`bypasses_user_grants=false`；
  - 其他服务主体请求返回 `HOSTING_PLATFORM_OPERATOR_UNAUTHORIZED`，错租户返回 `HOSTING_TENANT_MISMATCH`，平台禁用返回 `HOSTING_PLATFORM_DISABLED`，且不写拒绝审计。
- 修复前编译失败退出 **101**：缺 `HostingPlatformControlAction` / `HostingPlatformControlRequest` / `request_platform_control`（`evidence/HOST-28/red-platform-control.log`）。

### 实现

- `crates/asend-core/src/app/hosting.rs`：
  - 新增 `HostingPlatformControlAction`（`LeaseRecovery`/`ForceTakeover`/`RemoteWrite`）与 `HostingPlatformControlRequest`；
  - 新增 `AppService::request_platform_control`：校验 caller/operation_id/非零目标 ID，复用 `authorize_platform_operator` 做平台启用、租户匹配、独立服务主体校验；通过后只追加 `HostingEventKind::PlatformAccess` 拒绝审计事件（target 为平台租户、result_code 为动作拒绝码）并返回 `HOSTING_PLATFORM_CONTROL_NOT_FROZEN`；不修改分配、租约、对象或任何存储状态，不触发远程写入/接管/回收；
  - 不改数据库 schema、原生协议、CLI/UI 或外部依赖。
- `crates/asend-core/src/app/mod.rs` 导出新增类型。
- `crates/asend-core/tests/architecture.rs` 守卫补充平台控制拒绝方法/类型/错误码/结果码（保持 29 项）。
- `docs/adr/ADR-007-hosting-remote-control.md` 补充 HOST-28 本地显式拒绝与审计说明，远程 wire 仍 `DRAFT_NOT_FROZEN`。

## 3. 验证结果

- `cargo test -p asend-core --test hosting_platform_ops --locked --offline`：退出 **0**，**3 passed**（`evidence/HOST-28/green-platform-control.log`）。
- 定向回归：`hosting_platform_ops`（3）、`architecture`（29）、`hosting_platform`（3）、`hosting_platform_workspace`（1）全部通过（`evidence/HOST-28/core-regression.log`）。
- `cargo fmt --all -- --check`：退出 **0**（`evidence/HOST-28/fmt.log`）。
- `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`：退出 **0**（`evidence/HOST-28/clippy.log`）。
- `./scripts/ci-check.sh`：退出 **0**（`evidence/HOST-28/ci-check.log`、`ci-check.exit`）；**112 个测试结果合计 390 passed / 0 failed**；openspec **127 passed**、architecture **29 passed**、feature/依赖裁剪检查通过。
- `openspec validate --all --strict --no-interactive`、`git diff --check`：退出 **0**（`evidence/HOST-28/openspec.log`、`diff-check.log`）。

## 4. 边界状态与 NOT_RUN

- 本卡只实现本地显式拒绝与拒绝审计，**不实现**远程平台控制面 wire、mTLS 控制通道、真实远程写操作、租约回收或强制接管；独立审批/审计的远程契约仍 `DRAFT_NOT_FROZEN`，相关真实远程平台节点/公网入口/独立实现保持 `NOT_RUN`。
- 本地拒绝不改变用户 grant/租约/对象；平台服务主体仍不能调用群主/设备所有者本地动作。
- 真实双机/异地网络取件、关机三天、成员协传网络分发/分片/多源/带宽调度、外部存储/CDN、附件 25 故障/容量实机演练与真实断电/满盘/弱网/睡眠恢复仍 **NOT_RUN**。
- HOST 2.3 聚合任务保持未勾选：本地边界继续收口，真实故障/容量/平台项仍待环境与证据。

## 5. 回退方式

还原：

- `crates/asend-core/src/app/hosting.rs` 新增 `HostingPlatformControlAction`/`HostingPlatformControlRequest`/`request_platform_control`
- `crates/asend-core/src/app/mod.rs` 导出
- `crates/asend-core/tests/hosting_platform_ops.rs` 新增测试与导入、`crates/asend-core/tests/architecture.rs` 守卫补充
- `docs/adr/ADR-007-hosting-remote-control.md` HOST-28 说明
- `openspec/changes/m1-hosting-grant/tasks.md`、`implementation-plan.md` 与 `WORK.md` 本轮记录

删除：

- `evidence/HOST-28/`、`evidence/HOST-28.md`

不改数据库 schema，不删除历史记录/用户文件/事件，不触碰 `evidence/UI-GUIDE-01/` 与既有 HOST-19～HOST-27 改动。

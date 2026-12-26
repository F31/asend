# HOST-11 交接失败显式解冻与状态未知恢复

2026-12-26，任务 **HOST-11**（HOST-10 证据收口后的本地补齐卡；补齐 ND12/ND14 本地持久化语义）。基线 `ca4f7b8`；分支 `main`；保留原有未跟踪 `evidence/UI-GUIDE-01/` 不动。本轮有 core 解冻状态机/测试/架构守卫改动；未提交、未推送。

## 1. 目标与边界

按 ADR-006 / D02 P43 补齐交接失败本地语义：

1. **ND12**：冻结后目标校验失败且已证实目标未激活时，原权威可显式解冻；激活登记后禁止从旧快照回切/双边解冻。
2. **ND14**：切换登记响应丢失导致新目标已激活但 assignment 未切换时，旧主解冻必须拒绝；由恢复流程权威查询并切到已登记目标，禁止双边可写。
3. 解冻/取消目标均有脱敏事件与 revision 约束；过期冻结租约不能复活。
4. 仍不覆盖真实网络响应丢失、跨机迁移、真实旧主独立进程重启（保持 `NOT_RUN`）。

## 2. 红灯与实现

### 红灯

- 新增 `crates/asend-core/tests/hosting_handover_faults.rs`（3 项：ND12 显式解冻/取消 staged/已激活拒绝/过期拒绝/幂等、ND14 部分激活禁止双边解冻+权威恢复）。
- 实现前退出 **101**（缺 `HostingLeaseUnfreezeRequest` 与 `unfreeze_hosting_lease`，`evidence/HOST-11/red-handover-faults.log`）。
- 首次实现后测试自身夹具两处问题（越权角色应使用非群成员、模拟部分激活租约需新 revision/operation_id）修正后通过；无产品测试跳过或伪造。

### 实现

`crates/asend-core/src/app/hosting.rs`：

- 新增 `HostingLeaseUnfreezeRequest { operation_id, caller, lease_id, expected_revision }`。
- 新增 `unfreeze_hosting_lease`：
  - 校验 caller/operation/group operator；
  - 同 operation_id 且旧租约已 Held 且仍为当前租约时幂等返回；
  - 仅 `Active` assignment 的当前 `Frozen` 租约可解冻；
  - revision 变化返回 `HOSTING_VERSION_CONFLICT`；
  - 非冻结/assignment 不匹配返回 `HOSTING_LEASE_CONFLICT`；
  - 租约或 assignment 已过期返回 `HOSTING_LEASE_EXPIRED`，不复活旧租约；
  - 查询该 assignment 租户隔离的全部租约：如果存在 `Activated`/`Reconciling`/`Held` 目标，返回 `HOSTING_LEASE_CONFLICT`，禁止登记后回切/双边解冻；
  - 对未激活 `Staged` 目标先标记 `Blocked`（`blocked_reason=ROLLED_BACK_TARGET_NOT_ACTIVATED`）并记录 `ROLLED_BACK` 事件，再保存旧租约为 `Held`（revision+1）并记录 `UNFROZEN` 事件；先取消目标后解冻，崩溃重试安全；
  - 返回 `HostingLeaseOutcome`。
- `crates/asend-core/src/app/mod.rs` 导出 `HostingLeaseUnfreezeRequest`。
- `crates/asend-core/tests/architecture.rs` 守卫补充 `unfreeze_hosting_lease`、`HostingLeaseUnfreezeRequest`、`ROLLED_BACK_TARGET_NOT_ACTIVATED`、`ROLLED_BACK`、`UNFROZEN`。

## 3. 验证结果

- `cargo fmt --all -- --check`：退出 **0**。
- `cargo test -p asend-core --test hosting_handover_faults --locked --offline`：退出 **0**，**3 passed**（`evidence/HOST-11/core-handover-faults.log`）：
  - ND12 显式解冻：群成员/越权主体拒绝、旧 revision 冲突、未激活直接解冻恢复写入与审计 `UNFROZEN`、幂等重放；存在 Staged 目标时显式解冻先取消目标为 `Blocked`（`ROLLED_BACK_TARGET_NOT_ACTIVATED`）并记 `ROLLED_BACK`，目标不可再激活、旧主恢复写入；过期冻结租约 `HOSTING_LEASE_EXPIRED` 且保持 Frozen；
  - ND12 激活拒绝：隔离激活登记后旧主解冻 `HOSTING_LEASE_CONFLICT`，旧租约保持 Frozen、assignment 指向新租约不回切；
  - ND14 状态未知：模拟新租约 `Activated` 已落库但 assignment 仍指向旧 Frozen 租约（响应丢失部分提交），旧主解冻被拒（无两边可写），`recover_hosting_state` 权威切换到新租约/代次 2；恢复后旧主解冻仍拒、旧代次写入冲突，新租约完成对账后可写。
- 回归：
  - core：`hosting_migration` 2 passed、`hosting_acceptance` 4 passed、`hosting_capacity_health` 4 passed、`hosting_revocation` 4 passed；
  - `architecture` **25 passed**。
- `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`：退出 **0**。
- `./scripts/ci-check.sh`：退出 **0**；**99 个测试结果合计 356 passed、0 failed**；`openspec validate --all --strict` **127 passed**。
- `git diff --check`：退出 **0**。

## 4. ND 状态更新

- ND12：由 `NOT_RUN` 更新为 **PASS（本地持久化模型）**——冻结后未激活目标可显式解冻/取消，已激活登记后禁止回切，过期不复活；真实跨节点目标校验/真实故障未执行。
- ND14：由 `NOT_RUN` 更新为 **PASS（本地持久化模型）**——部分激活响应丢失状态拒绝双边解冻并由权威恢复切到新代次；真实网络响应丢失/跨机权威查询仍 `NOT_RUN`。
- 其余 ND39/ND42/ND45/ND46/ND47 与附件25 实机演练保持 `NOT_RUN`（见 `evidence/HOST-10.md`）。

## 5. 未测项（NOT_RUN）

- 真实网络响应丢失/跨机迁移/真实旧主独立进程重启、跨节点目标校验；
- 真实双机、真实断电/满盘/弱网/Windows/macOS/移动/Tauri/独立实现、附件25 实机故障与万人容量演练；
- ND39 外部存储适配器决策、ND42 真实带宽/资源账本、ND45 跨机源离线取件与真实 SAVED 屏障、ND46/47 files101 完整场景；
- 远程平台控制面仍 `DRAFT_NOT_FROZEN`/`NOT_RUN`。

## 6. 回退方式

删除：

- `crates/asend-core/tests/hosting_handover_faults.rs`
- `evidence/HOST-11/`、`evidence/HOST-11.md`

还原：

- `crates/asend-core/src/app/hosting.rs` 的 `HostingLeaseUnfreezeRequest`/`unfreeze_hosting_lease` 及事件
- `crates/asend-core/src/app/mod.rs` 导出
- `crates/asend-core/tests/architecture.rs` 守卫
- `openspec/changes/m1-hosting-grant/{tasks.md,implementation-plan.md}` 与 `WORK.md` 本轮记录

无既有 `messages.db`/`files.sqlite` schema 迁移，不触碰既有证据/`evidence/UI-GUIDE-01/`。

## 7. 下一步

继续按优先级补齐可在本地验证的残余缺口（ND42 持久化资源账本/带宽约束或 ND39 外部存储适配器决策）；真实双机/故障/容量演练待环境具备后执行并评审 3.1。不自动提交、不推送。

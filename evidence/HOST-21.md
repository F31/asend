# HOST-21 撤销级联崩溃后重试收敛（HOST 2.3 恢复/撤权边界）

2026-12-27，任务 **HOST-21**（补齐 HOST 2.3 恢复/撤权边界：父授权或分配已持久化为 Revoked、但级联尚未完成时，用新 operation id 重试必须继续收敛，不得因“已撤销”提前返回而遗留 Active 子许可/分配/租约/协传）。基线 `3140687`（工作区含 HOST-19/HOST-20 未提交改动）；本卡改动未提交、未推送。保留 `evidence/UI-GUIDE-01/` 与历史证据不动。

## 1. 发现的问题

1. **父授权已撤销但级联未完成**：`revoke_hosting_grant` 在授权状态已是 `Revoked` 且本次 `operation_id` 与记录不同（例如崩溃后用户重试生成了新操作 ID）时直接 `return Ok(grant)`，跳过子运行许可、分配、租约与成员协传的撤销/失效级联；系统会残留 Active 子许可与 Active 分配，且申请人可能继续使用旧许可。
2. **分配已撤销但租约/协传未收口**：`revoke_hosting_assignment` 在分配已是 `Revoked` 时只冻结租约便返回，不执行 `expire_contributions_for_assignment`；若崩溃发生在分配状态落盘后、协传失效前，重试后成员协传保持 `Active`（虽然后续上传 API 可能拒绝，但状态与事件不诚实、与 HOST-18 生命周期不一致）。

两者均违反设计评审 2.3 的“撤权停止新任务/崩溃恢复边界/权限与状态诚实”要求。

## 2. 红灯与实现

### 红灯

新增 `crates/asend-core/tests/hosting_revocation_recovery.rs` 2 项：

- `already_revoked_grant_retry_with_new_operation_still_cascades_children_and_assignment`：真实建链（双层授权、运行许可、Active 分配/租约、Published 对象、Active 协传含 16 字节上传）。通过仓库直接模拟“设备授权已持久化 Revoked，但子许可/分配尚未级联”的崩溃后状态，再用**新 operation id** 调用 `revoke_hosting_grant`。修复前退出 **101**：`permit.state` 仍为 `Active`（断言失败，`evidence/HOST-21/red-revocation-recovery.log`）。
- `already_revoked_assignment_retry_expires_contributions_and_freezes_lease`：模拟“分配已持久化 Revoked，但租约仍 Held、协传仍 Active”的崩溃后状态，再用**新 operation id** 重试 `revoke_hosting_assignment`。修复前退出 **101**：协传状态仍为 `Active`（同一红灯日志）。

### 实现

- `crates/asend-core/src/app/hosting.rs`：
  - `revoke_hosting_grant`：移除“已撤销且 operation_id 不同即提前返回”的分支；即使授权状态已是 `Revoked`，仍继续执行运行许可/分配/租约/协传的幂等收敛级联（已撤销对象不重复写状态/事件；不改父授权 revision/不重复发 `REVOKED` 事件）。
  - `revoke_hosting_assignment`：分配已 `Revoked` 时改走既有 `revoke_assignment_record`，由它统一执行冻结当前 Held 租约与失效该分配下 Active 协传；不改变首次撤销路径。
- 不改任何数据库 schema（`hosting.sqlite` v1、既有 `messages.db`/`files.sqlite` 未动），不改协议/CLI/UI/依赖。

## 3. 验证结果

- `cargo test -p asend-core --test hosting_revocation_recovery --locked --offline`：退出 **0**，**2 passed**（`evidence/HOST-21/green-revocation-recovery.log`）。
- 定向回归：`hosting_revocation`（4）、`hosting_contribution_lifecycle`（2）、`hosting_cleanup_erasure`（2）、`hosting_acceptance`（4）、`hosting_grants`（1）全部通过（`evidence/HOST-21/core-regression.log`）。
- `cargo fmt --all -- --check`：退出 **0**（`evidence/HOST-21/fmt.log`）。
- `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`：退出 **0**（`evidence/HOST-21/clippy.log`）。
- `./scripts/ci-check.sh`：退出 **0**（`evidence/HOST-21/ci-check.log`、`ci-check.exit`）；**111 个测试结果合计 383 passed / 0 failed**；openspec **127 passed**、architecture **29 passed**、feature/依赖裁剪检查通过。
- `openspec validate --all --strict --no-interactive`：退出 **0**，**127 passed**（`evidence/HOST-21/openspec.log`）。
- `git diff --check`：退出 **0**（`evidence/HOST-21/diff-check.log`）。

## 4. 边界状态与 NOT_RUN

- 本次为**本地持久化状态模拟的崩溃后部分完成恢复**：通过直接写入宿主仓库模拟“状态已落盘、级联未完成”，验证新 operation id 重试收敛；不是实际进程 `kill -9`/掉电、磁盘满、EIO 或真实网络中断演练。
- 撤权仍不自动换源、不删除用户本地原件/已保存副本、不声称彻底清理；HOST-17 清理诚实义务与 HOST-18 协传失效语义保持不变。
- 真实跨机/异地网络取件、关机三天、成员协传网络分发/分片/多源/带宽调度、外部存储/CDN、附件 25 故障/容量实机演练、真实断电/ENOSPC/EIO/弱网/睡眠恢复与平台远程控制面仍 **NOT_RUN**（远程控制面契约仍 `DRAFT_NOT_FROZEN`）。
- HOST 2.3 聚合任务保持未勾选：已完成本地负向/撤权/恢复边界收口，但真实故障/容量/平台项仍待环境与证据。

## 5. 回退方式

删除：

- `crates/asend-core/tests/hosting_revocation_recovery.rs`
- `evidence/HOST-21/`、`evidence/HOST-21.md`

还原：

- `crates/asend-core/src/app/hosting.rs` 的 `revoke_hosting_grant` 级联提前返回分支与 `revoke_hosting_assignment` 已撤销分支
- `openspec/changes/m1-hosting-grant/tasks.md`、`implementation-plan.md` 与 `WORK.md` 本轮记录

不改数据库 schema，不删除历史记录/用户文件/证据，不触碰 `evidence/UI-GUIDE-01/` 与既有 HOST-19/HOST-20 改动。

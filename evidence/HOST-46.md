# HOST-46 平台远程控制独立审批模型与拒绝审计边界

2026-12-27，任务 **HOST-46**（按 HOST-38 Phase 7；实现平台远程写/强制接管/租约回收的独立审批纯领域模型、默认拒绝与租户隔离审计边界；不冻结远程控制契约、不实现/不执行远程写、强制接管或租约回收，不修改 r2/X101/既有 schema）。基线 `3140687`（工作区含 HOST-19～HOST-45 未提交改动）；未提交、未推送。

## 1. 目标与边界

- 独立审批模型：新增 `HostingPlatformControlApproval`/`HostingPlatformControlApprovalContext`/`HostingPlatformControlApprovalError` 与 `validate_hosting_platform_control_approval`（kernel 纯领域，无网络/文件/SQLite/依赖）；
- 默认拒绝与独立主体：无审批 `HOSTING_PLATFORM_CONTROL_APPROVAL_REQUIRED`；非法记录 `..._INVALID`；请求方/服务主体自批 `..._SELF_APPROVAL`；租户/操作/动作/assignment/lease/revision/writer generation 不匹配 `..._SCOPE_MISMATCH`；时间非法 `..._TIME_INVALID`；到期 `..._EXPIRED`；
- 旧主隔离：`old_writer_isolated=false` 返回 `HOSTING_TAKEOVER_BLOCKED`，不得以审批存在替代隔离证明；
- 仍不执行远程控制：core 新增 `HostingPlatformControlApprovalRequest`/`request_platform_control_with_approval`，复用平台启用/租户/独立服务主体校验，核验目标 assignment/lease 归属和当前 revision/writer generation；即使完整独立审批通过仍返回 `HOSTING_PLATFORM_CONTROL_NOT_FROZEN`，只写租户隔离 `PlatformAccess` 审计事件，不修改 assignment/lease/object/revision；
- 结果未知权威查询：沿用既有逻辑响应/客户端语义，未知/超时不视为成功；审批通过不代表远程执行成功；
- **诚实边界**：`HOSTING_REMOTE_CONTROL_STATE` 保持 `NOT_FROZEN`；审批记录目前仅本地纯模型与调用方注入，未实现持久化、单次消费/防重放、多主体 quorum、独立审批主体身份证明或真实远程控制 wire/mTLS 控制通道；真实远程写/强制接管/租约回收与外部安全评审仍 `NOT_RUN`。

## 2. 红灯（test-first）

- 新增 `crates/asend-kernel/tests/hosting_platform_approval.rs` 2 项并在 `crates/asend-core/tests/hosting_platform_ops.rs` 追加 1 项（真实平台租户链 + 审计/状态不变断言）；实现前缺 kernel 审批类型/函数及 core 请求类型/方法，编译失败退出 **101**（`evidence/HOST-46/red-kernel-approval.log`、`red-core-approval.log`）。

## 3. 最小实现

- kernel：
  - 新增 `crates/asend-kernel/src/hosting_platform_approval.rs` 并在 `lib.rs` 导出；
  - 校验批准 ID/租户/operation/平台控制动作/assignment/lease/主体/revision/writer generation 非零合法，scope 全字段绑定，独立审批主体不得自批，时间顺序与到期，`old_writer_isolated=true`；
  - 固定错误码与审计结果码（`HOSTING_PLATFORM_CONTROL_APPROVAL_*` / `PLATFORM_CONTROL_APPROVAL_*` / `HOSTING_TAKEOVER_BLOCKED` / `PLATFORM_CONTROL_TAKEOVER_BLOCKED`）；
- core `hosting.rs`：
  - `HostingPlatformControlAction::remote_action()` 映射到 `HostingRemoteAction`；
  - 新增 `HostingPlatformControlApprovalRequest` 与 `request_platform_control_with_approval`：校验 caller/operation/目标，`authorize_platform_operator`，加载 assignment/lease 校验租户/归属与当前 revision/writer generation，调用纯审批模型；拒绝或完整审批通过后均写 `PlatformAccess` 审计事件，后续统一返回 `HOSTING_PLATFORM_CONTROL_NOT_FROZEN` 且不改状态；跨租户/越权/平台禁用保持既有错误且不写审计；
- `app/mod.rs` 导出新类型；
- 文档：新增 `docs/adr/ADR-013-hosting-platform-control-independent-approval.md`（候选模型/决定/验证/影响/NOT_RUN/可逆退出）；`cross-machine-contract-review.md` 追加第 9 节 HOST-46 评审记录与保留风险；
- architecture 新增 `hosting_platform_control_independent_approval_stays_pure_and_not_frozen` 守卫（ADR、纯领域禁基础设施、错误/审计码、core 调用与 NOT_FROZEN、r2 隔离）。

## 4. 测试与验证结果

- `hosting_platform_approval` **2 passed**（`evidence/HOST-46/green-kernel-approval.log`）：缺失/非法/自批/作用域/期限/过期/旧主未隔离拒绝；合法审批覆盖租约回收/强制接管/远程写三类动作；未知响应需权威查询且不可成功；
- kernel 回归（`hosting_platform_approval` 2 + `hosting_remote_contract` 4 + `hosting_storage_decision` 2）全部通过（`evidence/HOST-46/kernel-regression.log`）；
- `hosting_platform_ops` **4 passed**（`evidence/HOST-46/green-core-approval.log`）：新增测试覆盖无审批/自批/作用域/revision/过期/旧主未隔离拒绝与审计、跨租户/越权无审计、完整审批三类动作仍 `HOSTING_PLATFORM_CONTROL_NOT_FROZEN` 且 assignment/lease 状态/revision 不变；既有 HOST-28 拒绝审计测试回归通过；
- core 回归（`hosting_platform_ops` 4 + `hosting_storage_adapter` 1）通过（`evidence/HOST-46/core-regression.log`）；
- architecture **39 passed**（`evidence/HOST-46/architecture.log`）；
- `cargo fmt --all -- --check` 退出 0（`fmt.log`）；`cargo clippy --workspace --all-targets --locked --offline -- -D warnings` 退出 0（`clippy.log`）；`openspec validate --all --strict` 127 passed（`openspec.log`）；`git diff --check` 退出 0（`diff-check.log`）；
- 全量 `./scripts/ci-check.sh`：退出 **0**；122 个 test result 全部 ok，**440 passed / 0 failed**；openspec `Totals: 127 passed, 0 failed`（`evidence/HOST-46/ci-check.log`、`ci-check.exit`）。

## 5. 边界与 NOT_RUN

- 审批记录持久化/单次消费/防重放、多主体 quorum 审批、独立审批主体身份证明、审批与执行原子事务、真实远程写/强制接管/租约回收、远程控制 wire/mTLS 控制通道、独立外部安全审计/渗透测试、真实双机/断电/弱网/容量/回滚演练仍 `NOT_RUN`；
- 远程控制契约仍 `DRAFT_NOT_FROZEN`，`HOSTING_REMOTE_CONTROL_STATE="NOT_FROZEN"` 保持不变；真实跨机 HOSTING ND06～ND47 与附件25仍 `BLOCKED/NOT_RUN`；`tasks.md` 2.2/2.3/2.4/3.1 保持未勾选；整体契约 `PROPOSED_NOT_FROZEN`。

## 6. 回退方式

- 删除 `docs/adr/ADR-013-hosting-platform-control-independent-approval.md`、`evidence/HOST-46.md`、`evidence/HOST-46/`、`crates/asend-kernel/src/hosting_platform_approval.rs`、`crates/asend-kernel/tests/hosting_platform_approval.rs`；
- 还原 kernel `lib.rs` 导出、core `HostingPlatformControlAction::remote_action`/`HostingPlatformControlApprovalRequest`/`request_platform_control_with_approval`/错误映射、`app/mod.rs` 导出、`hosting_platform_ops.rs` 新增测试部分、architecture 新守卫及 `WORK.md`/计划/评审增补；
- 不修改 `messages.db`/`files.sqlite`/`hosting.sqlite` schema、r2 协议、历史证据或 `evidence/UI-GUIDE-01/`。

# ADR-013 平台远程控制独立审批模型与拒绝审计边界（HOST-46）

- 日期：2026-12-27
- 状态：已采纳（HOST-46 本地独立审批模型与拒绝审计边界；远程控制契约仍 `DRAFT_NOT_FROZEN`，不执行远程写/强制接管/租约回收）
- 范围：为未来平台远程写、强制接管、租约回收定义默认拒绝的独立审批记录模型、作用域/期限/旧主隔离校验与租户隔离拒绝审计；不改远程 wire、不修改 `HOSTING_REMOTE_CONTROL_STATE=NOT_FROZEN`、不新增外部依赖或数据库 schema
- 关联：`ADR-007-hosting-remote-control.md`、`ADR-011-hosting-cross-machine-contract-proposal.md`、`docs/contracts/hosting-platform-remote-control-contract.md`、`openspec/changes/m1-hosting-grant/cross-machine-contract-review.md`

## 1. 问题

ADR-007 与远程控制契约草案要求平台远程写、强制接管、租约回收必须有独立审批/审计路径，不能借用群主或设备所有者身份，不能绕过 grant；旧主未隔离时必须 `BLOCKED`，结果未知必须权威查询。HOST-28 已把三类动作在本地显式拒绝并写拒绝审计（`HOSTING_PLATFORM_CONTROL_NOT_FROZEN`），但缺少可执行的独立审批记录模型，无法区分：

- 根本没有提交独立审批；
- 审批记录非法、由请求方自批、作用域/租户/目标/revision/writer generation 不匹配或已过期；
- 已提交完整独立审批且证明旧主隔离，但远程控制契约尚未冻结，仍不得执行。

若只在文档中写“以后需要审批”，容易出现自批、借用运营方身份、审批跨租户复用、过期审批重放或绕过旧主隔离；因此先把独立审批模型与默认拒绝审计边界实现为纯领域规则和本地 gate。

## 2. 候选审批模型

| 候选 | 结论 |
|---|---|
| 平台服务主体自批 | 拒绝：请求方与审批方必须为不同主体；自批返回 `HOSTING_PLATFORM_CONTROL_APPROVAL_SELF_APPROVAL` |
| 借用群主/设备所有者身份或凭据 | 拒绝：继续沿用 ADR-006/007，平台主体不能代理群主/设备所有者动作，本模型不新增借用路径 |
| 单一独立审批主体（本轮本地模型） | 采纳为纯领域前置校验：独立审批主体、绑定租户/动作/operation/assignment/lease/revision/writer generation/期限，且必须声明 `old_writer_isolated=true` |
| 多主体/quorum 审批、审批持久化/单次消费与外部身份证明 | 尚未实现：需独立契约/存储与安全评审，保持 `NOT_RUN` |

## 3. 决定

1. **纯领域独立审批模型**：kernel 新增 `HostingPlatformControlApproval`、`HostingPlatformControlApprovalContext`、`HostingPlatformControlApprovalError` 与 `validate_hosting_platform_control_approval`，无网络、无文件、无 SQLite、无依赖。
2. **默认拒绝与独立主体**：
   - 无审批返回 `HOSTING_PLATFORM_CONTROL_APPROVAL_REQUIRED`；
   - 审批记录缺失/零 ID/非法 operation/非平台控制动作/零 revision 或 writer generation/无效主体返回 `HOSTING_PLATFORM_CONTROL_APPROVAL_INVALID`；
   - `approved_by` 等于 `requested_by` 或调用方服务主体返回 `HOSTING_PLATFORM_CONTROL_APPROVAL_SELF_APPROVAL`。
3. **作用域完整绑定**：审批必须绑定当前租户、操作 ID、动作（租约回收/强制接管/远程写）、目标 assignment/lease、请求服务主体、目标 assignment revision 与 lease writer generation；任一不匹配返回 `HOSTING_PLATFORM_CONTROL_APPROVAL_SCOPE_MISMATCH`。
4. **期限与时钟**：`requested_at_ms` 非零、`approved_at_ms >= requested_at_ms`、`expires_at_ms > approved_at_ms`、当前时间不得早于批准时间，否则 `HOSTING_PLATFORM_CONTROL_APPROVAL_TIME_INVALID`；到期返回 `HOSTING_PLATFORM_CONTROL_APPROVAL_EXPIRED`。
5. **旧主隔离与 `BLOCKED`**：审批未声明 `old_writer_isolated=true` 时返回 `HOSTING_TAKEOVER_BLOCKED`；不得以审批存在替代隔离证据。
6. **仍不执行远程控制**：core 新增 `request_platform_control_with_approval`，复用平台启用/租户/独立服务主体校验，核验目标 assignment/lease 归属与当前 revision/writer generation，调用纯审批模型并写 `PlatformAccess` 租户审计事件。即使审批完整通过，仍返回 `HOSTING_PLATFORM_CONTROL_NOT_FROZEN`，不修改 assignment/lease/object/任何存储状态；无审批、自批、作用域不符、过期、旧主未隔离等拒绝也写对应拒绝审计结果码（跨租户/越权/平台禁用保持既有错误且不写审计）。
7. **结果未知权威查询**：沿用 HOST-39/42 逻辑响应与客户端超时语义，未知结果固定 `HOSTING_RESULT_UNKNOWN` 并要求权威查询；审批通过不代表远程执行成功，不能把超时/未知当成功。
8. **边界保持**：不修改 `HOSTING_REMOTE_CONTROL_STATE="NOT_FROZEN"`、mTLS/`asend-hosting/1`/r2/X101、`hosting.sqlite` schema、CLI/UI 或外部依赖；不实现审批记录持久化、单次消费/防重放表、多主体 quorum 审批或真实远程执行。

## 4. 验证结果

- 先写失败测试：`asend-kernel/tests/hosting_platform_approval.rs` 2 项（缺失/非法/自批/作用域/期限/过期/旧主未隔离拒绝、合法审批覆盖三类动作且不暗示成功、未知响应需权威查询）与 `asend-core/tests/hosting_platform_ops.rs` 新增 1 项（缺失/自批/作用域/revision/过期/旧主未隔离拒绝审计；跨租户/越权无审计；完整审批仍 `HOSTING_PLATFORM_CONTROL_NOT_FROZEN` 且状态/revision 不变）；实现前编译失败退出 101，日志见 `evidence/HOST-46/`。
- 实现后定向测试、回归、architecture 守卫、`cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`./scripts/ci-check.sh`、`openspec validate --all --strict`、`git diff --check` 结果见 `evidence/HOST-46.md`。

## 5. 体积与运行影响

- 只新增少量纯领域结构与校验及一个本地拒绝/审计入口；不新增依赖、线程、网络、数据库表或 schema 迁移；默认远程控制行为仍为拒绝且关闭，体积/运行影响可忽略。
- 真实远程控制上线仍需单独冻结 wire/审批持久化/多主体 quorum/身份与安全评审，并另立实现卡。

## 6. NOT_RUN 与可逆退出

- `NOT_RUN`：真实远程写/强制接管/租约回收、远程控制 wire/监听、审批记录持久化与单次消费/防重放、多主体 quorum 审批、独立审批主体身份证明与安全审计/渗透测试、真实双机/断电/弱网/容量/回滚演练；
- 可逆退出：删除 `ADR-013`、`evidence/HOST-46*`、kernel `hosting_platform_approval.rs`/测试/导出、core `HostingPlatformControlApprovalRequest`/`request_platform_control_with_approval`/映射与测试/architecture 守卫，还原 `WORK.md`/计划/评审记录 HOST-46 增补；不触碰既有 schema、r2 协议、历史证据或 `evidence/UI-GUIDE-01/`。

# HOST-39 Phase 0 跨机托管逻辑契约模型与纯校验

2026-12-27，任务 **HOST-39**（承接 HOST-38 评审结论 `APPROVED_FOR_PHASE0_IMPLEMENTATION`：实现 transport-neutral 逻辑契约模型与纯校验，无网络/无 wire/无 schema 迁移/无 UI）。基线 `3140687`（工作区含 HOST-19～HOST-38 未提交改动）；未提交、未推送。

## 1. 目标与边界

- 只实现 ADR-011 Phase 0 逻辑层：协议版本、渠道/动作、请求/响应逻辑结构、身份/租户/成员绑定/实例代次/revision/writer_generation/期限/结果分类与未知结果校验；
- 不实现远程传输/监听/ALPN/wire codec，不改 `asend-protocol`/r2/`Envelope`/X101，不新增依赖/网络/SQLite/文件系统/UI，不持久化 replay 状态，不修改 schema；
- `HOSTING_REMOTE_CONTROL_STATE` 保持 `NOT_FROZEN`；远程写/强制接管/租约回收在逻辑校验中仍返回 `HOSTING_PLATFORM_CONTROL_NOT_FROZEN`（未证明旧主隔离时 `HOSTING_TAKEOVER_BLOCKED`）；真实跨机 HOSTING ND 仍 `BLOCKED/NOT_RUN`。

## 2. 红灯（test-first）

新增 `crates/asend-kernel/tests/hosting_remote_contract.rs`（4 项），实现前因模块/类型不存在编译失败退出 **101**（`evidence/HOST-39/red-hosting-remote.log`）：

1. `logical_platform_request_validates_and_rejects_bad_boundaries`
2. `logical_member_request_requires_active_binding_generation_and_revision`
3. `logical_deadline_writer_generation_and_takeover_proof_are_enforced`
4. `logical_response_unknown_is_never_success_and_requires_authoritative_query`

## 3. 最小实现

新增 `crates/asend-kernel/src/hosting_remote.rs` 并在 `lib.rs` 导出：

- 常量：`HOSTING_REMOTE_LOGICAL_PROTOCOL_VERSION=1`、`HOSTING_REMOTE_MAX_OPERATION_ID_LEN=128`、`HOSTING_REMOTE_MAX_STATE_LEN=64`、`HOSTING_REMOTE_RESULT_UNKNOWN`；
- 渠道/动作：`HostingRemoteChannel::{PlatformOps,MemberContent}`、`HostingRemoteAction`（平台只读 status/events/export、平台控制 lease recovery/force takeover/remote write、会员 object status/retrieve、contribution enable/upload/stop），动作决定渠道与目标 ID/expected_revision/writer_generation 要求；
- `HostingRemoteRequest` 逻辑字段：版本/渠道/`request_id`/`operation_id`/`request_digest`/`tenant_id`/`service_subject`/`instance_generation`/调用者主体+endpoint/群+epoch/action/目标公开 ID/`expected_revision`/`writer_generation`/`deadline_ms`/`expires_at_ms`/`replay_nonce`/`old_writer_isolated`；
- `HostingRemoteMemberBinding`/`HostingRemoteValidationContext`：Phase 0 由调用方注入提供方本机权威群成员绑定（active/subject/endpoint/group_id/group_epoch）、租户、服务主体、当前实例代次、目标 revision/writer_generation；
- `validate_hosting_remote_request` 纯校验：
  - 版本不等于 1 → `HOSTING_REMOTE_VERSION_UNSUPPORTED`；渠道与动作不匹配、零 ID/摘要/nonce/操作 ID 非法/零目标或零 revision/writer → `INVALID_HOSTING_REQUEST`；
  - 平台动作要求期望租户匹配 `HOSTING_TENANT_MISMATCH`、请求 service_subject 匹配 `HOSTING_PLATFORM_SERVICE_SUBJECT_MISMATCH`、调用者为期望服务主体 `HOSTING_PLATFORM_OPERATOR_UNAUTHORIZED`；
  - 会员动作要求有效 active 群成员绑定（subject/endpoint/group_id/group_epoch 全部匹配）否则 `HOSTING_NOT_AUTHORIZED`；可选租户不匹配 `HOSTING_TENANT_MISMATCH`；
  - `expires_at_ms <= now` → `HOSTING_GRANT_EXPIRED`；`deadline <= now` 或 `deadline > expires` → `HOSTING_REMOTE_DEADLINE_INVALID`；
  - `instance_generation != 当前代次` → `HOSTING_GENERATION_STALE`；`expected_revision != 当前 revision` → `HOSTING_VERSION_CONFLICT`；`writer_generation != 当前 writer` → `HOSTING_LEASE_CONFLICT`；
  - 平台控制动作：租约回收/强制接管未证明 `old_writer_isolated=true` → `HOSTING_TAKEOVER_BLOCKED`；已证明或远程写 → `HOSTING_PLATFORM_CONTROL_NOT_FROZEN`（不实现控制）；
- 结果与响应：
  - `HostingRemoteResultClass::{Success,Rejected,Conflict,Unknown,Unavailable}`；验证错误映射 Rejected/Conflict 固定结果码；`HostingRemoteResponse::unknown` 固定 `HOSTING_RESULT_UNKNOWN` 且 `authoritative_query_required=true`、`is_success()==false`、`requires_authoritative_query()==true`；
  - `validate_hosting_remote_response` 要求未知结果必须带权威查询且不得伪装成功；成功必须带非零 revision/非空 state 且无误导性未知标记；非法版本/元数据/状态拒绝；
- 架构守卫新增 `hosting_remote_logical_contract_stays_pure_and_transport_free`：禁止 `std::net`/`TcpStream`/`TcpListener`/`UdpSocket`/`tokio`/`rustls`/`rusqlite`/`std::fs`/`serde`/`asend-hosting/1` 出现在该模块，断言关键类型/函数/`old_writer_isolated`/`ControlNotFrozen` 存在且 kernel 导出。

## 4. 验证结果

- 红灯：`evidence/HOST-39/red-hosting-remote.log`（退出 101）。
- `cargo test -p asend-kernel --test hosting_remote_contract --locked --offline`：退出 **0**，**4 passed**（`evidence/HOST-39/green-hosting-remote.log`）。
- `cargo test -p asend-core --test architecture --locked --offline`：退出 **0**，**32 passed**（原 31 + 新增 1；`evidence/HOST-39/architecture.log`）。
- `cargo fmt --all -- --check`：退出 0（`fmt.log`）。
- `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`：退出 0（`clippy.log`）。
- `openspec validate --all --strict`：127 passed（`openspec.log`）。
- `git diff --check`：退出 0（`diff-check.log`）。
- 全量 `./scripts/ci-check.sh`：退出 **0**；113 个 test result 全部 ok，**404 passed / 0 failed**；openspec `Totals: 127 passed, 0 failed`（`evidence/HOST-39/ci-check.log`、`ci-check.exit`）。

## 5. 边界与 NOT_RUN

- 本卡只实现 Phase 0 纯逻辑校验；未实现 wire 编码/协议附录（HOST-40）、持久 replay/schema 迁移（HOST-41）、任何网络/监听/传输（HOST-42+）、真实会员取件/协传/外部存储/平台写；
- 真实跨机 HOSTING ND06～ND47、附件25、独立实现/安全评审/断电/弱网/容量/Windows/macOS 跨机证据仍 `BLOCKED/NOT_RUN`；`tasks.md` 2.2/2.3/2.4/3.1 保持未勾选；
- 逻辑校验不代表远程控制/远程写获准；`HOSTING_REMOTE_CONTROL_STATE` 仍 `NOT_FROZEN`。

## 6. 回退方式

- 删除 `crates/asend-kernel/src/hosting_remote.rs`、`crates/asend-kernel/tests/hosting_remote_contract.rs`、`evidence/HOST-39.md`、`evidence/HOST-39/` 与 `WORK.md`/implementation-plan 记录；
- 还原 `crates/asend-kernel/src/lib.rs` 的 `mod hosting_remote;`/`pub use hosting_remote::*;` 与 `crates/asend-core/tests/architecture.rs` 新增守卫（恢复 architecture 31 项）；
- 不改产品运行时/schema/协议/数据库/历史证据或 `evidence/UI-GUIDE-01/`。

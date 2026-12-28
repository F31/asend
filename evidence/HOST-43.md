# HOST-43 会员跨机取件 ND45 与本地真实 SAVED 提交屏障

2026-12-27，任务 **HOST-43**（按 HOST-38 阶段拆分 Phase 4：在 HOST-39/40/41/42 基础上实现会员端跨机从托管源取件、内容流校验与会员本地真实文件提交屏障；不改 r2/X101/既有数据库 schema，不新增外部依赖）。基线 `3140687`（工作区含 HOST-19～HOST-42 未提交改动）；未提交、未推送。

## 1. 目标与边界

- 提供方（托管节点）以本机权威群成员记录（active member subject + endpoint_id + group epoch）与 TLS peer pin 绑定会员身份，不凭昵称/IP/平台代签；复用 `retrieve_hosting_object` 的授权交集/分配 active/保留期/Published/副本校验/带宽账本，撤销/降级/过期等新取件请求拒绝；
- 会员端 mTLS 固定节点 endpoint pin，读取公开元数据 `public_payload`（仅 object/manifest/final_digest/size/state/member_saved=false/FILE_COMMIT_BARRIER_REQUIRED，不含正文/源路径/文件名/storage_ref），随后同连接接收有界内容块/结束帧；
- 客户端逐块校验 blake3 摘要、连续 offset、结束摘要、总字节数与 `compute_final_digest(manifest_id, [blake3(bytes)])`，全部通过后才调用 `AppService::save_hosting_object_remote_local` 经真实本地文件提交屏障（offer→accept→open→write_block→data_end→commit_prepare→publish_rename→commit_finish）落盘并返回 `SAVED`/`saved_evidence`/`FILE_COMMIT_BARRIER_COMPLETED`；
- 本地落盘失败（如目标已存在）返回 `HOSTING_LOCAL_SAVE_FAILED` 且不产生 `saved_evidence`、不输出 SAVED；同 operation 重放返回同 transfer_id 且不覆盖/不重复写；提供方不能推断会员已保存；
- 整对象仍在内存缓冲（受既有 64MiB 对象上限约束），未做流式落盘/断点续传/多源换票/独立内容 ALPN；真实双机 LAN ND45 仍 `NOT_RUN`。

## 2. 红灯（test-first）

- 新增 `crates/asend-core/tests/hosting_remote_member.rs`（3 项）与 CLI 测试 `hosting_member_retrieve_cli.rs`；实现前编译失败退出 **101**（`evidence/HOST-43/red-member.log`）。

## 3. 最小实现

- kernel `crates/asend-kernel/src/hosting_wire.rs`：新增内容流纯 codec：
  - `HostingContentChunk { object_id, offset, digest, data }`、`HostingContentEnd { object_id, final_digest }`、`HostingContentFrame::{Chunk,End}`；
  - `encode_hosting_content_chunk`/`encode_hosting_content_end`/`decode_hosting_content_frame`；4 字节长度前缀 + body kind（1 chunk/2 end），最大内容帧 65597，chunk 1..=65536，严格长度/未知 kind/越界拒绝；不进入 r2 协议 crate；
- core `crates/asend-core/src/hosting_remote_ops.rs`：
  - `HostingMemberServerConfig`、`HostingMemberRetrieved`、`HostingRemoteOpsError::Rejected/Integrity`；
  - `process_hosting_remote_member_request`：以 TLS peer pin + 提供方本机 `load_group` active 成员构造 `HostingRemoteMemberBinding`（subject/endpoint/group/epoch），经 HOST-39 逻辑校验（含 caller endpoint == peer pin）→仅 `MemberRetrieve`→以成员 caller 调真实 `retrieve_hosting_object`（授权/状态/保留/副本/带宽）→返回明确 `member_saved=false`/`FILE_COMMIT_BARRIER_REQUIRED` 公开元数据；
  - `serve_hosting_remote_member`/`handle_member_connection`：mTLS（`pairing_server_config(..., None, revoked, HOSTING_OPS_ALPN)` 校验证书 profile/非撤销，再按群成员 endpoint 绑定）→响应元数据→写 64KiB 内容块帧（offset/blake3）+结束帧；连接失败/拒绝仅写响应不写内容；
  - `retrieve_hosting_member_object`：客户端固定节点 endpoint pin，接收元数据响应并强制检查 `kind/member_saved=false/FILE_COMMIT_BARRIER_REQUIRED`，逐块校验 object/offset/digest/长度，结束帧与最终 digest/大小复算一致才返回 `HostingMemberRetrieved`；任何超时/断连/摘要错误返回错误不产生字节提交；
- core `crates/asend-core/src/app/hosting.rs`：新增 `HostingRemoteLocalSaveRequest` 与 `save_hosting_object_remote_local`（`#[cfg(feature="transfer")]`）：
  - 校验 caller 与本地 identity、安全文件名、object/manifest/digest/endpoint 非零、字节长度与 hosted final_digest 匹配；
  - 以确定性 `hosting-remote-save:{operation_id}` 生成 transfer_id 与本地 manifest（用户选择文件名），复用 `sanitized_transfers`/manifest 冲突检测与 `save_local_object` 真实本地 SAVED 屏障；重放返回原 SAVED evidence；本地失败映射 `HOSTING_LOCAL_SAVE_FAILED` 不伪造 SAVED；
- CLI `crates/asend-cli/src/hosting_remote_cli.rs`：
  - `hosting-member-serve --data-dir --listen --instance-generation`：托管节点成员取件 mTLS 服务，ready 打印 endpoint/instance；
  - `hosting-member-retrieve --data-dir --addr --domain/--peer --group-id --group-epoch --tenant --node-endpoint --instance-generation --object-id --file-name [--operation-id/--replay-nonce/--deadline-ms/--expires-at-ms/--timeout-ms]`：mTLS 取件+本地提交屏障，仅保存成功输出 `state=SAVED member_saved=true saved_evidence=true saved_barrier=FILE_COMMIT_BARRIER_COMPLETED`，失败不输出 SAVED；本地 `hosting_cli.rs` 保持无网络；
- architecture 新增 `hosting_member_retrieval_content_stream_requires_local_commit_barrier` 守卫（内容块 codec、成员绑定、验证/授权、公开元数据、本地 SAVED 屏障、CLI 分发、r2 协议隔离）。

## 4. 测试与验证结果

- `hosting_remote_member` **3 passed**（`evidence/HOST-43/green-member.log`）：
  - 发布者源文件删除后会员跨机取件成功（150,000 字节多块）、元数据不含正文/路径/文件名/`storage_ref`、客户端复算摘要一致；本地提交屏障 `SAVED`/`member_saved=true`/`saved_evidence=true`/`FILE_COMMIT_BARRIER_COMPLETED` 落盘字节一致；同 operation 重放同 transfer_id 且 SAVED evidence 保留；
  - 错 group epoch / 伪造 endpoint 非成员 / 分配撤销后取件拒绝（`HOSTING_NOT_AUTHORIZED`/`HOSTING_ASSIGNMENT_REVOKED` 等）；本地目标已存在返回 `HOSTING_LOCAL_SAVE_FAILED` 且最终无 saved_evidence、原文件不被覆盖；
  - 提供方 hosted 文件缺失时首次取件拒绝 `HOSTING_CONTENT_MISSING` 并降级，后续新取件拒绝 `HOSTING_OBJECT_DEGRADED`；
- `hosting_member_retrieve_cli` **1 passed**（`evidence/HOST-43/green-member-cli.log`）：真实 CLI 进程 `hosting-member-serve` + `hosting-member-retrieve` 源文件删除后取件并本地 SAVED、重放同 transfer_id、目标已存在失败不输出 SAVED；
- kernel 回归 `hosting_remote_contract` 4 + `hosting_wire_codec` 3 passed（`evidence/HOST-43/kernel-regression.log`）；
- `cargo test -p asend-core --test architecture --locked --offline`：退出 0，**36 passed**（`evidence/HOST-43/architecture.log`）；
- `cargo fmt --all -- --check` 退出 0（`fmt.log`）；`cargo clippy --workspace --all-targets --locked --offline -- -D warnings` 退出 0（`clippy.log`）；`openspec validate --all --strict` 127 passed（`openspec.log`）；`git diff --check` 退出 0（`diff-check.log`）；
- 全量 `./scripts/ci-check.sh`：退出 **0**；119 个 test result 全部 ok，**427 passed / 0 failed**；openspec `Totals: 127 passed, 0 failed`（`evidence/HOST-43/ci-check.log`、`ci-check.exit`）。

## 5. 边界与 NOT_RUN

- 真实双机 LAN ND45 验收、真实断电/弱网/跨实现/独立安全审计仍 `NOT_RUN`；整对象内存缓冲（<=64MiB 上限）、未做流式落盘/断点续传/多源换票/独立内容 ALPN 子协议；未实现成员取件审计事件或幂等 replay 表（重复取件重新计入带宽账本）；真实授权到期时钟推进测试未做（已覆盖撤销/降级拒绝）。
- HOST-44 协传 ND46/47 与真实限速 ND42、HOST-45 外部存储 ND39、HOST-46 平台远程写/接管独立审批仍 `NOT_RUN`；
- 真实跨机 HOSTING ND06～ND47 与附件25仍 `BLOCKED/NOT_RUN`；`tasks.md` 2.2/2.3/2.4/3.1 保持未勾选；远程控制仍 `NOT_FROZEN`，整体契约 `PROPOSED_NOT_FROZEN` / `DRAFT_NOT_FROZEN`。

## 6. 回退方式

- 删除 `crates/asend-core/tests/hosting_remote_member.rs`、`crates/asend-cli/tests/hosting_member_retrieve_cli.rs`、`evidence/HOST-43.md`、`evidence/HOST-43/` 与 `WORK.md`/implementation-plan 记录；
- 还原 kernel `hosting_wire.rs` 内容流 codec、`hosting_remote_ops.rs` 成员服务/客户端/错误变体、AppService `HostingRemoteLocalSaveRequest`/`save_hosting_object_remote_local` 与 app 导出、CLI `hosting-member-serve`/`hosting-member-retrieve` 与 `main.rs` 分发、architecture 新增守卫、评审/wire 文档 HOST-43 增补；
- 不改 r2 协议、既有 `messages.db`/`files.sqlite` schema、历史证据或 `evidence/UI-GUIDE-01/`。

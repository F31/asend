# HOST-42 远程只读平台运营通道（mTLS/专用 ALPN/默认关闭/公开载荷/replay）

2026-12-27，任务 **HOST-42**（按 HOST-38 阶段拆分 Phase 3：基于 HOST-39 逻辑契约、HOST-40 纯 codec、HOST-41 持久 replay/schema v2 实现显式 opt-in 默认关闭的远程只读平台运营通道；不改 r2/X101/既有 `messages.db`/`files.sqlite`，不新增外部依赖）。基线 `3140687`（工作区含 HOST-19～HOST-41 未提交改动）；未提交、未推送。

## 1. 目标与边界

- 新增独立 mTLS 通道：专用 ALPN `asend-hosting/1`、固定平台服务主体 endpoint pin 与节点 endpoint pin、TLS1.3、禁用早数据/恢复票据；不修改 `asend-protocol` r2 帧/ALPN/`Envelope`，不把 X101 当生产能力，不接受 plaintext/loopback token；
- 仅只读平台运营动作 `PlatformStatusRead`/`PlatformEventsRead` 可执行；`PlatformRemoteWrite`/强制接管/租约回收继续 `HOSTING_PLATFORM_CONTROL_NOT_FROZEN`（未证明旧主隔离 `HOSTING_TAKEOVER_BLOCKED`）；平台未开启 `HOSTING_PLATFORM_DISABLED`；任何其他动作 `HOSTING_REMOTE_ACTION_UNSUPPORTED`；
- 请求经 HOST-39 逻辑校验（租户/服务主体/调用者/调用者 endpoint/实例代次/期限）；响应经逻辑校验；结果未知固定 `HOSTING_RESULT_UNKNOWN`+权威查询要求，客户端超时/发送后断连返回 Unknown，绝不伪造成功；
- 使用 HOST-41 持久 replay：同 tenant+operation+身份/摘要/结果幂等重放不重复审计、不返回新快照；异摘要 `OPERATION_CONFLICT`；时钟回拨 `CLOCK_UNTRUSTED`；
- 返回公开 `public_payload` JSON 仅含公开 ID/状态/大小/保留期/上传字节/租约/事件摘要与诚实标志，不含内容正文/源路径/本地文件名/密钥/`storage_ref`；
- 服务端 stop 关闭监听后，本地只读导出/查询仍可用且不修改数据库字节；CLI 本地 `hosting-platform-status/events/export` 保持无网络（远程命令独立到 `hosting_remote_cli.rs`）。

## 2. 契约/评审与红灯（test-first）

- 在 `openspec/changes/m1-hosting-grant/cross-machine-contract-review.md` 追加 HOST-42 安全/边界评审记录（仓库内 AI 角色评审，非外部独立审计），明确通过项与保留风险（速率限制/证书轮换/查询与 replay 非单事务/真实双机待测等保持 `NOT_RUN`）；
- `cross-machine-wire-contract.md` 增加响应可选字段 9 `public_payload`（type 8，u16 长度上限 12000、UTF-8；缺省时既有 golden 向量字节不变）；
- 新增 `crates/asend-core/tests/hosting_remote_ops.rs`（4 项）并先运行红灯：缺少 `hosting_remote_ops` 模块编译失败退出 **101**（`evidence/HOST-42/red-remote-ops.log`）。

## 3. 最小实现

- kernel：`identity.rs` 新增 `HOSTING_OPS_ALPN=b"asend-hosting/1"`；`config.rs` 新增 `DEFAULT_HOSTING_REMOTE_OPS_TIMEOUT=10s`；`hosting_remote.rs` 响应新增 `public_payload: Option<String>` 与长度/控制字符校验；`hosting_wire.rs` 支持响应字段 9 payload（与 string 同编码但上限 12000、UTF-8 校验，严格 canonical 字段序/未知字段拒绝保持）；
- core `crates/asend-core/src/hosting_remote_ops.rs`（`cfg(feature="network")`）：
  - `HostingRemoteOpsServerConfig`（tenant/service_subject/service_endpoint_id/instance generation/event_limit，validate 拒绝零值/非法上限）与 `HostingRemoteOpsClientConfig`（expected node endpoint/timeout）；
  - `process_hosting_remote_ops_request`：逻辑校验→只读动作限制→持久 replay 检查/时钟拒绝/冲突→以 `CallerContext(HeadlessNode, service_subject, service_endpoint)` 记录 `PLATFORM_STATUS_READ`/`PLATFORM_EVENTS_READ` 审计→真实 `hosting_platform_ops_snapshot`/`hosting_platform_events`→构造仅公开 JSON payload→保存 replay record（公开摘要）→返回成功；平台禁用/仓储错误映射 `Unavailable` 固定错误码；
  - `serve_hosting_remote_ops`：显式 listener 参数启动，`accept` 每次 TLS 握手使用 `pairing_server_config(identity, Some(service_endpoint_id), revoked, HOSTING_OPS_ALPN)`，校验 ALPN 与 peer 证书 SPKI pin，读取严格有界帧→解码→处理→校验/编码响应→写回；支持 stop watch 关闭监听；
  - `send_hosting_remote_ops_request`：`pairing_client_config(identity, Some(node_endpoint_id), &[], HOSTING_OPS_ALPN)` 固定节点 pin，校验 ALPN/peer pin，发送严格帧；请求发送成功后超时/IO 断连返回 `HostingRemoteResponse::unknown`（`authoritative_query_required=true`, `is_success=false`）；响应经逻辑校验；
  - AppService 新增 `load_hosting_remote_request`/`save_hosting_remote_request` 透传 HOST-41 端口；
- CLI 新增独立 `crates/asend-cli/src/hosting_remote_cli.rs`（`cfg(feature="messaging")`，`main.rs` 分发）：
  - `hosting-platform-remote-serve --data-dir --listen --service-endpoint --instance-generation --platform-enable/... [--limit]`：缺少显式平台配置退出 2（默认关闭 fail-closed），打印 `remote-serve ready ... content_access=false` 后仅服务只读远程请求；
  - `hosting-platform-remote-status` / `hosting-platform-remote-events --data-dir --addr --domain --peer --tenant --node-endpoint --instance-generation [--operation-id --replay-nonce --deadline-ms --expires-at-ms --timeout-ms]`：默认 operation/摘要由稳定参数派生支持幂等重放，打印公开 result/code/state/revision/payload，非成功退出 1；
  - `hosting_cli.rs` 保持无 `TcpListener`/`TcpStream`，本地只读运营命令不回退到网络；
- 架构守卫新增 `hosting_remote_ops_channel_is_explicit_mtls_and_read_only`：检查 ALPN/超时/模块使用 mTLS pin 与逻辑校验/只读动作/无 r2/无 loopback token/CLI 分发与本地 CLI 无网络。

## 4. 测试与验证结果

- `hosting_remote_ops`（core）**4 passed**（`evidence/HOST-42/green-remote-ops.log`）：
  - 只读 status/events 返回公开 payload（含 object_id/tenant，不含 secret/源路径/文件名/`storage_ref`），审计各写一次；同操作重放不重复审计且不返回新快照；异摘要 `OPERATION_CONFLICT`；
  - 错租户 `HOSTING_TENANT_MISMATCH`、错服务主体 `HOSTING_PLATFORM_SERVICE_SUBJECT_MISMATCH`、错调用者 `HOSTING_PLATFORM_OPERATOR_UNAUTHORIZED`、平台远程写 `HOSTING_PLATFORM_CONTROL_NOT_FROZEN`、未知客户端 mTLS 拒绝（或发送后 Unknown 不成功）、plaintext/loopback HTTP 不返回应用响应；
  - 客户端超时返回 `HOSTING_RESULT_UNKNOWN`、`authoritative_query_required=true`、`is_success=false`、需权威查询；
  - 平台禁用返回 `HOSTING_PLATFORM_DISABLED` 不成功；非法 server config 拒绝。
- `hosting_remote_ops_cli` **1 passed**（`evidence/HOST-42/green-remote-ops-cli.log`）：真实 CLI 子进程启动 mTLS server、客户端 status/events/replay/错租户拒绝，payload 无 secret/storage_ref；禁用 serve 退出 2；停止 server 后 `hosting-platform-export` 只读成功且 `hosting.sqlite` 字节不变。
- kernel 回归 `hosting_remote_contract` 4 + `hosting_wire_codec` 3 passed（`evidence/HOST-42/kernel-regression.log`）；wire 字段 9 缺省时 golden 向量不变。
- `cargo test -p asend-core --test architecture --locked --offline`：退出 0，**35 passed**（原 34 + 新增 1；`evidence/HOST-42/architecture.log`）。
- `cargo fmt --all -- --check` 退出 0（`fmt.log`）；`cargo clippy --workspace --all-targets --locked --offline -- -D warnings` 退出 0（`clippy.log`）；`openspec validate --all --strict` 127 passed（`openspec.log`）；`git diff --check` 退出 0（`diff-check.log`）。
- 全量 `./scripts/ci-check.sh`：退出 **0**；117 个 test result 全部 ok，**421 passed / 0 failed**；openspec `Totals: 127 passed, 0 failed`（`evidence/HOST-42/ci-check.log`、`ci-check.exit`）。

## 5. 边界与 NOT_RUN

- **真实双机 LAN 平台只读验收**、独立实现负向样本、外部独立安全审计/渗透、per-IP/连接级速率限制、证书轮换/撤销演练仍 `NOT_RUN`；
- 查询动作与 replay 记录保存不是单事务，崩溃窗口可能重复审计（后续 HOST-46/审计原子化处理）；重放不返回新快照（需新 operation id 查询新鲜状态）；
- 会员跨机取件 ND45（HOST-43）、协传 ND46/47 与真实限速 ND42（HOST-44）、外部存储 ND39（HOST-45）、平台远程写/强制接管/租约回收独立审批（HOST-46）仍 `NOT_RUN`；
- 真实跨机 HOSTING ND06～ND47 与附件25仍 `BLOCKED/NOT_RUN`；`tasks.md` 2.2/2.3/2.4/3.1 保持未勾选；远程控制仍 `NOT_FROZEN`，整体契约 `PROPOSED_NOT_FROZEN` / `DRAFT_NOT_FROZEN`。

## 6. 回退方式

- 删除 `crates/asend-core/src/hosting_remote_ops.rs`、`crates/asend-core/tests/hosting_remote_ops.rs`、`crates/asend-cli/src/hosting_remote_cli.rs`、`crates/asend-cli/tests/hosting_remote_ops_cli.rs`、`evidence/HOST-42.md`、`evidence/HOST-42/` 与 `WORK.md`/implementation-plan 记录；
- 还原 `hosting_remote.rs`/`hosting_wire.rs` 的 `public_payload` 字段 9 与测试构造、kernel `HOSTING_OPS_ALPN`/`DEFAULT_HOSTING_REMOTE_OPS_TIMEOUT`、core lib 模块导出与 AppService replay 透传方法、`main.rs` 模块/分发、architecture 新增守卫与评审/wire 文档 HOST-42 增补、wire 文档字段 9；
- 不改 r2 协议、`messages.db`/`files.sqlite`、历史证据或 `evidence/UI-GUIDE-01/`。

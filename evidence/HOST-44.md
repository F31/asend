# HOST-44 成员协传网络 ND46/ND47 与真实带宽窗口限速 ND42

2026-12-27，任务 **HOST-44**（按 HOST-38 阶段拆分 Phase 5：实现成员经 mTLS 的协传控制/字节计数网络路径、显式同意、停用与新上传失效、持久带宽窗口真实限速；不改 r2/X101/既有数据库 schema，不新增外部依赖）。基线 `3140687`（工作区含 HOST-19～HOST-43 未提交改动）；未提交、未推送。

## 1. 目标与边界

- 成员通过 mTLS 向提供方发送 `ContributionEnable/Upload/Stop` 逻辑请求，复用群成员 endpoint pin + active member/group epoch 绑定与逻辑校验；平台服务主体仍禁止；
- ND46：`device_owner_consent` 显式 true 才可 enable；false/缺失返回 `HOSTING_CONTRIBUTION_CONSENT_REQUIRED` 且不创建协传/上传记录；成员取件本身不自动开启协传；
- ND47：Stop 带 `expected_revision`；停用后新 upload 返回 `HOSTING_CONTRIBUTION_STOPPED`；成员个人本地原件不被删除；保留 STOPPED/uploaded_bytes/事件；
- ND42：成员上传前按有效授权链与 `contribution.max_bandwidth_bps` 取较小值写入既有持久 `GrantBandwidth` 1 秒窗口账本；窗口耗尽返回 `HOSTING_BANDWIDTH_LIMIT_EXCEEDED` 且不增加 uploaded_bytes/不自动扩容；窗口推进后恢复；
- 响应 public payload 仅贡献公开摘要（ID/状态/字节/带宽/期限/修订/成员主体），不含正文/路径/文件名/storage_ref；
- **诚实边界**：当前协传网络实现为 mTLS 控制/字节计数请求（enable/upload accounting/stop），未实现实际贡献字节内容流上传、提供方去重存储、多源分发/清除义务；真实双机 LAN ND46/47 与安全审计仍 `NOT_RUN`。

## 2. 红灯（test-first）

- 在 `crates/asend-core/tests/hosting_remote_member.rs` 新增 `member_contribution_network_consent_bandwidth_stop_and_original_preserved` 并先运行：缺少 `send_hosting_remote_member_request`、`HostingRemoteResultClass` 导入/字段等编译失败退出 **101**（`evidence/HOST-44/red-contribution.log`）。

## 3. 最小实现

- kernel：
  - `hosting_remote.rs` 请求逻辑字段新增可选 `device_owner_consent: Option<bool>`、`byte_count: Option<u64>`、`max_bandwidth_bps: Option<u64>`；校验拒绝零 byte_count/max_bandwidth，`ContributionEnable` 必填 max_bandwidth，`ContributionUpload` 必填 byte_count；
  - `hosting_wire.rs` 请求字段 24 bool/25 u64/26 u64 编解码（字段缺省时既有 golden 向量不变）；wire 契约文档增补字段表与 HOST-44 说明；
- core `hosting_remote_ops.rs`：
  - `process_hosting_remote_contribution_request`：复用成员 TLS pin + 群成员绑定与逻辑校验；仅处理 enable/upload/stop；enable 要求显式 consent true（否则 `HOSTING_CONTRIBUTION_CONSENT_REQUIRED`），调用既有 `enable_hosting_contribution`（授权交集/期限/带宽上限）；upload 调用 `record_hosting_contribution_upload`（实际计入窗口账本）；stop 调用 `stop_hosting_contribution`（expected_revision/停用）；返回公开 JSON 摘要；
  - `handle_member_connection` 按 action 分派 control 或 retrieve；`write_member_response` 复用校验/编码/写回；
  - `send_hosting_remote_member_request` 客户端 mTLS 固定节点 pin、发送请求、校验响应；发送后超时/断连返回 `HOSTING_RESULT_UNKNOWN`；
- core `app/hosting.rs`：
  - `charge_hosting_bandwidth` 增加可选 `max_bps_cap` 参数（取 grant 上限与协传 max 的较小值），`record_hosting_contribution_upload` 在成功后更新字节前调用，窗口耗尽 `HOSTING_BANDWIDTH_LIMIT_EXCEEDED` 且不写 uploaded_bytes；
- CLI `hosting_remote_cli.rs`：
  - 新增 `hosting-member-contribute-enable/upload/stop`（`messaging` feature 可用，不依赖 transfer；通过真实 mTLS 调用并打印 result/code/state/revision/payload，非成功退出 1）；
  - `hosting-member-serve` 同时服务取件与控制请求；本地 `hosting_cli.rs` 保持无网络；
- architecture 新增 `hosting_member_contribution_network_enforces_consent_bandwidth_and_stop` 守卫（逻辑字段/wire 字段/传输处理/应用限速/CLI 分发/r2 隔离）；评审记录追加 HOST-44 安全边界与保留风险。

## 4. 测试与验证结果

- `hosting_remote_member` **4 passed**（`evidence/HOST-44/green-contribution.log`）：
  - 无同意 enable 拒绝 `HOSTING_CONTRIBUTION_CONSENT_REQUIRED` 且无协传记录；
  - 同意 enable ACTIVE/revision 1；600 字节上传成功 uploaded_bytes=600/revision 2；立即第二次 5000 字节因 8000 bps 窗口（1000 字节/秒）拒绝 `HOSTING_BANDWIDTH_LIMIT_EXCEEDED` 且字节仍 600/revision 2、不自动扩容；睡眠 1.1s 窗口推进后 600 字节成功 uploaded_bytes=1200/revision 3；
  - Stop expected_revision 3 转 STOPPED/revision 4；停用后新上传拒绝 `HOSTING_CONTRIBUTION_STOPPED`；成员本地个人原件字节保持不变；
- `hosting_member_retrieve_cli` **1 passed**（`evidence/HOST-44/green-contribution-cli.log`）：真实 CLI 进程取件 + 同意/拒绝/限速/停用/停后上传拒绝/原件保留全流程；
- kernel 回归 7 passed（`evidence/HOST-44/kernel-regression.log`）；
- `cargo test -p asend-core --test architecture --locked --offline`：退出 0，**37 passed**（`evidence/HOST-44/architecture.log`）；
- `cargo fmt --all -- --check` 退出 0（`fmt.log`）；`cargo clippy --workspace --all-targets --locked --offline -- -D warnings` 退出 0（`clippy.log`）；`openspec validate --all --strict` 127 passed（`openspec.log`）；`git diff --check` 退出 0（`diff-check.log`）；
- 首次全量 `./scripts/ci-check.sh` 退出 101：仅 `hosting_member_retrieve_cli` 第 2 次上传因跨自然 1 秒窗口边界而偶发成功（保留原始失败日志 `evidence/HOST-44/ci-check-flaky-attempt1.log`/`.exit`）；将第 2 次上传改为单次超窗 5000 字节，使窗口耗尽判定不依赖进程时序后重跑。
- 重跑全量 `./scripts/ci-check.sh`：退出 **0**；119 个 test result 全部 ok，**430 passed / 0 failed**；openspec `Totals: 127 passed, 0 failed`（`evidence/HOST-44/ci-check.log`、`ci-check.exit`）。

## 5. 边界与 NOT_RUN

- 实际贡献字节内容流上传/提供方去重存储/多源分发/清除义务、真实双机 LAN ND46/47、断电/弱网/跨实现/独立安全审计、真实到期时钟推进网络测试、多窗口/多授权带宽账本压力测试仍 `NOT_RUN`；
- HOST-45 外部存储 ND39、HOST-46 平台远程写/接管独立审批仍 `NOT_RUN`；真实跨机 HOSTING ND06～ND47 与附件25仍 `BLOCKED/NOT_RUN`；`tasks.md` 2.2/2.3/2.4/3.1 保持未勾选；远程控制仍 `NOT_FROZEN`，整体契约 `PROPOSED_NOT_FROZEN` / `DRAFT_NOT_FROZEN`。

## 6. 回退方式

- 删除 `evidence/HOST-44.md`、`evidence/HOST-44/`、`WORK.md`/implementation-plan 记录；
- 还原 kernel `hosting_remote.rs`/`hosting_wire.rs` 字段 24-26 与校验、core `hosting_remote_ops.rs` 协传处理/发送/client dispatch、`app/hosting.rs` `charge_hosting_bandwidth` cap 参数与上传前扣账、CLI `hosting-member-contribute-*` 命令与 main 分发、architecture 新增守卫、评审/wire 文档 HOST-44 增补及 `hosting_remote_member.rs` 测试新增部分；
- 不改 r2 协议、既有数据库 schema、历史证据或 `evidence/UI-GUIDE-01/`。

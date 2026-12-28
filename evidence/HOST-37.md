# HOST-37 跨机托管契约冻结提案（草案）与架构守卫

2026-12-27，任务 **HOST-37**（承接 HOST-36：按优先级推进跨机托管契约评审准备；新增待评审 ADR-011 提案与架构守卫，不改协议/不实现远程适配器/不冻结状态）。基线 `3140687`（工作区含 HOST-19～HOST-36 未提交改动）；未提交、未推送。

## 1. 目标与边界

- 将 HOST-36 记录的平台远程控制草案（只读/控制）与会员端跨机取件/协传、外部存储、限速分发缺口收敛为可评审的决定点和未决问题；
- 状态保持 **PROPOSED_NOT_FROZEN**；内核 `HOSTING_REMOTE_CONTROL_STATE` 保持 `NOT_FROZEN`；不改 `asend-protocol` r2 帧/ALPN/`Envelope`，不新增监听入口或远程 wire；不将 X101 发布为线上能力；不填造假通过；
- 真实跨机 HOSTING ND06～ND47 与附件25仍 `BLOCKED/NOT_RUN`，`tasks.md` 2.2/2.3/2.4/3.1 保持未勾选。

## 2. 红灯（test-first 文档守卫）

- 在 `crates/asend-core/tests/architecture.rs` 新增 `hosting_cross_machine_contract_proposal_stays_unfrozen_and_separate_from_r2`：
  - 读取 `docs/adr/ADR-011-hosting-cross-machine-contract-proposal.md`，断言包含 `PROPOSED_NOT_FROZEN`、`DRAFT_NOT_FROZEN`、`NOT_RUN`、独立 ALPN `asend-hosting/1`、r2/X101 禁止注入、mTLS/`service_subject`/`tenant_id`/`operation_id`/`replay`/`old_writer_isolated`/`SAVED`/`FILE_COMMIT_BARRIER_COMPLETED`/loopback 禁用/默认关闭/独立审批/可逆退出；
  - 断言 kernel `HOSTING_REMOTE_CONTROL_STATE = "NOT_FROZEN"` 未提前冻结，协议 crate 未注入 `asend-hosting/1` 或跨机托管类型；
- 实现前因 ADR 文件不存在编译失败退出 **101**（`evidence/HOST-37/red-architecture.log`）。

## 3. 提案内容（`docs/adr/ADR-011-hosting-cross-machine-contract-proposal.md`）

- **D1 传输隔离与默认关闭**：建议独立显式 opt-in 默认关闭的 TLS 端口 + 专用 ALPN `asend-hosting/1`（运营/内容可分子协议），复用端点身份 mTLS/端点固定；不改 r2 ALPN/帧/Envelope/X101，不用 loopback token；关闭保留本地只读与未完成任务状态。
- **D2 身份与授权**：平台独立 `service_subject`/`tenant_id`/`instance_generation` 绑定；会员端点+群成员/加入代次核对，不凭昵称/IP；远程写/强制接管/租约回收继续 `HOSTING_PLATFORM_CONTROL_NOT_FROZEN` 直至独立审批模型通过。
- **D3 逻辑请求/响应**：`protocol_version`/`request_id`/`operation_id`+请求摘要/租户/主体/代次/公开目标/`revision`/`writer_generation`/期限/防重放；幂等重放/异参冲突 `OPERATION_CONFLICT`；结果未知必须权威查询，超时不作成功；旧代次/旧实例拒绝，`old_writer_isolated=true` 才能切换；严格上界与解析无 I/O。
- **D4 会员取件（ND45）**：会员端 pull，复用文件清单/块哈希/最终摘要语义与独立内容流；撤销/降级停新票据；会员落盘必须经 `commit_prepare`→`publish_rename`→`commit_finish` 返回真实 `SAVED`/`saved_evidence`/`FILE_COMMIT_BARRIER_COMPLETED`，提供方/平台不得推断会员已保存。
- **D5 协传（ND46/ND47）**：默认关闭、显式设备所有者同意、授权交集期限/带宽、不自动扩容/降级；停用立即停新许可/新提交，在途与已上传分账、审计保留，不删除个人原件/已保存副本。
- **D6 平台只读运营与独立审批**：只读状态/事件/公开摘要/导出可经远程只读通道；不读正文/密钥/路径/`storage_ref`；远程接管/租约回收/运维排障必须独立审批/审计路径，冻结前保持拒绝。
- **D7 外部存储/限速（ND39/ND42）**：严格撤销能力硬条件（沿用 ADR-008），不自动降级/扩容；真实限速账本，外部成功不推断 SAVED。
- **未决问题**：D1 传输/端口/codec 位置；D2 提供方如何获得并验证群成员资格/签名名册/取件票据；D4 内容流帧/背压/换源/撤销时序；D5 上传去重/配额/停用时序；D3 replay 状态持久化与 schema 迁移评审；D6 独立审批模型；阶段拆分建议（先远程只读平台运营+会员取件 ND45，再协传与外部存储/限速，最后写/接管）。
- **冻结门槛**：契约评审批准、mTLS/跨租户/越权/独立实现负向样本、replay/时钟/未知结果、真实双机/断电/弱网/容量/Windows/macOS 证据与安全/许可评审全部当前 `NOT_RUN`；提案只文档，不实现。

## 4. 验证结果

- `cargo test -p asend-core --test architecture --locked --offline`：退出 **0**，**30 passed**（原 29 + 新增 1；`evidence/HOST-37/green-architecture.log`）；红灯 `red-architecture.log`（退出 101）。
- `cargo fmt --all -- --check`：退出 **0**（`fmt.log`）。
- `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`：退出 **0**（`clippy.log`）。
- `openspec validate --all --strict`：退出 **0**，127 passed（`openspec.log`）。
- `git diff --check`：退出 **0**（`diff-check.log`）。
- 未改动产品运行时代码/schema/协议/数据库；未重跑全量 `ci-check.sh`（仅测试与文档改动，后续提交前统一执行）。

## 5. 边界与 NOT_RUN

- 本提案未冻结、未评审通过；远程平台节点/跨机托管控制/会员跨机取件/协传网络/外部存储/CDN/真实限速分发全部未实现且 `NOT_RUN`；
- 独立实现负向样本、安全评审、许可证/平台/体积影响评估、真实双机/断电/弱网/满盘/Windows/macOS/附件25 演练全部 `NOT_RUN`；
- 无审批模型前远程强制接管/租约回收/远程写保持拒绝；不得以本提案或本地/Windows 主机证据外推真实跨机验收通过。

## 6. 回退方式

- 删除 `docs/adr/ADR-011-hosting-cross-machine-contract-proposal.md`、`evidence/HOST-37.md`、`evidence/HOST-37/` 与 `WORK.md` 对应记录；
- 移除 `crates/asend-core/tests/architecture.rs` 新增的 `hosting_cross_machine_contract_proposal_stays_unfrozen_and_separate_from_r2` 测试（恢复 architecture 29 项）；
- 不涉及产品运行时/schema/协议/数据库/历史证据或 `evidence/UI-GUIDE-01/`。

# HOST-38 跨机托管契约评审记录与阶段化实现卡拆分

- 日期：2026-12-27
- 评审对象：`docs/adr/ADR-011-hosting-cross-machine-contract-proposal.md`（`PROPOSED_NOT_FROZEN`）与 `docs/contracts/hosting-platform-remote-control-contract.md`（`DRAFT_NOT_FROZEN`）
- 评审性质：仓库内 AI 角色评审记录（产品/架构/安全/UX/测试就绪联合检查），**不是外部人工安全评审或独立实现评审**；wire 编码、真实传输与远程写路径仍不得实施
- 结论状态：**APPROVED_FOR_PHASE0_IMPLEMENTATION**（仅批准 Phase 0 纯逻辑契约模型与校验的实现准备；整体契约状态仍 `PROPOSED_NOT_FROZEN` / 远程控制 `DRAFT_NOT_FROZEN`；Phase 1+ 仍 `NOT_RUN` 且需各自修订评审）

## 1. 评审发现与处置

| # | 严重度 | 发现 | 处置 |
|---|---|---|---|
| F1 | critical（阻断远程成员取件） | 会员端如何向提供方证明群成员资格/加入代次未明确，易退化为昵称/IP 或平台代签 | 修订 ADR：Phase 0 只定义逻辑请求字段；提供方以本机权威群成员记录（active 成员 + endpoint_id + join/epoch）与三层 hosting grant 交集核权；成员用 endpoint TLS 身份；名册由显式受控配置/既有本机群记录提供，不实现自动群复制/平台代签；跨节点名册同步另立卡评审 |
| F2 | major | `operation_id` 幂等/replay 状态持久化与 `hosting.sqlite` schema 变更未冻结，内存防重放重启失效 | 拆分 HOST-41：要求新增持久 replay/request 表（明确 schema v2 迁移、损坏/未知 schema 拒绝、时钟回拨/备份恢复单调性测试）；在 HOST-41 通过前任何远程传输不得开启；Phase 0 不持久化、不接网络 |
| F3 | major | wire 编码、版本协商、错误表与帧上界未定义，直接实现会与 r2/X101 边界冲突 | 拆分 HOST-40：先写独立 wire 契约附录 + 纯 codec 卡（零依赖、严格有界、未知字段/版本拒绝、固定向量），不得修改 r2 帧/ALPN/`Envelope`；目前不启动 |
| F4 | major | 缺少各阶段 TDD/红灯/负向/恢复验收映射，容易先写传输后补安全 | 本文件第 3 节给出 HOST-39～HOST-46 每卡红灯测试、负向与证据门槛；每卡仍须先写失败测试再实现 |
| F5 | major | D05-51～54 的用户可见状态（准备中/待核实/来源失联/许可过期/授权停止/部分待核实）未映射到跨机错误分类 | 修订 ADR：传输层结果码必须映射到明确状态，结果未知不得显示成功；本地 SAVED 与传输完成分开显示；停用/撤销不显示“全部删除”；Phase 0 固定逻辑结果分类，不实现 UI |
| F6 | major | 提案一次覆盖平台控制/会员取件/协传/外部存储/限速，范围过大且远程写缺少审批模型 | 分阶段：Phase 0 纯逻辑；之后按只读平台运营、会员取件 ND45、协传 ND46/47、外部存储/限速 ND39/42、平台写/接管顺序逐卡评审；平台远程写/强制接管/租约回收继续拒绝并需**独立审批**模型，当前 `NOT_RUN` |
| F7 | minor | 带宽/帧/并发/在途字节具体数值未冻结 | Phase 0 只要求字段存在与有界类型；具体上限由传输/账本卡按 `DEFAULT_*` 常量评审冻结，不在此提案拍数字 |
| F8 | minor | 外部存储/CDN 选型未做许可证/平台/体积评估 | 推迟到 HOST-45 单独评审，不得新增依赖或默认特性；沿用 ADR-008 严格撤销硬条件 |

## 2. D1～D7 评审处置

| 决定 | 结论 | 状态 |
|---|---|---|
| D1 传输隔离/默认关闭 | 维持独立 opt-in 默认关闭的 TLS 监听与专用 ALPN 方向；**wire 与监听实现不批准**，HOST-40 后另评审 | NOT_RUN |
| D2 身份/租户/授权 | 接受服务主体/租户/实例代次绑定与 endpoint 身份；补 F1 提供方本机群成员权威 + 成员 endpoint 绑定的 Phase 0 逻辑字段；远程写/接管仍拒绝 | Phase 0 逻辑可实施 / 传输 NOT_RUN |
| D3 请求响应/幂等/防重放 | 接受逻辑字段、结果分类、未知不成功、代次/旧写者拒绝；replay 持久化拆 HOST-41（schema 变更需评审） | 逻辑 Phase 0 / 持久化 NOT_RUN |
| D4 ND45 取件/提交屏障 | 接受会员 pull 与真实 `FILE_COMMIT_BARRIER_COMPLETED`/`SAVED` 屏障；内容流帧与上限拆 HOST-43 | NOT_RUN |
| D5 ND46/47 协传 | 接受默认关闭/显式同意/授权交集期限带宽/停用停新许可/原件保留；网络上传与字节分账拆 HOST-44 | NOT_RUN |
| D6 平台只读运营/独立审批 | 只读公开摘要可先作为 Phase 3 目标；远程写/接管/租约回收需**独立审批**，拆 HOST-46 且当前保持拒绝与 `NOT_FROZEN` | NOT_RUN |
| D7 ND39/ND42 | 沿用 ADR-008 严格撤销与持久账本；外部存储/真实限速拆 HOST-45/HOST-44，缺评估不选型 | NOT_RUN |

## 3. 阶段化实现卡拆分（每卡单独执行/证据/回退）

| 阶段/卡 | 范围 | 先写红灯测试（示例） | 边界/依赖 | 当前状态 |
|---|---|---|---|---|
| Phase 0 / **HOST-39** | transport-neutral 逻辑契约模型与校验：协议版本、请求/响应逻辑结构、主体/租户/代次/期限/结果分类/未知不成功/旧写者与 `old_writer_isolated` 纯校验，无网络/无 wire/无 schema | 非法版本/零 ID/跨租户或主体不匹配/过期或 deadline 越界/结果未知不得成功/旧 generation 或 writer 拒绝/未证明 `old_writer_isolated` 拒绝 | 只进 kernel/core 纯领域，无监听/协议 crate/依赖/schema/UI 改动；保持远程控制 `NOT_FROZEN` | 已批准准备实施（下一卡） |
| Phase 1 / **HOST-40** | 独立 wire 契约附录 + 纯 codec（建议独立零依赖模块/crate，严格长度/版本/未知字段拒绝、固定正负向量） | 截断/超长/未知版本/未知字段/重复字段/非法枚举拒绝；与 r2 帧完全隔离 | 需先修订评审 wire 附录；不得改 r2 ALPN/帧/Envelope/X101 | NOT_RUN |
| Phase 2 / **HOST-41** | 持久 replay/幂等请求记录与 `hosting.sqlite` schema 显式迁移 | 同 operation 同摘要重放、异摘要 `OPERATION_CONFLICT`；重启后仍生效；损坏/未知 schema 拒绝；时钟回拨不绕过 | 显式迁移评审，不改 `messages.db`/`files.sqlite`；无网络 | NOT_RUN |
| Phase 3 / **HOST-42** | 远程只读平台运营通道（mTLS/专用 ALPN/端口显式 opt-in 默认关闭） | 无/错租户、错主体、loopback token、replay、超时结果未知、默认关闭/关闭后只读回退；不含正文/路径/`storage_ref` | 依赖 HOST-40/41 与安全评审；真实双机平台只读证据 | NOT_RUN |
| Phase 4 / **HOST-43** | 会员跨机取件 ND45（票据/内容流/本地提交屏障） | 撤销/降级/过期停新票据；跨来源拼块拒绝；会员落盘失败不伪造 `SAVED`；真实 `FILE_COMMIT_BARRIER_COMPLETED` 与摘要一致 | 依赖 HOST-40/41/42；真实双机/断电/弱网证据 | NOT_RUN |
| Phase 5 / **HOST-44** | 成员协传网络 ND46/47 与真实限速账本 ND42 | 未同意 `HOSTING_CONTRIBUTION_CONSENT_REQUIRED`；停用/撤销/到期停新许可/新提交；在途分账；原件保留；超带宽不扩容 | 依赖 HOST-43；真实双机与账本证据 | NOT_RUN |
| Phase 6 / **HOST-45** | 外部对象存储/CDN 适配器严格撤销 ND39 | 不满足 StrictRevocation 不选入；无候选不降级；真实撤销传播/缓存期限/地域证据 | 单独依赖/许可证/平台/体积评审；不得默认开启 | NOT_RUN |
| Phase 7 / **HOST-46** | 平台远程写/强制接管/租约回收独立审批与审计 | 无独立审批拒绝；旧主未隔离 `BLOCKED`；结果未知权威查询；跨租户/越权拒绝 | 需独立审批模型与安全评审；当前保持拒绝/`NOT_FROZEN` | NOT_RUN |

## 4. 总体结论与下一步

- 仅 **Phase 0（HOST-39）** 获准进入实现准备；整体 ADR-011 仍 `PROPOSED_NOT_FROZEN`，远程控制契约仍 `DRAFT_NOT_FROZEN`，真实跨机 HOSTING ND06～ND47 与附件25 仍 `BLOCKED/NOT_RUN`，`tasks.md` 2.2/2.3/2.4/3.1 保持未勾选；
- 下一卡 **HOST-39** 只实现纯逻辑契约模型与校验测试，不新增网络/协议/数据库 schema/UI；完成后仍须评审是否进入 HOST-40；
- 本评审不是独立外部安全审计；Phase 3+ 传输/真实双机/平台上线前仍需独立评审与真实环境证据。
- 回退：删除本评审文件、ADR-011 第 7 节修订与 HOST-38 证据/WORK 行；不影响产品运行时/协议/schema。

## 5. HOST-42 远程只读平台运营通道安全/边界评审记录（仓库内 AI 角色评审）

- 评审对象：`crates/asend-core/src/hosting_remote_ops.rs`、`crates/asend-cli/src/hosting_cli.rs` 远程命令、wire 响应 `public_payload` 增补；状态仍 `PROPOSED_NOT_FROZEN` / 远程控制 `NOT_FROZEN`；评审性质为仓库内 AI 角色评审，非外部独立安全审计。
- 通过检查：
  - 专用传输隔离：仅显式 opt-in、默认关闭的 CLI serve 命令创建监听；独立 ALPN `asend-hosting/1`；不修改 r2 `asend-protocol` 帧/ALPN/`Envelope`；不接收 plaintext/loopback token；未知客户端在 mTLS 被拒；
  - 双向身份固定：服务端 `pairing_server_config(..., Some(service_endpoint_id), ...)` 固定平台服务主体端点，读取对端证书 SPKI 复核；客户端固定节点端点；mTLS 服务器/客户端配置禁用早数据与恢复票据；
  - 逻辑授权与只读：请求经 HOST-39 逻辑校验（租户/服务主体/调用者/实例代次/期限）；仅 `PlatformStatusRead`/`PlatformEventsRead` 执行；平台控制动作返回 `HOSTING_PLATFORM_CONTROL_NOT_FROZEN`；平台未启用返回 `HOSTING_PLATFORM_DISABLED` 不伪造成功；
  - replay/审计：使用 HOST-41 持久记录，同操作幂等重放不重复追加平台访问审计，异摘要冲突 `OPERATION_CONFLICT`，时钟回拨 `CLOCK_UNTRUSTED`；重放不返回新快照（payload 缺省，调用方需新 operation id 查询新鲜状态）；
  - 返回内容：`public_payload` 仅公开 JSON（对象/协传/租约/事件公开摘要与诚实标志），不含内容正文/源路径/文件名/`storage_ref`/密钥；未知结果固定 `HOSTING_RESULT_UNKNOWN`+权威查询要求，超时不作成功；
  - 回退：服务停止后本地只读导出仍成功且 `hosting.sqlite` 字节不变。
- 保留风险/未通过项（保持 `NOT_RUN`）：无外部独立安全审计/渗透测试；无 per-IP/连接级速率限制与证书轮换/撤销演练；远程查询动作与 replay 记录保存不是单事务，崩溃窗口可能重复审计（需 HOST-46/后续原子化）；真实双机平台只读验收待实际 LAN 执行；会员取件/协传/外部存储/平台写仍未实现。

## 6. HOST-43 会员跨机取件 ND45 安全/边界评审记录（仓库内 AI 角色评审）

- 评审对象：`crates/asend-core/src/hosting_remote_ops.rs` 会员取件服务端/客户端、`crates/asend-kernel/src/hosting_wire.rs` 内容块/结束帧、`AppService::save_hosting_object_remote_local`、`hosting_remote_cli.rs` 的 `hosting-member-serve`/`hosting-member-retrieve`；状态仍 `PROPOSED_NOT_FROZEN` / 远程控制 `NOT_FROZEN`；仓库内 AI 角色评审，非外部安全审计。
- 通过检查：
  - 身份绑定：mTLS 接受有效端点证书后，以提供方本机权威群成员记录（active、member subject、member endpoint_id、group epoch）与调用者请求匹配，且 TLS peer pin 必须等于请求 caller endpoint；不凭昵称/IP/平台代签；非成员/错 epoch/伪造 endpoint/撤销后新请求均拒绝；
  - 取件授权与停止新票：复用 `retrieve_hosting_object` 的 assignment active/retained/published/grants/副本校验与带宽账本；分配撤销后新取件拒绝 `HOSTING_ASSIGNMENT_REVOKED`；内容缺失降级对象后继续拒绝 `HOSTING_OBJECT_DEGRADED`；
  - 内容流完整性：独立内容块帧有界（chunk <= 65536）、偏移连续、逐块 blake3 校验、结束帧绑定 object_id 与最终摘要，客户端再复算 `compute_final_digest(manifest_id, [blake3(bytes)])` 与 `size_bytes`；元数据 payload 仅公开摘要且强制 `member_saved=false`/`FILE_COMMIT_BARRIER_REQUIRED`，不含正文/源路径/文件名/`storage_ref`；
  - 本地 SAVED 屏障：只有完整校验后的字节才调用 `save_hosting_object_remote_local`，经真实 `save_local_object` 的 offer→accept→open→write_block→data_end→commit_prepare→publish_rename→commit_finish 落盘；失败（目标已存在）返回 `HOSTING_LOCAL_SAVE_FAILED` 且不产生 `saved_evidence`；同 operation 重放同 `transfer_id` 不重复覆盖；提供方不推断会员 SAVED；
  - CLI 仅在本地保存成功后输出 `state=SAVED member_saved=true saved_evidence=true saved_barrier=FILE_COMMIT_BARRIER_COMPLETED`，失败不输出 SAVED 行。
- 保留风险/未通过项（保持 `NOT_RUN`）：真实双机 LAN ND45 验收（当前仅本地回环真实 mTLS/CLI 进程）、真实断电/弱网/跨实现/独立安全审计；整个对象在客户端内存中缓冲（受 64MiB 对象上限约束，未做流式落盘/断点续传/多源换票）；未实现独立内容 ALPN 子协议（复用 `asend-hosting/1`）；未做成员取件审计事件/幂等 replay 表（只读取件重复会重新计入带宽账本）；真实授权到期时钟 Advancing 测试（撤销/降级已覆盖）。

## 7. HOST-44 成员协传网络 ND46/ND47 与真实限速 ND42 评审记录（仓库内 AI 角色评审）

- 评审对象：逻辑/线协议新增请求字段 24 `device_owner_consent`、25 `byte_count`、26 `max_bandwidth_bps`；`process_hosting_remote_contribution_request`/`send_hosting_remote_member_request`；`record_hosting_contribution_upload` 接入持久带宽窗口账本；CLI `hosting-member-contribute-enable/upload/stop`；仓库内 AI 角色评审，非外部安全审计。
- 通过检查：
  - 身份/授权：复用群成员 endpoint TLS pin + active member/endpoint/group epoch 逻辑校验与 `authorize_group_operator`/ownership 检查；平台服务主体仍被禁止；
  - ND46：仅显式 `device_owner_consent=true` 才可 enable；false/缺失返回 `HOSTING_CONTRIBUTION_CONSENT_REQUIRED` 且不创建协传/上传日志；下载/取件本身不创建协传；
  - ND47：停止请求带 `expected_revision` 乐观并发检查；停用后新上传返回 `HOSTING_CONTRIBUTION_STOPPED`；成员本地个人原件不被删除；事件保留 STOPPED/uploaded_bytes；
  - ND42：上传前按有效授权链与 contribution.max_bandwidth_bps 取较小值写入既有持久 `GrantBandwidth` 1 秒窗口账本；窗口耗尽返回 `HOSTING_BANDWIDTH_LIMIT_EXCEEDED` 且不增加 uploaded_bytes/不自动扩容；窗口推进后恢复；跨真实网络请求路径验证；
  - 公开响应 payload 仅贡献公开摘要（ID/状态/字节/带宽/期限/修订/成员主体），不含正文/路径/文件名/storage_ref。
- 保留风险/未通过项（保持 `NOT_RUN`）：成员协传目前经 mTLS 发送控制/字节计数请求（enable/upload accounting/stop），**未实现实际贡献字节内容流上传、提供方去重存储、跨机内容分发与清除义务**；真实双机 LAN ND46/47 验收、断电/弱网/跨实现/独立安全审计、多窗口/多授权带宽账本压力与真实跨机 revocation 传播仍 `NOT_RUN`；真实到期时钟推进未做（既有到期模型测试覆盖，网络路径未测）。

## 8. HOST-45 外部存储/CDN 适配器准入评审门禁（ND39）评审记录（仓库内 AI 角色评审）

- 评审对象：`HostingExternalStorageReview` 评审字段（adapter_label/dependency/license/platforms/binary_size_impact_bytes）、`evaluate_hosting_external_storage_candidate` 默认关闭与评审门禁、`AppService` 外部存储默认关闭字段/显式 builder 与写读前统一复核、ADR-012；仓库内 AI 角色评审，**不是外部独立安全审计，也不代表任何真实外部产品评审通过**。
- 通过检查：
  - 依赖/许可证/平台/体积：本轮**未选择任何外部对象存储/CDN 产品、未新增外部依赖、未改变许可证义务/支持平台/二进制体积**；候选表明确外部对象存储与 CDN 均未评估/未选入，仅本地受控 `FileHostingContentStore` 继续获选；
  - 默认关闭：`AppService` 的 `hosting_external_storage_enabled` 默认 false、`hosting_external_storage_review` 默认 None，仅显式 builder 设置；无环境变量/配置文件/CLI 默认开启路径；默认策略下外部适配器返回 `HOSTING_EXTERNAL_STORAGE_DISABLED` 且写读均不触达适配器；
  - 评审门禁：显式开启但缺少或非法评审字段（空/控制字符/空 platforms/零体积影响）返回 `HOSTING_STORAGE_REVIEW_UNPROVEN`，不写对象/不读外部存储；
  - 严格撤销优先且不降级：仍先执行 ADR-008 严格撤销硬条件；不满足返回既有 `HOSTING_STORAGE_*`，无合格候选不自动降级/扩容，外部成功不替代会员 `SAVED`；
  - 本地存储不受外部开关/评审影响；未修改 r2/X101、既有 schema 或历史证据。
- 保留风险/未通过项（保持 `NOT_RUN`）：真实外部对象存储/CDN 适配器、云端访问控制/撤销传播/缓存清空/跨地域证据、真实产品依赖/许可证/平台/体积实测、真实外部存储与 `SAVED` 独立屏障联动、真实双机/断电/弱网/独立安全审计仍 `NOT_RUN`；本轮内存注入测试只证明本地准入门禁。

## 9. HOST-46 平台控制独立审批模型与拒绝审计边界评审记录（仓库内 AI 角色评审）

- 评审对象：`HostingPlatformControlApproval`/`HostingPlatformControlApprovalContext`/`HostingPlatformControlApprovalError` 与 `validate_hosting_platform_control_approval`；`AppService::request_platform_control_with_approval` 与本地拒绝审计；ADR-013；仓库内 AI 角色评审，**不是独立外部安全审计，也不构成远程控制契约冻结或上线批准**。
- 通过检查：
  - 默认拒绝：缺失审批 `HOSTING_PLATFORM_CONTROL_APPROVAL_REQUIRED`；非法记录 `..._INVALID`；请求方/服务主体自批 `..._SELF_APPROVAL`；租户/操作/动作/assignment/lease/revision/writer generation 不匹配 `..._SCOPE_MISMATCH`；时间非法 `..._TIME_INVALID`；到期 `..._EXPIRED`；均写租户隔离 `PlatformAccess` 拒绝审计，跨租户/越权/平台禁用保持既有错误且不写审计；
  - 旧主隔离：`old_writer_isolated=false` 返回 `HOSTING_TAKEOVER_BLOCKED` 并审计 `PLATFORM_CONTROL_TAKEOVER_BLOCKED`，不因审批存在绕过隔离证明；
  - 仍不执行远程控制：完整独立审批通过后三类动作仍统一返回 `HOSTING_PLATFORM_CONTROL_NOT_FROZEN`，写对应 `PLATFORM_*_REFUSED` 审计，不修改 assignment/lease/object/revision；`HOSTING_REMOTE_CONTROL_STATE` 仍 `NOT_FROZEN`，快照 `remote_control_enabled=false`/`force_takeover_enabled=false`/`content_bytes_accessible=false`/`bypasses_user_grants=false`；
  - 结果未知：沿用既有逻辑响应/客户端语义，超时/未知不得视为成功且必须权威查询；
  - 纯度/隔离：kernel 审批模块无网络/文件/SQLite/依赖；未改 r2/X101/schema/CLI/UI。
- 保留风险/未通过项（保持 `NOT_RUN`）：审批记录目前仅本地纯模型与调用方注入，**未实现审批持久化、单次消费/防重放、多主体 quorum、独立审批主体身份证明、审批与执行原子事务**；真实远程写/强制接管/租约回收、远程控制 wire/mTLS 控制通道、独立外部安全审计/渗透测试、真实双机/断电/弱网/容量与回滚演练仍 `NOT_RUN`；远程控制契约仍 `DRAFT_NOT_FROZEN`。

## 10. HOST-48 会员取件持久 replay 与审计评审记录（仓库内 AI 角色评审）

- 评审对象：`HostingEventKind::MemberAccess`；`AppService::retrieve_hosting_object_for_replay` 与 `record_hosting_member_access`；`process_hosting_remote_member_request` 复用 `hosting_remote_requests` 的 replay/冲突/时钟回拨及审计逻辑；ADR-014；仓库内 AI 角色评审，非外部安全审计。
- 通过检查：
  - 持久化：复用 HOST-41 的 `hosting_remote_requests` 表（schema v2）保存成功取件公开元数据，不新增 schema/表/列、不改既有 messages/files schema；
  - 幂等与冲突：同租户/operation_id/同内容重放重新执行授权、撤销、保留、降级、内容摘要校验后跳过重复 `GrantBandwidth` 扣减；同操作异摘要返回 `OPERATION_CONFLICT`，时钟回拨返回 `CLOCK_UNTRUSTED`，均不返回缓存字节；
  - 撤销不被绕过：取件成功后撤销 assignment，同操作 replay 仍返回 `HOSTING_ASSIGNMENT_REVOKED` 且不读取/返回字节；
  - 审计：成功取件写 `MemberAccess/MEMBER_RETRIEVE_DELIVERED`，合法重放写 `MemberAccess/MEMBER_RETRIEVE_REPLAYED`；事件仅公开对象 ID/成员主体/服务主体/租户/修订/结果码，不含正文/路径/文件名/storage_ref；被拒绝/冲突请求不写成功取件审计；
  - SAVED：服务端 replay/审计不替代会员本地提交屏障，元数据继续 `member_saved=false`/`FILE_COMMIT_BARRIER_REQUIRED`。
- 保留风险/未通过项（保持 `NOT_RUN`）：内容仍在客户端内存缓冲、未做流式落盘/断点续传/多源换票；带宽扣减/读取、replay 保存与审计追加不是单事务（崩溃窗口可能重复扣费或漏审计，未做真实 kill -9/断电注入）；并发同 operation 竞争未做压力演练；真实双机 LAN、断电/弱网/跨实现/独立安全审计仍 `NOT_RUN`；远程控制契约/整体提案状态仍 `DRAFT_NOT_FROZEN`/`PROPOSED_NOT_FROZEN`。

## 11. HOST-53 会员取件 replay 与投递审计单事务评审记录（仓库内 AI 角色评审）

- 评审对象：`HostingRepository::save_remote_request_with_event`（SQLite 单事务/内存合同）、`AppService::save_hosting_member_retrieval`、`process_hosting_remote_member_request` 首次成功后原子写入 replay 记录与 `MemberAccess/MEMBER_RETRIEVE_DELIVERED` 审计；ADR-015；仓库内 AI 角色评审，非外部安全审计。
- 通过检查：
  - 首次成功：同一事务写入 `hosting_remote_requests` 与 `hosting_events`，记录/事件校验失败、异 digest 冲突、nonce 复用均不写任何行；同记录幂等重放不重复事件；
  - schema/协议：复用既有 `hosting_remote_requests`/`hosting_events` 表，不改 schema/wire/r2/依赖；事件仅公开对象 ID/成员主体/服务主体/租户/修订/结果码；
  - 会员重放：重放路径仍不扣带宽并写 `MEMBER_RETRIEVE_REPLAYED`；撤销/降级/摘要校验语义不变；元数据继续 `member_saved=false`/`FILE_COMMIT_BARRIER_REQUIRED`。
- 保留风险/未通过项（保持 `NOT_RUN`）：带宽扣减/内容读取仍不在同一数据库事务内（首次读取成功但后续失败/崩溃的精确账本语义未做真实崩溃注入）；平台只读运营通道的审计/replay 双写尚未接入该原子方法；并发同 operation 竞争、真实双机断电/弱网/容量与独立安全审计仍 `NOT_RUN`。

## 12. HOST-54 平台只读远程运营 replay 与审计单事务评审记录（仓库内 AI 角色评审）

- 评审对象：`AppService::save_hosting_platform_access_and_request`、`process_hosting_remote_ops_request` 接入 `HostingRepository::save_remote_request_with_event`、`PlatformStatusRead` 先读快照后原子保存、`PlatformEventsRead` 原子保存后读事件构造 payload；ADR-016；仓库内 AI 角色评审，非外部安全审计。
- 通过检查：
  - 单事务：`PlatformAccess/PLATFORM_STATUS_READ` 或 `PLATFORM_EVENTS_READ` 与 success replay 记录在同一 SQLite 事务提交，冲突/非法/存储失败不产生仅有一侧的行；同操作同内容重放不重复审计/不返回新快照；异摘要 `OPERATION_CONFLICT`、时钟回拨 `CLOCK_UNTRUSTED` 不变；
  - 失败顺序：status 快照读取失败不写成功审计/replay；events 读取仍在原子保存之后，保留当前事件出现在 payload 的公开行为；该提交后读失败窗口已记录为限制；
  - 公开性/隔离：事件与 payload 仍不含内容正文/路径/`storage_ref`/密钥；平台禁用/错租户/错服务主体/非法 limit 拒绝不变；远程控制动作仍 `HOSTING_PLATFORM_CONTROL_NOT_FROZEN`。
- 保留风险/未通过项（保持 `NOT_RUN`）：events 读取在事务提交后失败时 replay 已存在但无新 payload 的窗口未做真实故障注入；真实断电/kill -9、并发同 operation 压力、真实双机故障/弱网/容量、平台远程写/接管/租约回收与独立安全审计仍 `NOT_RUN`。

## 13. HOST-56 远程托管通道并发连接上限评审记录（仓库内 AI 角色评审）

- 评审对象：`HOSTING_REMOTE_MAX_CONNECTIONS=16`、`serve_hosting_remote_ops`/`serve_hosting_remote_member` 的 `Semaphore` 准入与超限连接 TLS 前关闭、行为测试 `remote_ops_bounds_concurrent_connections_and_recovers`；ADR-017；仓库内 AI 角色评审，非外部安全审计。
- 通过检查：
  - 两条远程 mTLS 通道均在 accept 后、TLS/请求解析前 `try_acquire_owned`，许可由任务持有至连接结束，超限 TCP 立即 drop；不排队、不分配请求资源；
  - 测试持有 16 个原始 TCP 连接时第 17 个连接快速关闭；释放一个槽位后真实 mTLS status 成功；无残留进程；
  - 不修改 wire/ALPN/schema/r2/X101/依赖；平台远程控制仍拒绝/NOT_FROZEN。
- 保留风险/未通过项（保持 `NOT_RUN`）：仅为全局连接并发上限，未实现 per-IP/请求速率限制、慢 TLS/半开连接压力、证书轮换/撤销演练、真实双机资源耗尽/弱网/独立安全审计；真实断电/容量等仍 `NOT_RUN`。

## 14. HOST-57 远程同操作并发幂等串行化评审记录（仓库内 AI 角色评审）

- 评审对象：`AppService.hosting_remote_lock`/`lock_hosting_remote_operation`、`process_hosting_remote_ops_request` 与 `process_hosting_remote_member_request` 持锁串行化、并发测试 `member_retrieval_concurrent_same_operation_is_idempotent_and_charged_once`；ADR-018；仓库内 AI 角色评审，非外部安全审计。
- 通过检查：
  - 并发同 `operation_id` 会员取件（8 线程 barrier）修复前返回 `HOSTING_VERSION_CONFLICT`，修复后全部幂等成功；
  - 带宽账本仅扣减一次且 `revision=1`；`MEMBER_RETRIEVE_DELIVERED` 恰 1 条、`MEMBER_RETRIEVE_REPLAYED` 恰 7 条；
  - 两条远程处理路径均在校验后、replay 读取前获取共享锁，返回自动释放；不修改 schema/wire/ALPN/r2/X101/依赖，平台远程控制仍 `NOT_FROZEN`。
- 保留风险/未通过项（保持 `NOT_RUN`）：仅单进程内串行化，多进程共享数据目录并发未演练；带宽扣减/内容读取与 replay/审计仍不在同一 SQLite 事务；真实断电/kill -9、崩溃窗口、ENOSPC/EIO、真实双机并发压力、慢磁盘与独立安全审计仍 `NOT_RUN`。

## 15. HOST-58 平台远程事件读取预读与提交后无读窗口评审记录（仓库内 AI 角色评审）

- 评审对象：`save_remote_request_with_event` 返回 `Option<u64>`、`save_hosting_platform_access_and_request` 返回 `Option<HostingEvent>`、`PlatformEventsRead` 保存前预读事件并在内存构造 payload；ADR-019；仓库内 AI 角色评审，非外部安全审计。
- 通过检查：
  - 注入“原子保存后 list_events 失败”故障时，旧实现返回 Unavailable 且留下无 payload 的 replay；新实现不进行提交后读取，返回 Success 且 payload 含当前 `PLATFORM_EVENTS_READ`，replay 记录存在、审计事件恰 1 条；
  - 注入“首次 list_events 失败”故障时，新实现预读失败即返回错误，不持久化 replay 与审计；
  - 存储新插入返回事件 ID（SQLite `last_insert_rowid()`，内存合同同步），幂等重放返回 `None` 不重复事件；未修改 schema/wire/ALPN/r2/X101/依赖，平台远程控制仍 `NOT_FROZEN`。
- 保留风险/未通过项（保持 `NOT_RUN`）：跨进程/其他本地事件并发插入与预读的非事务快照差异；事件读取/内容读取/带宽扣减与 replay/审计仍不在同一 SQLite 事务；真实断电/kill -9、崩溃注入、ENOSPC/EIO、真实双机故障/弱网/容量、独立安全审计仍 `NOT_RUN`。

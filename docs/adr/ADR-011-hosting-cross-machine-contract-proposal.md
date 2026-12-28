# ADR-011 跨机托管契约冻结提案（草案，待评审，不冻结/不实施远程适配器）

- 日期：2026-12-27
- 状态：**PROPOSED_NOT_FROZEN**（与 `docs/contracts/hosting-platform-remote-control-contract.md` 的 `DRAFT_NOT_FROZEN` 并行；本文件只提出可评审的决定与未决问题，不修改协议、不实现网络入口）
- 关联：`docs/adr/ADR-007-hosting-remote-control.md`、`ADR-008-hosting-storage-adapter-decision.md`、`ADR-009-hosting-files101-local-model.md`、`docs/contracts/hosting-platform-remote-control-contract.md`、`reference/v0.10.1/docs/asend_D02_原生通信协议规范_V0.10.1.md` P41/P43/P46、D01 A20.1/A21、D04-44～47、D05-51～54、附件 24 第 2/4 阶段与附件 25
- 实现状态：**NOT_RUN**（HOST-01～HOST-36 只实现 transport-neutral 领域/本地 SQLite/本地 CLI/受控桌面 HTTP 与真实 LAN 文件/消息传输；未实现跨机托管控制/取件/协传 wire）

## 1. 背景与冲突记录

1. `m1-hosting-grant` 的 ND06/07/08/12/13/14/39/42/45/46/47 真实跨机证据仍 `BLOCKED/NOT_RUN`；
2. 原生 `asend/1` 修订 1.1-r2 尚未冻结，`AGENTS.md` 禁止把 X96～X101 候选直接发布为线上兼容能力；D02 P41/P43/P46 明确 X101 是宿主行为模型、无分配帧编号/线上字段/ALPN，需要独立启用匹配的实验实现；
3. ADR-007 要求任何远程平台节点接入/公网监听/跨机平台控制前新增独立控制面 ADR 与契约评审；现有远程控制契约仍 `DRAFT_NOT_FROZEN`；
4. 该草案只覆盖平台运营方对受管节点的远程控制，**没有覆盖**会员端跨机从托管源取件（ND45）、下载后未同意共享的零供源（ND46）、成员协传网络与停用（ND47）、外部存储严格撤销传播（ND39）和真实限速分发（ND42）的跨机契约。

本提案用于把上述缺口收敛为可评审的决定点与验收门槛；评审通过前，远程控制状态保持 `NOT_FROZEN`，不改 r2 帧/ALPN/`Envelope`，不把 loopback token 当远程认证，不开放公网入口。

## 2. 建议决定（待评审，未冻结）

### D1 传输隔离与默认关闭

- 新增**独立、显式 opt-in、默认关闭**的托管 TLS 监听/端口，建议专用 ALPN `asend-hosting/1`，复用现有端点 TLS 身份做双向 TLS（mTLS）与端点固定；不得修改 r2 的既有 ALPN/帧表，不得向 `Envelope` 自由字段或 X101 注入托管命令；
- 协议编解码放在独立纯 codec 模块/crate（零外部依赖、严格有界长度/版本/未知字段拒绝）；冻结前不新增任何监听入口；
- 远程平台控制面与会员取件/协传可使用不同 ALPN 子协议或独立监听（建议分别 `asend-hosting-ops/1` 与 `asend-hosting-content/1`），共享身份与防重放基础但权限、审计、限流分离；
- 配置只允许显式类型化文件/CLI 参数，默认 `remote_control_enabled=false`、`content_transport_enabled=false`；关闭后保留本地只读查询/审计导出/未完成任务状态，不回滚数据库。

### D2 身份、租户与服务主体绑定

- 平台服务主体：独立 `service_subject`（domain/peer + TLS 端点 + `instance_generation`）绑定唯一 `tenant_id` 与数据位置；不得复用群主/设备所有者身份、私钥或 loopback token；租户/主体不匹配保持 `HOSTING_PLATFORM_SERVICE_SUBJECT_MISMATCH`/`HOSTING_TENANT_MISMATCH`/`HOSTING_PLATFORM_OPERATOR_UNAUTHORIZED`；
- 会员端请求：使用成员设备端点身份 + 群成员身份/加入代次；由提供方在受信配置或签名名册中核对成员资格，不得凭昵称/IP/地址授权；
- 管理员/设备所有者/群操作者动作仍只走本机受控路径（当前阶段）；远程写/强制接管/租约回收继续显式拒绝 `HOSTING_PLATFORM_CONTROL_NOT_FROZEN` 并写拒绝审计，直到独立审批模型通过。

### D3 逻辑请求与结果（wire 编码未冻结）

- 请求至少含：`protocol_version`、`request_id`、`operation_id`（与不可变请求摘要绑定）、`tenant_id`、`service_subject`、`instance_generation`、调用者主体/端点、目标公开 ID（group/object/assignment/lease/grant）、`action`、`revision`、`writer_generation`、`deadline_ms`/`expires_at_ms`、防重放字段（nonce/序列或等价机制）；
- 响应至少含：结果分类（成功/拒绝/冲突/未知/不可用）、固定 `result_code`、权威 `revision`/`state`、公开状态/配额/租约到期/审计摘要/公开 ID；
- 每次动作重新核验租户、主体、grant 交集（device_allow + group_delegation + runtime_permit）、期限、撤销状态、revision、writer/instance generation；同 `operation_id` 同内容幂等重放返回原结果，同 ID 异内容拒绝 `OPERATION_CONFLICT`；
- 超时/响应丢失必须返回结果未知（不能当成功），按原 `operation_id` 权威查询；旧代次/旧实例/旧租约写入拒绝；`old_writer_isolated=true` 必须显式证明才可切换，否则保持 `HOSTING_TAKEOVER_BLOCKED`/`BLOCKED`；时钟回拨不放宽防重放与期限；
- 严格上限：帧大小、字段数、分页游标、每主体并发与在途字节预算；解析不做网络/数据库 I/O。

### D4 会员端托管取件与真实 SAVED 屏障（ND45）

- 会员端 pull：`status/quote/retrieve` 逻辑动作先查对象公开元数据/可用性/保留期/原因码，再申请取件票据（绑定当前 revision/授权链/期限/用途）；
- 字节分发推荐复用既有文件清单/块哈希/最终摘要语义（`FileManifest`/`Blake3`/`compute_final_digest`），但使用独立于 r2 的托管内容流帧与背压/上限；禁止未授权跨来源拼块，换源必须重新核权；撤销/过期/降级立即停发新票据；
- 会员只落盘本地暂存，经真实文件提交屏障 `commit_prepare`→`publish_rename`→`commit_finish` 后返回 `SAVED`/`saved_evidence`/`FILE_COMMIT_BARRIER_COMPLETED`；提供方或平台只可显示“已接收/传输完成”等传输事实，不能推断会员 `SAVED`；
- 目标已存在/failed 时不得伪造 SAVED，同 operation 重试/重放遵循现有诚实语义；不删除用户本地副本或原件。

### D5 成员协传网络与停用（ND46/ND47）

- 默认关闭；必须显式设备所有者同意（`HOSTING_CONTRIBUTION_CONSENT_REQUIRED`）和群策略/对象授权交集，下载不自动开启上传；
- 逻辑动作：`contribute_enable/upload/stop/status`，配额/最大带宽/有效期取授权交集最早到期，超限拒绝 `HOSTING_RETENTION_EXCEEDED`/`HOSTING_BANDWIDTH_LIMIT_EXCEEDED` 且不自动扩容/降级；
- 停用/撤销/到期立即停止新许可与新增应用层提交；在途字节与已上传字节分账、审计保留；不删除个人原件与本地已保存副本；提供方真实带宽限速分发由持久化窗口账本约束（ND42），平台无权绕过 grant 读取正文。

### D6 平台只读运营与独立审批路径

- 平台只读状态/事件/公开对象与协传摘要/只读导出沿用已实现本地语义，可经远程只读通道暴露；不得读取内容正文、密钥、源路径、内部 `storage_ref`、剪贴板或操作令牌；
- 运维排障/强制接管/租约回收的远程写路径必须有**独立审批**记录与审计主体（不能借用群主或设备所有者身份）；审批模型冻结前保持未实现/拒绝，不得以“平台运营方”身份自动批准；
- 所有请求/错误/审计仅记公开 ID/状态/结果码/修订/时间，不记正文/密钥/口令/令牌。

### D7 外部存储与限速适配器（ND39/ND42）

- 外部对象存储/CDN 适配器必须声明访问控制、撤销传播、缓存期限、地域、明文可见性；不满足 StrictRevocation 硬条件不选入严格候选，无合格候选不自动降级/扩容（沿用 ADR-008）；
- 真实限速分发必须在提供方/适配器侧执行持久化窗口账本并映射 ND42 证据，不因外部存储成功推断会员 SAVED；本提案不指定外部存储产品，需单独立项与许可证/平台评审。

## 3. 未决问题（需评审决定后才能进入实现卡）

1. **D1 传输**：专用 TLS ALPN `asend-hosting/1` 独立端口 vs 复用现有业务端口不同 ALPN；是否接受新纯 codec crate 及代码位置；端口/监听配置与防火墙提示边界（不得自动改防火墙）。
2. **D2 成员授权来源**：提供方如何获得/验证群成员资格与加入代次（本机受信名册快照、群管理节点签名名册、还是配对绑定）；成员取件票据是否需提供方签发短期票据并绑定成员端点。不得依赖公网门户或平台代签。
3. **D4 内容流语义**：复用现有 `FileManifest`/块/摘要类型但新帧，还是复用现有文件控制/数据会话作为独立会话；在途背压、取消/换源/续传与撤销时序；是否需要 `saved_evidence` 跨机回执（仅传输事实，不替代会员本地 SAVED）。
4. **D5 协传网络**：成员上传到托管节点的去重/配额/带宽窗口/停用时序与审计回执；如何避免提供方推断或删除成员本地原件。
5. **D3 防重放与时钟**：nonce/请求摘要状态持久化位置、保留期、时钟偏差边界与备份恢复后单调性；是否需要持久 replay 表（会改 `hosting.sqlite` schema，需单独迁移评审）。
6. **D6 审批模型**：谁能发起/批准远程强制接管或租约回收、需要几个独立主体、审计存储与回滚；未通过前保持拒绝。
7. **阶段拆分**：建议先只评审/实现“远程只读平台运营 + 会员取件 ND45”最小闭环，再评审协传 ND46/47 与外部存储/限速；避免一次冻结过大范围。平台远程写/接管最后评审。

## 4. 冻结与验收门槛（全部当前 NOT_RUN）

- 独立控制面 ADR/本提案评审通过并记录批准人与范围，明确 wire 编码/版本协商/错误表；
- mTLS/端点固定/撤销/证书轮换、跨租户/服务主体越权、loopback token 禁用、独立实现负向样本；
- `operation_id` 幂等/异参冲突、replay/期限/时钟偏差、未知结果权威查询、旧代次/旧写者拒绝与 `old_writer_isolated`；
- 远程只读不含正文/路径/`storage_ref`，平台不绕过 grant；默认关闭与可逆退出演练；
- 真实双机 ND45/46/47、断电/弱网/满盘/EIO、Windows/macOS、附件 25 容量与独立实现证据（未执行统一 `NOT_RUN`，保留失败/超时原始分母）；
- 安全评审、许可证/默认特性/平台与体积影响评估（新增依赖需说明）。

## 5. 可逆退出

本文件仅提案，不改变协议/运行时/数据库；删除本 ADR、`evidence/HOST-37*` 与 `WORK.md` 对应记录即可回退。未来若评审通过并实现适配器，必须可独立关闭；关闭后仍保留本地只读查询、审计导出和未完成任务状态，不直接回滚数据库、不复用旧代次。

## 6. 与既有文档关系

- `docs/contracts/hosting-platform-remote-control-contract.md` 仍为 `DRAFT_NOT_FROZEN`，其第 10 节记录的相关跨机内容缺口由本提案展开；
- `openspec/changes/m1-hosting-grant/tasks.md` 的 2.2/2.3/2.4/3.1 保持未勾选；真实跨机 HOSTING ND 仍 `BLOCKED/NOT_RUN`，直到评审批准并另有实现/验证卡。

## 7. HOST-38 评审修订结论（Phase 0 边界与处置）

评审记录见 `openspec/changes/m1-hosting-grant/cross-machine-contract-review.md`（仓库内 AI 角色评审，非外部人工安全审计）。结论为 `APPROVED_FOR_PHASE0_IMPLEMENTATION`，整体状态仍 `PROPOSED_NOT_FROZEN`，`docs/contracts/hosting-platform-remote-control-contract.md` 仍 `DRAFT_NOT_FROZEN`：

- **Phase 0（HOST-39，批准准备实施）**：只实现 transport-neutral 逻辑契约模型与纯校验（协议版本、请求/响应逻辑结构、主体/租户/代次/期限/结果分类、结果未知不得成功、旧 generation/writer 拒绝、`old_writer_isolated` 证明要求）；不新增网络监听、wire 编码、协议 crate 改动、SQLite schema 迁移或 UI；保持远程控制 `NOT_FROZEN`。
- **成员授权来源（F1 处置）**：Phase 0 逻辑字段以提供方本机权威群成员记录（active 成员、endpoint_id、群 epoch/加入代次）与既有三层 hosting grant 交集为授权依据；成员用 endpoint TLS 身份认证；不实现自动跨节点名册复制、不凭昵称/IP、不借平台代签。名册跨机同步另立卡评审。
- **replay 持久化（F2 处置）**：逻辑字段与校验可先实现；持久幂等/防重放表、`hosting.sqlite` schema 显式迁移与时钟回拨/备份恢复单调性拆到 HOST-41；HOST-41 通过前不得开启任何远程传输。
- **wire/传输（F3 处置）**：独立 wire 契约附录与纯 codec 拆到 HOST-40，不得修改 r2 帧/ALPN/`Envelope`/X101；当前不实现、默认关闭。
- **状态映射（F5 处置）**：D05-51～54 的“准备中/待核实/来源失联/许可过期/授权停止/部分待核实”必须由逻辑结果分类/固定原因码表达；传输完成不得替代会员本地 `SAVED`，结果未知不得显示成功；撤销/停用不显示“全部删除”。
- **阶段化卡片（F6 处置）**：HOST-39 Phase 0 → HOST-40 wire codec → HOST-41 replay/schema → HOST-42 远程只读平台运营 → HOST-43 会员取件 ND45 → HOST-44 协传 ND46/47 与真实限速 ND42 → HOST-45 外部存储 ND39 → HOST-46 平台远程写/接管/租约回收独立审批；每卡独立先写红灯测试、负向/恢复验证、证据与回退；HOST-40+ 仍 `NOT_RUN` 并需对应修订评审，平台远程写/接管需**独立审批**模型。

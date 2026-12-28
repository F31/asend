# HOST-40 跨机托管独立 wire 契约与 Phase 1 纯 codec（草案）

- 日期：2026-12-27
- 状态：**PROPOSED_NOT_FROZEN**（整体契约仍未冻结；仅 Phase 1 纯 codec 获 `APPROVED_FOR_PURE_CODEC_ONLY` 评审范围；传输/监听/ALPN 绑定未实施且 `NOT_RUN`）
- 关联：`docs/adr/ADR-011-hosting-cross-machine-contract-proposal.md`、`openspec/changes/m1-hosting-grant/cross-machine-contract-review.md`、HOST-39 逻辑模型 `crates/asend-kernel/src/hosting_remote.rs`
- 实现位置：`crates/asend-kernel/src/hosting_wire.rs` 纯字节编解码模块（Phase 1 仅编解码宿主逻辑请求/响应，不含任何网络/监听/TLS/认证/状态访问）

## 1. 隔离边界（不修改 r2 / X101）

- 本 wire 是未来独立托管通道的候选帧格式，**不是**原生 r2 帧/ALPN/`Envelope` 扩展，也不把 X101 行为模型发布为线上能力；r2 `asend-protocol` crate 不引入 `hosting_wire`/`HostingWire`；
- 传输绑定候选为独立显式 opt-in 默认关闭的 TLS 监听与专用 ALPN `asend-hosting/1`（运营/内容可分子协议），但该绑定、mTLS 握手、端口/防火墙、会话与限流均 **NOT_RUN**，本文件与 codec 不新增监听或网络入口；
- 不新增外部依赖、无 serde 参与 wire 编解码、无文件/数据库/环境变量访问；Phase 0 逻辑校验与 Phase 1 codec 均不代替 HOST-41 持久 replay/幂等与 HOST-42+ 传输；
- 逻辑请求/响应先经 HOST-39 `validate_hosting_remote_request`/`validate_hosting_remote_response` 校验；codec 只负责严格规范化解析/编码，不做授权、幂等或结果判断。

## 2. 帧格式与规范编码

- 帧 = 4 字节大端无符号总长度前缀 N（仅计算 body 字节数，不含前缀）+ N 字节 body；
- 最大 body 长度 `MAX_HOSTING_WIRE_FRAME = 16384`（16384 字节）；N=0 拒绝；前缀不足/截断/尾随字节/超限全部拒绝；
- body 为规范 canonically 编码的字段序列：每字段依次为 1 字节字段号（1..255，0 拒绝）、1 字节 wire type、值；字段号必须**严格递增**（canonical），重复或乱序拒绝；未知字段号拒绝；必须有全部必需字段；
- wire type 表：
  - `1` = u8（1 字节）
  - `2` = u16（2 字节大端）
  - `3` = u64（8 字节大端）
  - `4` = bool（1 字节，仅 0 或 1，其他拒绝）
  - `5` = bytes16（16 字节）
  - `6` = bytes32（32 字节；Subject 编码为 domain16 || peer16）
  - `7` = string（2 字节大端长度 L + L 字节 UTF-8；L > 1024 拒绝，非法 UTF-8 拒绝）
  - `8` = payload（2 字节大端长度 L + L 字节 UTF-8；L > 12000 拒绝，非法 UTF-8 拒绝；仅用于响应公开摘要/事件，禁止正文/密钥/路径/`storage_ref`）
- 字符串最大 `MAX_HOSTING_WIRE_STRING_LEN = 1024`；所有变长字段读取前先做剩余长度与上限检查，禁止越界/预分配放大；
- 协议版本字段必须为 `1`，否则编码/解码返回 `UnsupportedVersion`。

### 2.1 请求字段表（`HostingRemoteRequest`）

| 字段号 | 名称 | wire type | 必需 | 说明 |
|---|---|---|---|---|
| 1 | protocol_version | u16 | 是 | 必须为 1 |
| 2 | channel | u8 | 是 | 1=platform_ops，2=member_content |
| 3 | request_id | bytes16 | 是 | 非零由逻辑校验检查 |
| 4 | operation_id | string | 是 | 与请求摘要绑定，幂等键 |
| 5 | request_digest | bytes32 | 是 | 请求不可变摘要 |
| 6 | tenant_id | bytes16 | 是 | 租户隔离 |
| 7 | service_subject | bytes32 | 否 | 缺失表示无平台服务主体 |
| 8 | instance_generation | u64 | 是 | 当前实例代次 |
| 9 | caller_subject | bytes32 | 是 | 调用者 domain/peer |
| 10 | caller_endpoint_id | bytes32 | 是 | 调用者端点 |
| 11 | caller_group_id | bytes16 | 否 | 会员群 |
| 12 | caller_group_epoch | u64 | 否 | 会员群代次/加入代次 |
| 13 | action | u8 | 是 | 1..11，见下表 |
| 14 | target_object_id | bytes16 | 否 | 对象公开 ID |
| 15 | target_assignment_id | bytes16 | 否 | 分配公开 ID |
| 16 | target_lease_id | bytes16 | 否 | 租约公开 ID |
| 17 | target_contribution_id | bytes16 | 否 | 协传公开 ID |
| 18 | expected_revision | u64 | 否 | 乐观并发 revision |
| 19 | writer_generation | u64 | 否 | 单写代次 |
| 20 | deadline_ms | u64 | 是 | 请求处理截止时间 |
| 21 | expires_at_ms | u64 | 是 | 授权/对象到期时间 |
| 22 | replay_nonce | bytes16 | 是 | 防重放字段（持久状态 HOST-41） |
| 23 | old_writer_isolated | bool | 否 | 接管前旧主隔离证明 |
| 24 | device_owner_consent | bool | 否 | 成员协传显式设备所有者同意（HOST-44） |
| 25 | byte_count | u64 | 否 | 成员协传上传字节计数（HOST-44） |
| 26 | max_bandwidth_bps | u64 | 否 | 成员协传申请带宽上限 bps（HOST-44） |

动作编码：1 PlatformStatusRead、2 PlatformEventsRead、3 PlatformExportRead、4 PlatformLeaseRecovery、5 PlatformForceTakeover、6 PlatformRemoteWrite、7 MemberObjectStatus、8 MemberRetrieve、9 ContributionEnable、10 ContributionUpload、11 ContributionStop。

### 2.2 响应字段表（`HostingRemoteResponse`）

| 字段号 | 名称 | wire type | 必需 | 说明 |
|---|---|---|---|---|
| 1 | protocol_version | u16 | 是 | 必须为 1 |
| 2 | request_id | bytes16 | 是 | 对应请求 |
| 3 | operation_id | string | 是 | 幂等键 |
| 4 | result | u8 | 是 | 1 success、2 rejected、3 conflict、4 unknown、5 unavailable |
| 5 | result_code | string | 是 | 固定结果码，不含敏感内容 |
| 6 | revision | u64 | 否 | 权威 revision |
| 7 | state | string | 否 | 公开状态 |
| 8 | authoritative_query_required | bool | 是 | 未知结果必须为 true |
| 9 | public_payload | payload（type 8） | 否 | 仅公开摘要 JSON/事件；u16 长度上限 12000 字节、UTF-8；不含正文/密钥/路径/`storage_ref`（HOST-42 增补） |

- 结果分类与 unknown 语义沿用 HOST-39：unknown 响应固定 `HOSTING_RESULT_UNKNOWN`、`authoritative_query_required=true`，`is_success()==false`；成功响应必须带非零 revision/非空 state；逻辑响应校验不通过的结果不能伪装成功。

### 2.3 编解码错误（固定拒绝）

`MissingLengthPrefix`、`ZeroLength`、`FrameTooLarge`、`Truncated`、`TrailingBytes`、`UnsupportedVersion`、`UnknownField`、`OutOfOrderField`、`WrongWireType`、`MissingField`、`InvalidFieldValue`、`InvalidUtf8`、`FieldTooLarge`。错误不包含正文/密钥/路径/环境信息。

## 3. 固定向量与测试

- 独立按字段布局生成的 golden hex 向量（最小请求与 unknown 响应）见 `crates/asend-kernel/tests/hosting_wire_codec.rs::golden_vectors_match_independent_field_layout`；
- 负向向量覆盖：前缀不足/零长度/超限/截断/尾随字节、未知字段、重复乱序字段、缺失字段、错误 wire type、未知版本、非法 bool/枚举值、非法 UTF-8、超长字符串；
- 范围守卫 `crates/asend-core/tests/architecture.rs::hosting_wire_codec_stays_pure_and_unwired` 禁止 codec 出现网络/TLS/异步/SQLite/文件系统/serde/协议 crate 注入，并检查 r2 `asend-protocol` 源码不含 `hosting_wire`/`HostingWire`。

## 3.1 HOST-42 增补（响应公开载荷）

- 响应新增可选字段 9 `public_payload`（type 8 payload，u16 长度上限 12000、UTF-8）；用于只读平台运营公开 JSON/事件，禁止正文/密钥/路径/`storage_ref`；
- 字段缺省时既有 golden 向量与帧字节不变；HOST-42 远程通道默认关闭、专用 ALPN `asend-hosting/1`、mTLS 固定端点，未修改 r2。

## 4. HOST-40 评审记录（纯 codec 范围）

- 评审结论：**APPROVED_FOR_PURE_CODEC_ONLY**（仓库内 AI 角色/边界评审，非外部安全审计）。只批准纯字节 codec 与固定向量/负向测试；
- 未批准且保持 `NOT_RUN`：mTLS/证书轮换/端点固定、ALPN `asend-hosting/1` 监听与端口配置、会话/背压/并发/在途字节上限、持久 replay（HOST-41）、真实远程只读平台运营（HOST-42）、会员取件/协传（HOST-43/44）、外部存储/限速（HOST-45）、平台远程写/接管独立审批（HOST-46）；
- 整体 ADR-011 与远程控制契约仍 `PROPOSED_NOT_FROZEN` / `DRAFT_NOT_FROZEN`；真实跨机 HOSTING ND06～ND47 与附件25仍 `BLOCKED/NOT_RUN`；`tasks.md` 2.2/2.3/2.4/3.1 保持未勾选。

## 5. 可逆退出

删除本文件、`crates/asend-kernel/src/hosting_wire.rs`、`crates/asend-kernel/tests/hosting_wire_codec.rs`、`evidence/HOST-40*` 与 `WORK.md` 记录，并还原 kernel `lib.rs` 导出与 architecture 守卫即可回退；不改 r2 协议、数据库、schema、历史证据或 `evidence/UI-GUIDE-01/`。

## 3.2 HOST-43 增补（会员取件内容流帧）

- 会员取件先交换既有逻辑请求/响应（`MemberRetrieve` 响应 `public_payload` 仅元数据，固定 `member_saved=false`/`FILE_COMMIT_BARRIER_REQUIRED`），随后同一 mTLS 连接发送独立内容帧：
  - 4 字节大端长度前缀 + body；最大 `MAX_HOSTING_CONTENT_FRAME = 65536 + 1 + 16 + 8 + 4 + 32 = 65597`；
  - body 首字节 kind：`1` = chunk（object_id 16 + offset u64 + data_len u32 + digest 32 + data 1..=65536），`2` = end（object_id 16 + final_digest 32）；
  - 未知 kind/长度不符/零块/超上限拒绝；客户端校验偏移连续、逐块 blake3 摘要、结束帧摘要、总字节数与最终 `compute_final_digest(manifest_id, [blake3(bytes)])`；
- 内容帧不进入请求/响应 public payload，不修改 r2/X101；仍为 `PROPOSED_NOT_FROZEN` 纯内容流编解码，传输安全评审/真实双机 ND45 仍 `NOT_RUN`。

## 3.3 HOST-44 增补（成员协传控制/计数请求字段）

- 请求字段新增可选 24 `device_owner_consent`（bool，显式设备所有者同意）、25 `byte_count`（u64，成员协传上传字节计数）、26 `max_bandwidth_bps`（u64，协传带宽上限）；字段缺省时既有 golden 向量字节不变；
- 控制/计数请求经 mTLS + 群成员 endpoint 绑定校验，响应公开摘要；实际贡献字节内容流/去重存储/多源分发仍未实现并 `NOT_RUN`。

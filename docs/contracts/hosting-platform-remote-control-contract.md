# 平台托管远程控制面契约（草案，未冻结）

- 日期：2026-12-26
- 状态：**DRAFT_NOT_FROZEN**
- 关联：`docs/adr/ADR-006-hosting-grant-boundaries.md`、`docs/adr/ADR-007-hosting-remote-control.md`、`openspec/changes/m1-hosting-grant/implementation-plan.md` HOST-09
- 实现状态：**NOT_RUN**（本文件只冻结待评审的问题清单与最低边界，不实现远程传输、不修改原生协议）

## 1. 范围与默认关闭

本契约面向未来平台运营方远程访问受管托管节点的控制面。当前 HOST-01～HOST-09 只证明本地/受控本机进程的领域、SQLite、授权、租约、配额、撤销与 CLI/审计闭环；真实远程平台节点、跨机公网、独立平台进程、独立实现与容量演练保持 `NOT_RUN`。

硬约束：

1. **默认关闭**：远程平台控制面不得在默认配置、环境变量或文件配置中隐式开启；必须显式类型化配置、独立评审并冻结契约后才能新增适配器。
2. **不修改既有协议**：不得向原生 `r2` 帧/ALPN/`Envelope` 自由字段注入托管命令；不得把隔离行为模型 `X101` 直接发布为线上兼容能力；不得将 loopback token 当作远程认证或将本机回环 HTTP 暴露到公网。
3. **独立服务主体**：平台节点使用独立 `service_subject`（domain/peer、TLS 端点、`instance_generation`），绑定唯一 `tenant_id` 与数据位置；服务主体不是群主、群管理员或设备所有者，不持有、复用或代理群主登录态、私钥、操作令牌或用户许可。
4. **不绕过用户 grant**：平台运营访问必须经过 `device_allow + group_delegation + runtime_permit` 交集与租约/代次校验；不能绕过用户 grant 读取内容正文（content bytes）、密钥或本地文件。
5. **只读/审计先于写操作**：HOST-09 只实现本地 CLI 只读运营状态、租户隔离审计与只读导出；远程写操作、强制接管、租约回收必须有独立审批与审计路径，当前未实现并保持拒绝/`NOT_RUN`。

## 2. 参与者与信任边界

| 参与者 | 身份 | 允许 | 禁止 |
|---|---|---|---|
| 设备所有者 | 用户设备主体/端点 | 签发/撤销 `device_allow` | 被平台主体冒用 |
| 群操作者 | 当前群活跃成员 | 发起群委派、许可、分配撤销/清理（本机受控） | 借给平台服务主体 |
| 平台服务主体 | 独立 `service_subject` + `tenant_id` | 同租户只读状态/配额/租约/审计摘要 | 群主/设备所有者动作、跨租户读取、内容正文读取 |
| 平台运营人员 | 待独立审批模型定义 | 经授权只读观测 | 绕过 grant、静默接管、复用 loopback token |
| 系统过期扫描 | 本机系统 actor | 到期标记与冻结租约 | 静默复活旧代次 |

## 3. 传输与认证（待冻结，NOT_RUN）

在任何远程实现前必须评审并冻结：

- 双向 TLS（mTLS）身份、端点固定、绑定建档/撤销与平台服务主体证书轮换；
- 专用协议通道/ALPN 或独立控制端口，明确与既有 `r2` ALPN 的隔离；不得复用 loopback token；
- 平台 `service_subject`、TLS 端点指纹、`instance_generation`、`tenant_id` 的绑定与校验顺序；
- 请求/响应完整性、防重放（nonce/期限/序列或等价机制）、最大帧/体积上限与背压；
- 失败分类：网络超时返回结果未知，不能当作成功；未知结果必须走权威查询。

## 4. 逻辑请求/响应字段（仅逻辑模型，wire 编码未定义）

未来远程请求至少需要：

- `protocol_version`、`request_id`、`operation_id`（幂等键与请求摘要绑定）；
- `tenant_id`、`service_subject`、`instance_generation`；
- 目标 `node_id`、`group_id`、`grant_id`/`assignment_id`/`lease_id` 等公开标识；
- `action`、`revision`、`writer_generation`、`deadline_ms`/`expires_at_ms`、防重放字段；
- 只读查询过滤（租户/状态/游标）与严格分页上限。

未来响应至少需要：

- 结果分类（成功/拒绝/冲突/未知/不可用）、固定 `result_code`、权威 `revision`/`state`；
- 公开状态、配额、租约到期/代次、审计摘要与公开 ID；
- 取件路径必须明确返回 `member_saved=false` 与保存屏障 `FILE_COMMIT_BARRIER_REQUIRED`，不能因平台存在推断会员端已 `SAVED`。

任何字段冻结前不得写入 `r2` 帧、`Envelope` 文本或 `X101` 线上能力。

## 5. 幂等、replay、版本与时钟

- `operation_id` 与不可变请求摘要绑定；同 ID 同内容可重放返回原结果，同 ID 异内容拒绝 `OPERATION_CONFLICT`；
- 每次动作重新核验 tenant、服务主体、grant scope、期限、撤销状态、`revision`、`writer_generation`、`instance_generation`；
- 旧代次/旧实例/旧租约写入必须拒绝；`activate_hosting_lease` 必须显式证明 `old_writer_isolated=true` 才可切换，无法证明保持 `HOSTING_TAKEOVER_BLOCKED`/`BLOCKED`；
- 响应丢失后状态未知不得双边解冻或自动重试成成功，必须权威查询；
- 时钟回拨不能放宽 revision/代次/防重放约束；期限与时钟偏差策略需冻结。

## 6. 租户隔离与审计

- 所有节点、grant、assignment、lease、object、replica、event、health 查询按 `tenant_id` 过滤；跨租户引用/查询显式返回 `HOSTING_TENANT_MISMATCH`；
- 平台运营只读查询要求显式启用平台配置、租户匹配且调用者为配置的独立 `service_subject`，否则 `HOSTING_PLATFORM_OPERATOR_UNAUTHORIZED`/`HOSTING_PLATFORM_DISABLED`；
- 平台租户事件记录 `service_subject` 与 `tenant_id`；本地平台运营 CLI 的只读状态/事件查看记录 `PLATFORM_STATUS_READ`/`PLATFORM_EVENTS_READ` 审计事件；
- 只读导出（`platform-export`）不写数据库，不包含内容正文（content bytes）、密钥、口令、令牌、剪贴板、完整敏感路径或内部存储引用 `storage_ref`；
- 日志/证据只保留公开标识、状态、结果码、运行号与审计摘要；
- 内容读取仍走用户 grant/租约/群成员授权；平台只读视图不读取 `hosting-objects` 字节；
- 运维排障、强制接管、租约回收必须新增独立审批/审计记录与权限模型，不能借用群主或设备所有者身份；当前未实现并保持拒绝。

## 7. 错误码（现有本地契约，远程映射待冻结）

- `HOSTING_PLATFORM_DISABLED`：平台模式未显式启用；
- `HOSTING_TENANT_MISMATCH`：跨租户/错租户；
- `HOSTING_PLATFORM_OPERATOR_UNAUTHORIZED`：非配置独立服务主体；
- `HOSTING_PLATFORM_SERVICE_SUBJECT_MISMATCH`：平台节点主体不匹配或复用所有者身份；
- `HOSTING_PLATFORM_SERVICE_SUBJECT_FORBIDDEN`：服务主体尝试群主/设备所有者动作；
- `HOSTING_NOT_AUTHORIZED` / `HOSTING_GRANT_REVOKED` / `HOSTING_GRANT_EXPIRED` / `HOSTING_SCOPE_EMPTY`：授权链拒绝；
- `HOSTING_TAKEOVER_BLOCKED` / `HOSTING_LEASE_CONFLICT` / `HOSTING_LEASE_EXPIRED` / `HOSTING_GENERATION_STALE`：租约/代次拒绝；
- `HOSTING_VERSION_CONFLICT` / `OPERATION_CONFLICT`：revision/幂等冲突；
- 结果未知必须有独立错误/分类，不得映射为成功。

## 8. 冻结前检查清单（全部需评审，当前 NOT_RUN）

- [ ] 独立控制面 ADR/契约评审通过，明确 wire 编码与版本协商；
- [ ] mTLS/端点固定/撤销/证书轮换与独立实现负向样本；
- [ ] 跨租户隔离、服务主体不持群主凭据、防重放/时钟偏差测试；
- [ ] 实时远程只读状态/审计导出与内容正文不可访问证明；
- [ ] 独立审批/审计的运维排障/接管路径设计；
- [ ] 真实双机、断电、弱网、满盘、Windows/macOS、时钟回拨/休眠等证据（未执行统一 `NOT_RUN`）；
- [ ] 默认关闭与回退演练：关闭平台配置后保留只读审计导出，旧版本无法理解 `hosting.sqlite` 时只读隔离。

## 9. 可逆退出

本契约文档本身不改变任何协议/运行时；删除本文件与相关证据/记录即可回退到 ADR-006/007 边界。未来远程适配器必须可独立关闭，关闭后仍保留本地只读查询、审计导出与未完成任务状态，不回滚数据库、不复用旧代次。

## 10. 相关但独立的跨机内容契约缺口（HOST-36 记录，待立项评审，状态仍 DRAFT_NOT_FROZEN）

本草案只覆盖平台运营方对受管节点的远程只读/控制访问；真实双机 files101（ND45/ND46/ND47）涉及的**会员端跨机从托管源取件与成员协传网络传输**不在本草案已定义范围内，必须另行立项并冻结（不得借用本草案或 r2 自由字段直接实现）：

- 会员端向托管节点申请对象清单/取件票据、鉴权交集、revision/generation/撤销复核与结果未知对账；
- 托管对象字节向会员端分发的通道与现有文件提交屏障的衔接：必须仍由会员端真实落盘并返回 `SAVED`/`saved_evidence`，不得因托管节点/平台存在推断会员已保存；
- 成员协传上传/停用/到期在跨机节点的停发时序、字节分账、审计与本地个人原件保留；
- 外部对象存储/CDN/跨地域严格撤销传播（ND39）与真实限速分发（ND42）的独立适配器契约；
- 冻结前完成独立实现负向样本、真实双机/断电/弱网/容量证据与安全评审；未冻结前真实跨机托管验收保持 `BLOCKED/NOT_RUN`，不得以模型或本机回环冒充通过。

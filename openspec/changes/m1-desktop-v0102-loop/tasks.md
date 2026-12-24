## D0 契约与只读桥接（首个切片）
- [x] D0.1 16 页原型/PDF 与当前能力映射、缺口与纵向任务计划（docs/asend_V0.10.2_桌面端_闭环开发计划.md）
- [x] D0.2 `asend-desktop serve` loopback HTTP 桥接、静态资源、`/api/snapshot`、安全头、非 loopback 拒绝
- [x] D0.3 静态前端壳（侧栏/列表/详情、显式刷新、连接/错误态、仅元数据）
- [x] D0.4 HTTP API/静态资源/CSP/无正文/404/拒绝测试

## D1 桌面后端 API 层
- [x] D1.1 版本化 JSON 契约与统一错误码（/api/v1/snapshot + error.code/message；旧 /api/snapshot 兼容）
- [x] D1.2 只读快照分页/游标与状态元数据（limit 1..=100、hex cursor、next_cursor、generated_ms/account_generation/policy_version/service_state=unknown）
- [x] D1.3a 本机会话令牌/Origin/Host/CSRF 校验与防 DNS rebinding（启动32字节随机令牌注入同源HTML；API需X-Asend-Token；Host须匹配本机loopback+端口；非GET需令牌+同源Origin；无写路由时认证后405）
- [x] D1.3b 写动作权限复核（当前首个动作：提交前重新校验会话令牌/同源Origin、数据目录与目标文件可写；后续群成员等域权限随 D3.5 接入）
- [x] D1.4 桌面桥接复用 NodeRuntime/核心会话/发送/配对，不重复协议状态机（NodeRuntime+handle_message D4.1、PairingChannel D3.1b、send_envelope POST /api/v1/messages/send 均复用核心；真实回环双运行时发送/回执测试通过）

## D2 只读页面投影（未开始）
- [x] D2.1 INBOX 会话/筛选/未读/草稿分离投影（core sanitized_messages 从投递元数据解出会话/类型/方向且无正文；GET /api/v1/inbox?filter=all|unread 分组未读计数、drafts独立不随筛选清空；POST /api/v1/inbox/read 本地已读标记幂等/冲突/仅收件消息，desktop-inbox.json原子持久化；不发送已读回执）
- [x] D2.1b 真实会话模型与历史正文：核心新增 conversations/conversation_participants/message_reads，稳定 conversation_id 由创建会话生成不再由 operation_id 派生；POST /api/v1/conversations、GET /api/v1/conversations/{id}/messages 分页正文；/api/v1/inbox 返回会话摘要、参与者与 last_message；/api/v1/inbox/read 使用核心本机已读表；前端选中会话加载历史正文、发送携带 conversation_id、设备选择先创建会话；测试覆盖稳定 ID/连续消息/历史/已读/冲突；186测试与前端契约通过
- [x] D2.1c 会话详情与部分会话级资料：GET /api/v1/conversations/{id} 返回参与者+端点绑定状态+生成头像种子+群成员权限投影+会话范围公告/文件不可用声明；公告支持可选 conversation_id 作用域；前端会话信息栏显示群成员/公告/文件未接入；桌面详情负向/404 测试与前端契约通过；共享文件/联系人资料模型未完成
- [x] D2.1d 共享文件会话关联：files.rs transfers 增 conversation_id；FileManager::set_transfer_conversation 绑定/拒绝零ID；sanitized_transfers 含 conversation_id；GET /api/v1/conversations/{id} 返回该会话共享文件摘要（state=available/items）与 conversation_files=true；文件列表含 conversation_id；核心 files_summary 与桌面详情/前端契约断言通过
- [x] D2.1e 会话历史分页 UI：消息时间线上方新增“加载更早消息”，loadHistory 保存 has_more/next，loadOlderMessages 携带 before_ms/before_id 请求并前插旧页、保持滚动位置；前端契约测试覆盖 has_more 显示、点击前插、无更多隐藏；186测试/静态UI通过
- [x] D2.1f 公告会话选择器与文件会话绑定接口：公告表单新增可选会话ID（32hex校验）、发布body携带conversation_id、公告卡片显示会话范围；新增 POST /api/v1/files/conversation 绑定/解绑文件任务会话（校验会话存在、transfer_id存在、写权限，404 FILE_NOT_FOUND）；桌面快照与前端契约测试覆盖；共享文件真实运行时自动绑定/联系人头像资料/真实浏览器复验未完成
- [x] D2.1g 本地联系人备注与生成头像：desktop-contacts.json 原子持久化（锁/只读保护/损坏校验/回滚），PUT /api/v1/contacts/{domain}/{peer} 保存或清除本地备注（1..64字符），会话摘要/详情 participant 返回 display_name、name_trusted=false、generated initials/seed；前端会话标题优先本地备注，详情侧栏显示成员并支持保存备注；contact_profiles capability=true；桌面快照与前端契约测试覆盖；未做远端可信资料/上传头像与真实浏览器复验
- [x] D2.1h 公告表单“填入当前会话”显式按钮：从当前选中会话复制 conversation_id 到可选会话字段，不覆盖用户已有输入；未选会话提示错误；前端契约测试覆盖；文件运行时自动事件与真实双机复验仍待完成
- [x] D2.1i 文件中心会话绑定 UI：文件卡片显示绑定会话或未绑定；提供“绑定当前会话/解绑会话”按钮调用 POST /api/v1/files/conversation 并刷新状态；前端契约覆盖未绑定→绑定当前会话→显示会话 ID；文件运行时自动绑定 offer 与文件事件仍待协议/运行时集成
- [x] D2.1j 文件引用消息解析与会话预绑定基础：core 新增 parse_resource_reference（kind=5/application/vnd.asend.resource/16字节transfer_id/delivery=3/file_v1+resource_ref_v1/非零校验）与 transfer_conversation_links（offer 创建前先关联、创建 offer 自动写入、显式绑定同步 link、旧 files.sqlite conversation_id 列迁移、只读摘要兼容缺列）；NodeSessionEvent::Envelope 携带 resource_reference，桌面接收事件自动 associate_conversation；历史 API 对资源引用返回 resource_transfer_id 且 text=null，前端显示“文件引用”不渲染原始字节；core 新增测试，187 测试通过；限制：桌面运行时仍未声明 file_v1/resource_ref_v1，真实网络资源引用/文件运行时事件未端到端验证（等待文件业务运行时）
- [x] D2.1k 会话级持久化草稿：core 新增 conversation_drafts 表与 set_conversation_draft/list_conversation_drafts（会话存在校验、4096字节上限、空文本清除、稳定 draft_id、按更新时间排序）；PUT /api/v1/conversations/{id}/draft 写权限/格式/404/超限校验；inbox drafts 改读 messages.db（draft_source=messages.db，旧 desktop-inbox.json drafts 不再投影）；前端按会话隔离内存+持久化草稿，输入400ms防抖自动保存、切换会话立即刷新保存、发送成功清除、加载收件箱恢复服务端草稿；核心/桌面/前端契约覆盖，188测试通过
- [x] D2.2 DIRECTORY 主体/端点/能力状态投影（GET /api/v1/directory 从 bindings.json 投影 Active/Pending/Expired 端点与撤销端点，名称显式 null/未验证，无在线状态；联系人/群组/助手/应用/附近分区显式 unavailable/NOT_IMPLEMENTED）
- [x] D2.3 DEVICES relay/同步设置只读投影（GET /api/v1/devices：relay 与 sync 显式 unavailable/NOT_IMPLEMENTED、items空、缺条件列表、能力全false；不显示模拟成功/不监听剪贴板）
- [x] D2.4 ALERTS/AUDIO 通知与声音设置读模型（GET /api/v1/preferences 默认值/修订号/10类提示音）
- [x] D2.5 FILES 文件任务/检查点/证据状态读模型（core FileManager::sanitized_transfers 只读 files.sqlite；GET /api/v1/files 投影状态/文件数/字节/检查点/最终摘要/保存证据，saved_evidence 仅 SAVED 且有32字节 final_digest；不暴露路径；暂停继续能力 false）
- [x] D2.6 ASSISTANT 草稿/引用/失权隐藏读模型（GET /api/v1/assistant 读取 desktop-assistant.json 草稿/声明/引用；仅全部引用匹配当前公告版本才显示内容，否则计入 hidden_drafts 且不返回内容；provider_state=local_deterministic_core_assist、能力标志随 D3.7 接入变为 true）
- [x] D2.7 HOSTING/RECOVERY 未实现/缺条件/健康投影（GET /api/v1/hosting 与 /api/v1/recovery：available=false、state=unavailable、reason_code=NOT_IMPLEMENTED、缺失条件列表、items空、不承诺自动接管）

## D3 显式动作闭环（未开始，复用核心状态机/回执）
- [x] D3.1a CONNECT 配对码预览/校验与本地邀请码生成（POST /api/v1/connect/preview 解析 PairCode 并显式 preview_only/network_pairing=false；POST /api/v1/connect/invite 生成含本地身份端点的邀请码；不建立网络会话）
- [x] D3.1b CONNECT 真实配对监听/连接会话与显式双向核验（POST /api/v1/connect/session/start 监听/连接 TLS PairingChannel + 码交换，返回本机码/对端码预览；/confirm 显式提交对端码并核验，Confirmed 后 pending 绑定落盘；/cancel；真实回环双桌面测试通过；二维码图像/相机扫描与局域网平台待 D3.1c）
- [ ] D3.1c CONNECT 二维码图像渲染/相机扫描/真实局域网与平台验收（NOT_RUN）
- [x] D3.2 DEVICES 接力发送/接收/显式复制/忽略/去重防回传（POST /api/v1/relay/send 复用 send_envelope 发送 text/link/command；接收运行时记录 pending_confirmation、按 message_id 去重、不自动复制/执行/打开；POST /{id}/copy|ignore 显式确认并幂等/状态冲突；desktop-relay.json 原子持久化；回环双运行时测试）
- [x] D3.3 ALERTS/AUDIO 偏好持久化与通知不等于已读（PUT /api/v1/preferences，base_revision幂等重试/409冲突，原子临时文件+fsync+rename；不改消息/投递计数）
- [x] D3.4 NOTICES 公告版本/确认/更正/待核实/幂等（GET/POST /api/v1/notices、POST /{id}/ack、GET /operations/{op}；更正重新待确认；操作键幂等/冲突；原子持久化 desktop-notices.json）
- [x] D3.5 MEMBERS 权限变更/生效值/版本冲突/失权重核（core list_groups；GET/PUT /api/v1/members：按成员规则/到期/撤销计算生效值，撤销成员禁止提交409 MEMBER_REVOKED，base_version冲突409，操作键幂等/冲突，desktop-members.json原子持久化）
- [x] D3.6 FILES 暂停/继续/恢复核权/保存证据（POST /api/v1/files/{pause,resume}：写前权限复核、定位唯一 transfer key、核心 pause_on_disconnect / resume_at_on+accept_resume_on 控制面检查点，操作键幂等/冲突，desktop-files.json 持久化；保存证据仍按 SAVED+32字节digest 只读投影；真实数据传输仍需对端）
- [x] D3.7 ASSISTANT 草稿/引用再核权/转公告/临时结果清理（POST /api/v1/assistant/drafts 用核心 assist 从当前公告生成引用草稿；/{id}/confirm 显式确认并复核引用版本；/{id}/publish-notice 仅已确认草稿可转公告且复核来源；/{id}/discard 清理；操作键幂等/冲突，来源变更409 SOURCE_CHANGED，草稿/操作原子持久化）
- [ ] D3.8 HOSTING/RECOVERY 托管与恢复动作（受后续阶段门禁）

## D4 运行时接入与跨端（未开始）
- [x] D4.1 桌面后端托管/管理 NodeRuntime 身份/绑定/监听/信任/关机（GET/POST /api/v1/runtime*：启动/停止 NodeRuntime、自动生成/加载身份、绑定加载保存、信任/撤销仅在停止时写入、监听回环/配置、关停排空与绑定保存；真实双机接受/关闭证据 NOT_RUN）
- [x] D4.1b 桌面消息发送本地 5s 超时与原键重试（静默对端返回 409 SEND_FAILED/SEND_TIMEOUT 不写操作；核心 MessageStore::delivery_created_ms 查询既有 created_ms，同 operation_id 重试复用时间戳避免 ID_CONFLICT 并成功投递；回环静默监听+重试测试覆盖）
- [x] D4.1c 普通消息发送连接失败本地自动重试一次（仅 CONNECT 失败等 250ms 同 envelope 重试一次；超时不重试；回环停 B 延迟重启后发送成功测试覆盖）
- [x] D4.2a 设备接力真实回环投递/目标显式确认/拒绝自动执行/去重（双运行时 delivery=3、接收 pending_confirmation、命令 executable=false、copy/ignore 不自动执行/打开）
- [x] D4.2b1 DEVICES 同步设置持久化与清空本地记录（GET/POST /api/v1/relay/settings：manual/quick/auto、授权端点列表、到期、版本冲突/幂等、auto 必须有授权端点且不监听剪贴板；POST /api/v1/relay/clear 仅清本地记录、保留对端内容；桌面-relay-settings.json 原子持久化）
- [x] D4.2b2a 设备接力本地离线失败记录与待确认过期禁用（发送连接失败记 outgoing failed/failed_reason；incoming pending 300s 过期显示 expired、copy/ignore 409 RELAY_EXPIRED 并持久化过期；回环测试覆盖）
- [x] D4.2b2c 真实双机桌面接力（WSL desktop serve/runtime ↔ Windows desktop serve/runtime）：两端本地 API 编排、Windows runtime 监听 0.0.0.0:49311、本机 relay/send → delivered；Windows 收到 pending_confirmation/requires_explicit_action=true/executable=false，显式 ignore 后 state=ignored；证据见 evidence/desktop-v0102-real-dual-relay-001.md
- [x] D4.2b2d 真实 Windows 浏览器接力 UI 验收：Edge/Chrome 打开 Windows serve UI，刷新看到 incoming relay；点击复制后粘贴内容与正文一致，后端 state=copied/confirmation=copied；点击忽略后后端 state=ignored/confirmation=ignored；过期旧卡片点击复制后后端 409/state=expired、未确认（过期卡片竞态由 D4.2b2e 修复）；证据见 evidence/desktop-v0102-real-browser-relay-001.md
- [x] D4.2b2e 过期接力陈旧卡片复制竞态修复与真实浏览器复验（点击复制前重查 /api/v1/relay，过期/非待确认不写剪贴板也不调用后端copy；前端契约测试覆盖；Windows Edge/Chrome 等待5分钟TTL后点击旧卡片复制，Get-Clipboard 保持 SENTINEL_BEFORE_EXPIRY，后端 state=expired/confirmation=none）
- [x] D4.2b2b1 设备接力发送本地 5s 超时失败记录与原键重试（静默对端不无限挂起；超时记 outgoing failed/failed_reason=TIMEOUT、返回 409 RELAY_FAILED；失败不消费操作键；原键重试复用首次 created_ms 避免存储 ID_CONFLICT，可切换可用地址成功投递；回环静默监听+原键重试测试覆盖）
- [x] D4.2b2b2a 设备接力连接失败本地自动重试一次（仅 CONNECT 失败等 250ms 用同一消息/时间戳重试一次；超时不自动重试避免双倍等待；回环延迟启动 B 测试覆盖，两次失败仍记 CONNECT_FAILED）
- [ ] D4.2b2b2b 设备接力真实跨机/弱网/断电/平台验收（NOT_RUN）
- [x] D4.3a 跨端流程状态与缺条件投影（GET /api/v1/flows：pairing/send/relay/assistant 本地或回环已验证、files 仅本地控制面、group/hosting/recovery 未验证；所有流程 dual_machine_verified=false 并列缺条件；前端流程面板）
- [x] D4.3b1 群消息桌面发送与回环真实投递（POST /api/v1/group/send 复用 core dispatch_fixed_group_scheduled/group_v1；成员须 Active 绑定、每成员地址/16字节密钥；操作键幂等/冲突；双桌面回环测试 delivered=1/offline=0/failed=0；UI 单成员群发）
- [x] D4.3b1b 群消息发送本地 5s 超时与原键重试（静默成员返回 409 GROUP_FAILED/GROUP_TIMEOUT 不写操作；原键重试按成员查询复用首次 created_ms 避免 ID_CONFLICT，可改投在线成员成功；回环测试覆盖）
- [x] D4.3b1c 群发成员校验负向测试（重复本机 sender/零密钥/0或33成员/非法addr/密钥长度或hex非法/缺多余字段/重复成员/缺字段/非对象/非JSON→400 INVALID_GROUP；未绑定成员→403 NOT_TRUSTED；失败不生成 desktop-group.json 且 B 投递计数不变；回环测试覆盖）
- [x] D4.3b2a 群消息多成员表单 UI（额外成员每行 domain peer endpoint addr key；留空回退上方单成员字段；前端契约测试断言 2 成员请求与结果）
- [x] D4.3b2b1 桌面运行时文件接收与资源引用端到端：运行时会话能力声明 durable_receipt/envelope/file_v1/group_v1/resource_ref_v1/route_epoch；启动时绑定独立数据监听并在 /api/v1/runtime 返回 data_listen_addr/file_receive/resource_references；连接首帧 Offer 复用核心 receive_file_transfer_from_offer（新增 from_offer 核心入口）写 files/output 并保存证据；资源引用 Envelope 预关联会话，随后文件 Offer 自动绑定到同一会话；回环双运行时测试覆盖文件 SAVED/API 文件列表/资源引用预绑定后会话详情文件关联；桌面发送文件 UI/API、专用文件事件日志、真实双机文件到桌面运行时未完成
- [x] D4.3b2b1b 真实 Windows CLI → WSL 桌面运行时文件接收复验：Windows 实机交叉构建 CLI send-file 经 WSL2 localhost forwarding 向桌面运行时控制/数据监听发送 15,000 字节文件；桌面 files/output 逐字节一致，/api/v1/files 出现 SAVED/saved_evidence/final_digest_present，runtime stop 后优雅停止；Windows 桌面接收端与物理双机仍 NOT_RUN
- [x] D4.3b2b1c 桌面文件发送接口与发送表单：新增 POST /api/v1/files/send（严格字段/写权限/主动信任端点/直接会话参与者校验/本机普通文件校验/核心 connect_business + send_file_transfer），desktop-files.json 记录 send 操作键、请求哈希、transfer_id/摘要/代次并支持同键幂等重放/异请求冲突；前端文件中心新增本机路径、对端控制/数据地址表单并调用当前会话；回环双运行时测试覆盖发送成功/对端落盘/幂等重放/冲突；前端契约覆盖请求体与状态；仅主机本地路径发送（非浏览器上传/原生选择器）、发送方本机文件任务列表未记录、真实 Windows 桌面发送与物理双机未测
- [x] D4.3b2b1d 发送方 outgoing 文件任务与运行时握手竞态修复：core 新增 FileManager::record_outgoing_saved（SAVED/最终摘要/confirmed_end/conversation_id）；POST /api/v1/files/send 成功后登记发送方 files.sqlite 并在 /api/v1/files 显示 outgoing SAVED；修复 run_runtime_host 中 accept_one 被 join_next 分支取消导致 TLS EOF 的竞态（改为 try_join_next 非阻塞回收）；核心/桌面回环测试覆盖；190 测试通过；真实 Windows 发送/物理双机仍 NOT_RUN
- [x] D4.3b2b1e 文件事件投影与方向展示：files.sqlite transfers 增 direction（旧库迁移默认 incoming，outgoing 由发送登记写入），新增 file_events 追加事件表与 FileManager::list_file_events；在 create/accept/outgoing saved/commit saved/pause/cancel/reject 记录事件（仅 ID/会话/方向/状态/时间，不含路径内容）；GET /api/v1/files/events 返回最近事件，/api/v1/files 增 direction；文件中心卡片显示发出/接收，新增文件事件列表；核心/桌面/前端契约测试覆盖；190测试/真实Chrome布局通过；事件未覆盖全部恢复/重试分支与真实双机
- [x] D4.3b2b1f Windows 桌面运行时文件接收与事件复验：Windows 实机桌面运行时接收本机 CLI 文件，输出逐字节一致，/api/v1/files 显示 incoming SAVED/saved_evidence，/api/v1/files/events 显示 LIST→ARMED→SAVED；WSL→Windows 跨 OS 经 loopback forwarding 完成控制/Offer 与 LIST/ARMED，但 D 数据通道 TLS 超时/EOF（同 Windows 运行时本机发送成功，WSL↔WSL 与 Windows→WSL 成功），记录为路径/环境未决风险；物理双机仍 NOT_RUN
- [x] D4.3b2b1g 真实 Windows 桌面发送 API → WSL 桌面运行时文件闭环：Windows 桌面 API 发送 12000 字节到 WSL 运行时，双方输出/摘要/方向/会话/事件全部正确（发送方 LIST→SAVED outgoing，接收方 LIST→ARMED→SAVED incoming），文件逐字节一致；修复发送方 LIST 事件方向未随 outgoing 更新；190 测试通过；WSL→Windows 数据通道、物理双机与 B 端资源引用绑定仍 NOT_RUN
- [ ] D4.3b2b 文件/托管/治理真实双机流程与平台验收（NOT_RUN）
- [x] D4.4a 浏览器剪贴板显式复制成功门槛（仅用户点击复制时先写浏览器剪贴板，成功后调用后端 copy 确认；不可用/写入失败不标记已复制；Ctrl+Alt+V 只聚焦）
- [x] D4.4b1 浏览器端用户触发提示音/待办角标适配（AudioContext 试听遵循声音开关/静音/请勿打扰/音量；navigator.setAppBadge 仅点击时同步未读+接力待办；API 不可用明确提示；前端契约测试覆盖）
- [x] D4.4b2a 浏览器系统通知权限/测试通知与标签页待办提示（仅用户点击；遵循请勿打扰；通知不含消息正文；权限拒绝/不支持提示；角标同步同时更新标题待办数；前端契约测试覆盖）
- [x] D4.4b2b1 浏览器文件选择器本地预览（仅名称/大小/类型，不上传/不读取内容）与测试通知点击聚焦窗口回调（无会话路由；前端契约测试覆盖）
- [x] D4.4b2b2a 通知点击聚焦路由（优先定位最新待确认接力复制按钮，无待确认时聚焦收件箱；不自动复制/执行/打开；前端契约测试覆盖）
- [x] D4.4b2b2b1 后台标签页待办标题交替提醒回退（有未读/接力待办且页面隐藏时标题在待办数与 ● 前缀间 1s 交替；尊重 prefers-reduced-motion；恢复可见立即还原；前端契约测试覆盖；非真实任务栏闪烁）
- [ ] D4.4b2b2b2 真实任务栏闪烁/真实文件发送与选择器/真实平台剪贴板与平台验收（NOT_RUN）

## D5 安全、可访问性与验收（未开始）
- [x] D5.1 威胁模型/权限矩阵/脱敏/CSP/本地令牌/防 DNS rebinding/Origin/Host（docs/asend_V0.10.2_桌面端_威胁模型与权限矩阵.md；新增 frame-ancestors/base-uri/form-action/img-src/object-src 与 X-Frame-Options/Referrer-Policy/COOP/CORP 安全头并测试；HTTP 契约覆盖无令牌/无正文/错误不回显；真实浏览器攻击实测 NOT_RUN）
- [x] D5.2a 键盘导航/焦点/语义标签/快速筛选/1100 折叠/减少动态/高对比（skip-link、main 焦点目标、全控件 focus-visible、Ctrl/⌘+K 聚焦筛选、Esc 清除筛选、卡片客户端筛选、1100 折叠 rail/list/表单、prefers-reduced-motion/contrast/forced-colors、ARIA 标签与状态区域）
- [x] D5.2ab 桌面工作台布局与样式按原型方向重构：左图标导航 + 次级列表栏 + 主工作区卡片网格、吸顶标题、两列表单、统一紫蓝主色/圆角/边框/状态 chip；保留全部既有 ID/API/交互；前端契约与静态 UI 测试通过；未做原型完整聊天页面/像素级复刻
- [x] D5.2ac 原型视觉进一步对齐：78px 图标导航（内联 SVG）、白底主区、轻边框无重阴影卡片、渐变 hero 概览、列表栏 chip 快捷定位、原型配色/圆角/输入底色；185 测试与前端契约通过；真实浏览器复验待用户覆盖 exe 后确认
- [x] D5.2ad 原型导航与分页重构 P0/P1：左栏固定 5 主导航（消息/通讯录/我的设备/文件/通知）+ 底部设置与我的头像按钮；消息页三栏（320 收件箱列表/主操作/278 资料侧栏）；通讯录/设备/文件/通知/设置/我的页面分页承载现有全部面板；保留全部 143 个唯一 ID 与既有 API/契约；页面切换与前端契约测试覆盖；未完成各页面深层弹窗/列表分项/移动端底部导航
- [x] D5.2ae 原型页面细化 P2/P3：通讯录分区 hero/chips、我的设备 hero+快速投送/连接与配对快捷入口+页内页签、文件中心 hero、通知中心 hero、设置 hero、我的头像 hero；快捷投送跨页到消息并滚动到发送区；前端契约测试覆盖；未做各页完整弹窗/列表项重构
- [x] D5.2af 原型渐进披露 P4：消息页接力类型/发送保持可见，群发参数与成员、接力同步设置收进可折叠 sub-panel，减少长表单堆叠；保留全部ID/事件；前端契约/静态测试/185测试通过
- [x] D5.2ag 响应式与最终视觉收口 P5：≤760px 原型式底部固定导航（5主导航+设置/我的）、消息列表隐藏、主区底部留白；锚点滚动吸顶偏移、细滚动条、按钮/渐变 hero 响应式；前端契约/静态/185测试通过
- [x] D5.2b1 发送键盘快捷：发送正文 Enter 发送、Shift+Enter 换行、Ctrl/⌘+Alt+S 聚焦正文（前端契约测试覆盖；不自动发送未确认目标）
- [x] D5.2b2a Ctrl/⌘+Alt+V 定位最新待确认接力并提示人工核对点击复制（不自动写入剪贴板/执行/打开；前端契约测试覆盖）
- [x] D5.2b2b1 浏览器剪贴板不可用时的 textarea+execCommand 显式复制回退（仅用户点击复制；写入成功才确认；execCommand失败/API不可用均不确认后端copy；临时节点清理并恢复焦点；前端契约测试覆盖）
- [x] D5.2b2b1b 真实 Chrome 无头布局回归：layout.mjs 适配 WSL 调用 Windows Chrome 路径/输出转换；1440×900、1180×800、1024×768、760×700 四视口栏宽/历史条数/发送区/无横向溢出断言全部通过；截图与 difference 更新；真实屏幕阅读器/高 DPI/手动浏览器操作仍 NOT_RUN
- [x] D5.2b2b1c 真实浏览器连接真实桌面后端端到端冒烟：WSL 启动真实 desktop serve，经真实 API 创建信任/会话/联系人备注/草稿，Windows Chrome headless 加载真实页面并断言会话标题、收件箱计数、草稿、详情成员、无读取失败；截图 evidence/UI-01/live-browser.png；真实消息历史/文件任务种子、手动交互、屏幕阅读器、高 DPI 与完整 D5.4 仍 NOT_RUN
- [x] D5.2b2b1d 真实浏览器真实数据种子扩展：双真实桌面服务/运行时，A 向 B 发送 101 条真实消息、真实文件并绑定会话，B 保存联系人备注/草稿；Windows Chrome headless 断言标题/101 未读/最新消息/首屏分页边界/load-older 可见/草稿/详情成员/共享文件/接收 SAVED/文件事件/无读取失败全部通过；截图 evidence/UI-01/live-browser.png；手动点击交互/屏幕阅读器/高DPI仍 NOT_RUN
- [x] D5.2b2b1e 真实浏览器 CDP 交互/高 DPI/可访问性树：同一真实种子场景通过 CDP 断言 AX 树含“加载更早消息/文件/设置”，deviceScaleFactor=2 无横向溢出并输出高 DPI 截图，真实点击 load-older 加载到 001（101 消息、按钮隐藏），点击文件/消息导航切换生效；高 DPI 为模拟，真实屏幕阅读器/人工手动/多平台仍 NOT_RUN
- [ ] D5.2b2b2 真实系统剪贴板平台适配/真实屏幕阅读器/高 DPI/浏览器验收（NOT_RUN）
- [x] D5.3 核心/动作/前端/HTTP/真实浏览器端到端测试（核心/动作/HTTP 自动化测试与 Node 前端契约脚本已通过；环境无 Chromium/浏览器，真实浏览器端到端 NOT_RUN）
- [ ] D5.4 Windows/macOS/Linux/双机/断电/弱网/撤权/版本竞争真实验收

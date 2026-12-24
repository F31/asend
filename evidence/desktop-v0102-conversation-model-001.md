# 真实会话模型、稳定会话关联与历史正文（D2.1b）

- 日期：2026-12-24
- 范围：`m1-desktop-v0102-loop` D2.1b；结合 `evidence/UI-AUDIT-01.md` 与 D05-03/D05-05/D05-17
- 原则：按方案 A 原地重构现有 `/api/v1/inbox`、`/api/v1/messages/send`、`/api/v1/inbox/read`；不保留旧会话 API 兼容分支/双写。

## 核心存储与会话

- `crates/asend-core/src/storage.rs`：
  - 新增 `conversations`（kind/created_ms/last_message_id/last_created_ms/last_content_type/last_delivery/last_preview/creation_operation_id）、`conversation_participants`、`message_reads` 表；
  - `messages`、`deliveries` 增加 `conversation_id` 列，建立 `idx_deliveries_conversation`；
  - `create_direct_conversation(local, target, operation_id, now_ms)`：随机 16 字节 `conversation_id`，同创建 operation 幂等、不同参与者冲突；`validate_direct_conversation` 校验参与者固定绑定；
  - `list_conversations(unread_only)`：会话摘要、参与者、message_count、unread_count、last_message 元数据；
  - `conversation_messages(id, before_ms, before_id, limit)`：从 canonical Envelope 解码正文，稳定按 `created_ms DESC, message_id DESC` 分页并转 chronological；返回正文/内容类型/方向/投递状态/本机未读；
  - `mark_conversation_read`：只允许该会话收件消息写入本机 `message_reads`；
  - `prepare_outbound`/`prepare_group_outbound`/`receive_envelope` 在同一事务中维护会话与参与者、最后消息；发送重试同键幂等保持原 immutable target 语义。
- 新增 `crates/asend-core/tests/conversation_history.rs`：同会话多次发送/接收保持单一 `conversation_id`、同创建 operation 幂等、独立会话不同 ID、历史正文分页、已读计数、参与者冲突拒绝。

## 桌面 API 重构（方案 A）

- `POST /api/v1/conversations`：校验本机/目标主体与 Active 目标绑定，创建或幂等返回 direct conversation；返回 `conversation_id`、`kind`、`participants`。
- `GET /api/v1/conversations/{id}/messages?limit=&before_ms=&before_id=`：返回分页历史正文与逐目标投递状态；只返回本机授权历史，不记录正文日志。
- `GET /api/v1/inbox?filter=all|unread|devices`：原地重构为会话摘要，不再返回全量消息元数据/正文；`last_message.preview` 暂时为 null（正文仅在历史接口）；`filters.unavailable` 仍显式声明 contacts/groups/assistant 未接入。
- `POST /api/v1/messages/send`：body 必填 `conversation_id`，不再由 `operation_id` 派生；先校验会话参与者与 Active 绑定；同 op 重放/冲突语义保持。
- `POST /api/v1/inbox/read`：改为校验并写入核心 `message_reads`；仍保留 operation 幂等记录，`desktop-inbox.json` 中 `read_messages` 不再作为运行时读状态来源（旧字段仅兼容旧文件校验，不双写）。

## 前端适配（ChatGPT UI 重构基础上）

- 会话列表摘要使用 `participants` 匹配可信设备，不再从消息数组反推；
- 选中会话后请求 `/api/v1/conversations/{id}/messages?limit=100`，时间线展示真实 `text` 正文；加载中/失败有状态；
- 选择新设备时先 `POST /api/v1/conversations` 创建真实会话，再复用 `conversation_id`；发送请求携带 `conversation_id`；
- 草稿仍按 `threadKey`（稳定 conversation_id）隔离；列表展示 `last_message` 类型/时间；`layout.mjs` 合成数据同步改为摘要 + 历史响应。

## C3 会话详情与部分会话级资料（D2.1c）

- 核心 `MessageStore::conversation(id)` 暴露单会话摘要。
- 新增 `GET /api/v1/conversations/{id}`：
  - 返回 conversation 摘要、参与者（含绑定端点 state/expired、`display_name:null`、`name_trusted:false`、生成头像 seed/initials）；
  - 群会话从核心 `load_group` 返回成员及桌面 `desktop-members` 规则的有效权限/撤销状态；
  - 公告记录支持可选 `conversation_id`（`POST /api/v1/notices` 可携带），详情按会话过滤公告；现有全局公告仍兼容省略该字段；
  - `files` 明确 `state=unavailable`/`reason_code=CONVERSATION_FILE_LINK_NOT_IMPLEMENTED`，不伪造文件关联；
  - capabilities 标明 history/group_members/conversation_notices=true，conversation_files/contact_profiles=false。
- 前端 `loadConversationDetail` 在选中会话时拉取详情，信息栏显示群成员数量/权限、会话公告版本与待确认、文件关联未接入提示；前端契约新增 detail member/notice 渲染断言。
- 桌面 inbox 测试增加详情 200/参与者/能力/文件 unavailable 与未知会话 404 断言。

## 共享文件会话关联（D2.1d）

- `crates/asend-core/src/files.rs`：`transfers` 表增加可空 `conversation_id BLOB`；新增 `FileManager::set_transfer_conversation(key, Option<[u8;16]>)`（零值拒绝、未找到报错、可解除绑定）；`TransferSummary`/`sanitized_transfers` 返回 `conversation_id`；`create_offer` 默认 NULL。
- `files_summary` 测试覆盖绑定、零值拒绝、摘要含 `conversation_id` 且仍不泄露路径/未证明 SAVED。
- 桌面 `files_json` 输出每项 `conversation_id`；`GET /api/v1/conversations/{id}` 读取 `files.sqlite` 过滤该 `conversation_id` 返回共享文件摘要，`capabilities.conversation_files=true`；前端会话信息栏显示共享文件任务数量/状态，空时显示“该会话暂无共享文件任务”。
- 注意：文件业务运行时（实际 offer 创建时自动写入 conversation_id）尚未接入；当前由核心 API/后续文件会话集成调用，未做 HTTP 绑定端点。

## 历史分页 UI（D2.1e）

- 消息页时间线上方新增 `load-older` 按钮；`loadHistory` 保存 `has_more`/`next`；`loadOlderMessages` 按 `before_ms/before_id` 请求上一页，合并到当前消息数组前部并保留滚动位置；无更多/加载中隐藏或禁用。
- 前端契约新增分页场景：has_more 显示按钮、点击后时间线 2 条且旧页在前、无更多时隐藏；现有前端契约与全量 186 测试通过；静态 UI 测试通过。

## 公告会话选择器与文件绑定接口（D2.1f）

- 公告：前端表单新增 `notice-conversation` 可选输入，发布前校验 32 位十六进制并仅在非空时提交 `conversation_id`；公告卡片显示会话范围；前端契约测试覆盖 scoped notice 发布。后端已有可选 `conversation_id` 记录/过滤。
- 文件会话绑定：`FileManager::bind_conversation_by_transfer_id`；新增 `POST /api/v1/files/conversation`，body `{transfer_id, conversation_id}`（`conversation_id` 可为 null 解绑；零值拒绝；校验写权限/会话存在/transfer 存在；未找到 404 `FILE_NOT_FOUND`；成功返回 applied）。桌面 inbox 测试覆盖绑定成功、未知 transfer 404，并在会话详情看到共享文件摘要。
- 仍未做：文件业务运行时创建 offer 时自动写入 conversation_id/文件事件；公告发布表单不自动带入当前选中会话；真实浏览器/真实双机复验；联系人头像/远端资料模型。

## 文件引用解析与预绑定（D2.1j）

- 协议依据 D02 P04：文件引用为 kind=5、`application/vnd.asend.resource`、内容为 16 字节 `transfer_id`、delivery=3、required 含 `file_v1` 与 `resource_ref_v1`。
- `parse_resource_reference` 严格校验以上字段及非零 ID；`transfer_conversation_links` 保存接收/预先关联，`create_offer` 时自动写入 `transfers.conversation_id`；显式绑定/解绑同步 link；`FileManager::open` 对旧 `files.sqlite` 补 `conversation_id` 列，只读摘要兼容缺列旧库。
- `NodeSessionEvent::Envelope` 携带 `resource_reference`，桌面运行时接收后调用 `associate_conversation`；历史接口对资源引用消息返回 `text=null`、`resource_transfer_id`，前端渲染“文件引用”而不显示原始字节。
- 核心测试覆盖旧库迁移、预关联后创建 offer 自动绑定、合法/非法资源引用解析；全量 187 测试通过。
- 限制：桌面运行时当前能力为 `envelope/durable_receipt/group_v1`，尚未声明 `file_v1/resource_ref_v1`，因此真实远端资源引用消息与文件传输事件仍需文件业务运行时能力接入后做端到端验证。

## 文件中心会话绑定 UI（D2.1i）

- 文件中心卡片显示“会话 <id 前10位>”或“未绑定会话”。
- 对未绑定当前会话的任务提供“绑定当前会话”按钮；对有会话绑定的任务提供“解绑会话”按钮；均调用 `POST /api/v1/files/conversation` 并刷新。
- 前端契约测试覆盖未绑定文件任务绑定当前会话、请求体 conversation_id 与卡片显示；未做文件运行时创建 offer 自动绑定与文件事件（协议 Offer 未携带 conversation_id，需后续协议/运行时设计）。

## 公告填入当前会话按钮（D2.1h）

- 公告表单新增显式按钮 `notice-use-conversation`：点击后将当前选中会话 ID 填入可选 `notice-conversation` 字段；未选择会话时显示错误提示；不自动覆盖用户已有输入。
- 前端契约测试覆盖当前会话 ID 填入。

## 本地联系人备注（D2.1g）

- 新模块 `crates/asend-desktop/src/contacts.rs`：`desktop-contacts.json` 以 `domain:peer` 为键保存本地备注；文件原子写入、权限只读拒绝、条目/名称校验、保存失败回滚；`contacts_lock` 串行化写入。
- 新增 `PUT /api/v1/contacts/{domain_id}/{peer_id}`，body `{display_name}`（字符串或 null，1..64 字符，空字符串拒绝）；校验写权限与零值 ID；返回 participant 资料。
- 会话摘要与详情 participant 增加 `display_name`（本地备注）、`name_trusted=false`、`avatar={kind:"generated", initials, seed}`；有备注时 initials 取备注前两个字符，否则域名前四位；`capabilities.contact_profiles=true`。
- 前端：会话列表/标题优先显示本地备注；会话信息栏展示成员并支持保存/清除备注；保存成功后刷新标题与列表。
- 测试：桌面 inbox 快照测试覆盖 PUT 保存/非法空名 400、inbox 摘要与详情携带备注、contact_profiles capability；前端契约测试覆盖备注表单渲染、PUT 请求与标题更新。
- 未做：远端可信显示名/头像上传、真实浏览器/双机复验。

## 验证

| 检查 | 结果 |
|---|---|
| `cargo test -p asend-core --test conversation_history --locked` | 1 passed |
| `cargo test -p asend-desktop --test snapshot --locked` | 9 passed |
| `cargo test --workspace --locked` | **186 passed** |
| `cargo fmt --all -- --check` / `cargo check --workspace --locked` | 通过 |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 通过 |
| `node crates/asend-desktop/tests/frontend_contract.mjs` | 通过（含历史正文渲染/发送带会话ID断言） |
| `openspec validate --all --strict --no-interactive` | 126 passed, 0 failed |
| `node crates/asend-desktop/tests/layout.mjs` | NOT_RUN（WSL 未直接运行 Windows Chrome 布局脚本） |

## 未测项/限制

- 会话详情已提供生成头像/未信任名称、群成员权限投影、可选会话范围公告、共享文件 `conversation_id` 关联摘要；**真实联系人头像图片/远端资料、文件业务运行时自动绑定 conversation_id/事件、公告发布前端会话选择器仍待做**。
- 群会话目前只有 kind=group 与成员/消息投影的基础，未在 `conversation_participants` 展开群成员；公告/文件/成员未按 `conversation_id` 关联。
- 历史接口目前只渲染 UTF-8 文本正文；非文本/结构化资源、附件、图片、引用消息尚未支持；分页 UI 未接入（前端固定首 100 条）。
- 旧数据无兼容迁移：旧 `messages.db` schema 不支持新 conversation_id 列，开发数据需新建/清空；旧 `desktop-inbox.json` drafts 仍保留，后续 C4 清理。
- 未做真实浏览器视觉/交互复验、真实双机历史读取；未做权限撤销后的历史隐藏、保留/清理策略、性能 1 万条压测；未做二维码/分类等 C5。
- `layout.mjs` 已更新为摘要+历史 mock，但本轮未执行；真实 Chrome 截图不复验。

## 回退

还原 `crates/asend-core/src/storage.rs`、`crates/asend-core/tests/conversation_history.rs`、`crates/asend-desktop/src/main.rs`、`crates/asend-desktop/assets/{app.js,index.html,style.css}`、`crates/asend-desktop/tests/{snapshot.rs,frontend_contract.mjs,layout.mjs}`；还原 `m1-desktop-v0102-loop/tasks.md` D2.1b 与 `WORK.md` 本条；删除本证据。旧数据库需使用回退版本重新打开/重建。

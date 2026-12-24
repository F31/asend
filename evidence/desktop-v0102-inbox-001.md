# M0.4dy 桌面收件箱会话/筛选/未读/草稿分离闭环（D2.1）

- 日期：2026-12-23
- 范围：`m1-desktop-v0102-loop` D2.1
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 边界：**消息仅投影脱敏元数据，不返回正文；已读为本机状态，不发送协议回执；草稿仅读投影，尚未提供桌面端创建/编辑/发送。**

## 变更

- `crates/asend-core/src/storage.rs`：新增 `MessageSummary` 与 `MessageStore::sanitized_messages()`：从 deliveries canonical 解码信封仅提取 local/origin/target、message_id、conversation_id、kind、content_type、delivery、created_ms、ttl_seconds；按 (local, origin, message_id) 去重；不返回正文，解码/字段非法返回 `BadFrame`。
- `crates/asend-desktop/src/main.rs`：
  - 新增需令牌 `GET /api/v1/inbox?filter=all|unread`：按 conversation_id 分组；messages 含 direction（outgoing/incoming）、counterparty、kind、content_type、delivery、created_ms、ttl_seconds、unread（仅 incoming 且未被本机标记）；conversation 含 title=null、name_trusted=false、消息/未读计数、last_created_ms；`filters.available=["all","unread"]`、`unavailable=["contacts","groups","devices","assistant"]`；`drafts` 独立读取 `desktop-inbox.json`，筛选不会清空；非法 filter 返回 400 `INVALID_FILTER`；`messages.db` 缺失/损坏映射 500 `DB_ERROR`；`desktop-inbox.json` 损坏返回 500 `CORRUPT_INBOX`。
  - 新增 `POST /api/v1/inbox/read`（需令牌+同源 Origin）：body `{operation_id, conversation_id, message_ids}`；仅允许该会话中的 incoming 消息，否则 400 `INVALID_INBOX`；写前 `recheck_write_permission`；同操作键同请求幂等重放，不同请求复用 409 `OPERATION_CONFLICT`；本地 `desktop-inbox.json` 原子写入（临时文件+sync_all+rename）；仅保存本机已读集合与操作记录，不产生协议已读回执/不改消息投递计数，保留草稿。
- 前端：新增“收件箱”面板：全部/未读筛选、会话卡片（方向/内容类型/投递等级/未读）、本地“标记本机已读”按钮、独立草稿区、错误状态；刷新同步重载。
- 测试：新增独立 desktop inbox 集成测试：未认证 401、会话投影/未读计数、无正文泄露、筛选 unread、草稿在筛选中保留、非法筛选 400、标记已读 200/幂等重放/操作键冲突 409、仅收件校验 400、持久化文件内容、标记后未读清零/草稿保留、快照 counts 不变。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 通过，**178 测试**（新增 desktop 1 个） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 126 passed, 0 failed |

## 未测项/限制

- 草稿创建/编辑/删除/发送未实现；当前桌面端仅读取 `desktop-inbox.json` 中的草稿投影（该文件可由后续发送/AI 动作写入）；草稿正文以本地明文存储。
- 已读仅本机标记，不发送协议已读回执，不同步多端；本机 outgoing 消息不参与未读；无消息正文展示/解密读取路径。
- 会话标题/名称为未知且不信任；联系人/群组/设备/助手筛选只声明不可用，未接真实分类模型；无分页/搜索/置顶/归档。
- 去重按 (local, origin, message_id) 可能忽略同一消息多目标投递差异；只从 deliveries 读取，孤立 messages 行（若有）不显示。
- 未真实浏览器端到端验证筛选/标记交互、CSP/可访问性；未做双机/协议已读同步/平台验收；其余页面/动作、NodeRuntime 托管仍 NOT_RUN。
- 本地文件无父目录 fsync/多进程锁（单进程 Mutex 串行）；只读权限分支未实际触发验证。

## 回退

还原 `crates/asend-core/src/storage.rs`、`crates/asend-desktop/{src/main.rs,assets/index.html,assets/style.css,assets/app.js,tests/snapshot.rs}`；还原 `m1-desktop-v0102-loop/tasks.md` D2.1 与 `WORK.md`；删除本证据与测试产生的数据文件。

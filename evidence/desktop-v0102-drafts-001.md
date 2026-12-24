# 桌面会话级持久化草稿

- 时间：2026-12-24
- 变更：
  - `asend-core`：新增 `conversation_drafts(conversation_id PRIMARY KEY, text, updated_ms)`，`set_conversation_draft`/`list_conversation_drafts`，校验会话存在、文本不超过 4096 字节、空文本删除、稳定 `draft-<conversation_id>` ID。
  - `asend-desktop`：新增 `PUT /api/v1/conversations/{id}/draft`（写权限/Origin/令牌校验、字段严格、会话不存在 404、超限 400）；`GET /api/v1/inbox` 的 `drafts` 改从 `messages.db` 读取，`draft_source=messages.db`；旧 `desktop-inbox.json` 仅保留读操作幂等记录，草稿不再投影。
  - 前端：`drafts` 按会话隔离，输入后 400ms 防抖 PUT 保存；切换会话立即刷新保存旧会话草稿；发送成功后清除服务端草稿；收件箱刷新恢复服务端草稿且不覆盖正在编辑的本地脏内容。
- 验证：
  - 核心新增 `conversation_history` 草稿测试：会话隔离、重启持久化、旧会话清除、孤立会话拒绝、4097 字节拒绝。
  - 桌面 inbox 快照：预置草稿被投影，PUT 更新/超限400/会话404/空文本清除/inbox drafts 清空断言通过。
  - 前端契约：输入自动保存 PUT 断言通过；全量 `cargo test --workspace --locked` **188 passed**；fmt/check/clippy；`openspec validate --all --strict` 126/126；真实 Chrome 四视口 layout.mjs 通过。
- 限制与回退：
  - 旧 `desktop-inbox.json` 中历史 drafts 不迁移，仅停止投影；如需要保留旧草稿，回退到 R31 版本。
  - 草稿正文仍为本机明文存储；未做账号切换/多账号隔离与磁盘加密；真实双机/真实浏览器手动验收仍 NOT_RUN。

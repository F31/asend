# 文件事件投影与方向展示

- 时间：2026-12-24
- 核心变更：
  - `files.sqlite` 的 `transfers` 新增 `direction` 列（旧库通过 `ALTER TABLE` 迁移，默认 `incoming`）；`record_outgoing_saved` 写入 `outgoing`。
  - 新增 `file_events(event_id AUTOINCREMENT, transfer_id, conversation_id, direction, state, at_ms)`，仅记录标识、方向、状态、时间，不记录文件路径/内容。
  - 在 `create_offer`(LIST)、`accept_on`(ARMED)、`record_outgoing_saved`(SAVED)、`commit_finish_at`(SAVED)、`pause_on_disconnect`(PAUSED)、`cancel`(CANCELLED)、`reject`(REJECTED) 追加事件。
  - `FileManager::sanitized_transfers` 返回 `direction`；新增 `list_file_events(db, limit)`（只读、最多 200 条、按事件 ID 倒序）。
- 桌面/前端：
  - `GET /api/v1/files` 增加 `direction`；新增 `GET /api/v1/files/events` 返回最近 100 条事件。
  - 文件中心卡片显示“发出/接收/方向未知”；新增“文件事件”列表展示时间、方向、状态、transfer_id 前缀。
  - 前端契约测试覆盖方向标签与事件列表渲染。
- 测试：
  - 核心 outgoing 测试断言 direction=outgoing、事件顺序 LIST→SAVED、conversation 关联；
  - 桌面回环发送测试新增发送方 `/api/v1/files` direction=outgoing 与 `/api/v1/files/events` 事件断言；
  - 全量 `cargo test --workspace --locked` **190 passed**；fmt/check/clippy、真实 Chrome 四视口布局、OpenSpec strict 126/126 通过。
- 限制：
  - 事件仅覆盖主要状态转换，RESUME/REJECT 网络竞争/恢复重试等分支未逐项记录；
  - 旧 `files.sqlite` 中已有 outgoing 行迁移后会显示 incoming（无历史方向信息）；
  - 真实 Windows 双机/断点恢复事件序列与事件清理策略未验证；文件事件列表暂未自动轮询。

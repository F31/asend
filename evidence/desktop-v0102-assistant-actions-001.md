# M0.4eb 桌面助手草稿生成/确认/转公告/清理闭环（D3.7）

- 日期：2026-12-23
- 范围：`m1-desktop-v0102-loop` D3.7（并更新 D2.6 投影能力）
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 边界：**使用核心确定性 assist 流程和本地公告来源；无真实模型/其他来源/多端同步。**

## 接口

- `GET /api/v1/assistant`：读投影不变；`provider_state="local_deterministic_core_assist"`，`capabilities generate/confirm/publish_notice/cleanup=true`；引用来源与当前公告版本不匹配的草稿隐藏并计数。
- `POST /api/v1/assistant/drafts`（令牌+Origin）：body `{operation_id,draft_id,kind,audience,source_notice_ids}`。
  - 从当前公告取正文作为 `asend_core::assist::Source`（source id 为 blake3(notice_id) 前16字节，version/ID映射校验防碰撞/零值）；调用 core `generate_draft` 生成 claims 与 `chars:start-end` 引用并落盘 `desktop-assistant.json`。
  - 同操作键同请求幂等重放；不同请求复用 409 `OPERATION_CONFLICT`；draft_id 已存在 409 `DRAFT_EXISTS`；来源公告不存在 409 `SOURCE_CHANGED`；输入非法 400 `INVALID_ASSISTANT`。
- `POST /api/v1/assistant/drafts/{id}/confirm`：body `{operation_id,confirmed:true}`；缺显式 true → 400 `CONFIRMATION_REQUIRED`；按当前公告版本重建 sources 并调用 core `confirm_draft` 重核引用，来源变更 → 409 `SOURCE_CHANGED`；成功置 status=confirmed；操作键幂等/冲突。
- `POST /api/v1/assistant/drafts/{id}/publish-notice`：body `{operation_id,notice_id,base_version}`；仅 `confirmed` 草稿可转公告（否则 409 `NOT_CONFIRMED`）；复核引用后把 claims 文本按行合并为公告正文，经现有 notices 发布/更正流程写入；通知侧操作键映射 `assistant-{op}` 以支持部分失败重试；结果记录 `result_version`；操作键幂等/冲突。
- `POST /api/v1/assistant/drafts/{id}/discard`：body `{operation_id}`；移除草稿并记录 cleanup 操作；重放幂等；不存在 404 `DRAFT_NOT_FOUND`。
- 所有写动作需令牌+同源 Origin，写前 `recheck_write_permission`；`desktop-assistant.json` 原子写（临时文件+sync_all+rename），兼容仅含 `drafts` 的旧文件（加载时补空 operations）；校验失败 500 `CORRUPT_ASSISTANT`。发布动作按 notices→assistant 锁顺序串行，GET assistant 加 assistant 锁。
- 前端：新增草稿 ID/类型/受众/来源公告/转公告 ID/当前版本控件与生成按钮；草稿卡提供确认草稿/转为公告/清理草稿按钮；显示来源失效隐藏、操作状态与错误码。

## 验证

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 通过，178 测试（测试扩展） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 126 passed, 0 failed |

## 测试覆盖

- 生成草稿/重放幂等、重复 draft_id 冲突、缺失来源 SOURCE_CHANGED；非显式确认 400；确认/重放/操作冲突；转公告/重放；公告来源更正后确认与转公告 409 `SOURCE_CHANGED`、草稿被隐藏且不泄露旧内容；清理/重放/缺失 404；权限/鉴权与静态资源断言。

## 未测项/限制

- 无真实模型提供方；使用 core 确定性分句/引用；来源仅本地公告，未接消息/文件/剪贴板来源/勾选权限模型。
- 草稿与操作日志明文保存在 `desktop-assistant.json`，无容量清理/加密/多端同步；转公告生成正文是 claims 逐行拼接，非人工编辑后的最终文本。
- 操作日志随写入增长无上限；部分失败场景仅保证 notices 已写后 assistant 重试能通过通知操作键重放；未做跨文件事务。
- 未真实浏览器端到端、CSP/可访问性、双机/平台验收；其他 D3 动作/NodeRuntime 托管仍 NOT_RUN。

## 回退

还原 `crates/asend-desktop/{src/main.rs,assets/index.html,assets/app.js,tests/snapshot.rs}`；还原 `m1-desktop-v0102-loop/tasks.md` D3.7/D2.6 与 `WORK.md`；删除本证据与测试数据。

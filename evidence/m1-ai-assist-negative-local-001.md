# AI 辅助本地离线/恢复/UI 负向测试

- 时间：2026-12-24
- 范围：`m1-ai-assist` 2.3b 的本地实现部分（真实模型边界单列 2.3b-real NOT_RUN）
- 新增/修复：
  - 桌面 `GET /api/v1/assistant` 在 `desktop-assistant.json` 损坏时返回 500 `CORRUPT_ASSISTANT`，不返回旧内容；恢复文件后可正常读取。
  - 前端契约：可见草稿与 `hidden_drafts` 计数渲染；点击“确认草稿”收到 409 `SOURCE_CHANGED` 时重新加载投影，同时保留“确认草稿失败：SOURCE_CHANGED”错误提示（修复 loadAssistant 覆盖错误文案）。
- 已有本地恢复边界覆盖：
  - 生成/确认/转公告/清理的操作键重放幂等与异请求冲突；
  - 来源公告版本变化使草稿隐藏、确认/转公告 409 `SOURCE_CHANGED`、隐藏内容不泄露；
  - 清理草稿重放幂等、缺失 404 `DRAFT_NOT_FOUND`；非法确认/输入 400；未认证 401。
  - 本实现没有网络模型调用；本地确定性辅助不构成离线模型或真实模型证据。
- 验证：前端契约通过；桌面快照测试通过；全量 190 测试通过；fmt/check/clippy、OpenSpec strict 126/126。
- 限制：真实模型提供方/权重/硬件/提示注入/取消与指标、真实宿主/UI 手动/多端同步均 NOT_RUN；不将本证据视为 2.4 或 3.1 通过。

## ADDED Requirements

### Requirement: 桌面端前后端闭环计划与只读桥接
计划 MUST 将 V0.10.2 原型页面映射到当前后端能力/缺口并给出纵向切片任务；首个桥接切片 MUST 仅在 loopback 提供静态资源与只读 `/api/snapshot`，MUST 复用核心只读快照、不输出消息正文、不带外部资源、设置 CSP/nosniff/no-store，并拒绝非 loopback 绑定。

#### Scenario: 只读闭环
- **WHEN** 启动 `asend-desktop serve --data-dir DIR --bind 127.0.0.1:0` 并请求 `/`、`/app.js`、`/style.css`、`/api/snapshot`
- **THEN** 返回内置静态资源与计数/投递元数据 JSON，无正文/无外部资源，含安全头；未知路径 404；非 loopback 绑定被拒
### Requirement: 后续页面与动作闭环任务
未完成页面读模型、显式动作、NodeRuntime 托管、跨平台验收 MUST 在任务清单中保持未勾选并明确缺条件/NOT_RUN，不得以模拟数据替代真实证据。

#### Scenario: 任务状态诚实
- **WHEN** 检查本变更任务清单
- **THEN** 仅 D0 已落地切片可勾选；D1-D5、页面动作、真实浏览器/平台/双机项保持未完成

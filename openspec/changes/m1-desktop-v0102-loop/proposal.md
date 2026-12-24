## Why

V0.10.2 桌面端原型与 UI/UE 已给出 16 个页面及设备接力/通知/公告/权限/文件/助手/托管/恢复流程；当前代码具备核心协议、CLI、共享快照与库级辅助流程，但桌面端尚无前后端桥接与页面读模型。需要先冻结纵向切片计划并落地首个可验证只读闭环。

## What Changes

- 新增本变更与 `docs/asend_V0.10.2_桌面端_闭环开发计划.md`：16 页映射到当前能力/缺口，拆分为 D0 桥接基础、D1 版本化 API、D2 只读投影、D3 显式动作、D4 NodeRuntime/双机、D5 安全/可访问性/验收。
- 落地 D0 首个切片：`asend-desktop serve --data-dir DIR [--bind 127.0.0.1:0]` 仅 loopback，提供静态 `/`、`/style.css`、`/app.js` 与 `GET /api/snapshot`；复用核心 `read_snapshot`；CSP/nosniff/no-store；无正文/无外部资源/无写操作。
- 静态前端壳按原型基准布局/色彩，显式刷新从后端读取计数与投递元数据并显示连接/错误态。
- 测试覆盖 API JSON/静态资源/CSP/loopback 拒绝/无正文/404 与既有 desktop CLI 模式。
- 其余页面投影、动作 API、NodeRuntime 托管、真实浏览器/平台验收保持未完成/NOT_RUN。

## Capabilities
### New Capabilities
- `m1-desktop-v0102-loop`: V0.10.2 桌面端前后端闭环开发计划与首个只读桥接切片。

## Impact
- 新增计划文档、OpenSpec 变更；修改 `crates/asend-desktop/src/main.rs`、`Cargo.toml`/`Cargo.lock`、新增 assets 与测试；更新 WORK。

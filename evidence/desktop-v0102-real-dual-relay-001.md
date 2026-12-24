# 真实双机桌面 serve/接力（D4.2b2c）

- 日期：2026-12-24
- 范围：`m1-desktop-v0102-loop` D4.2b2c（真实跨机桌面 HTTP/运行时接力链路）；D4.2b2b2b/D4.3b2b/D5.4 的弱网/断电/平台验收仍 NOT_RUN
- 环境：本机 WSL Linux x64 `10.0.0.184` ↔ Windows 11 x64 `10.0.0.142`
- 边界：**local API 编排验证桌面运行时跨机接力；非真实浏览器 UI 验收。**

## 拓扑与端点

- 本机 A：`asend-desktop serve --bind 127.0.0.1:49301`（data-dir `/tmp/opencode/asend-desktop-a/data`），runtime `127.0.0.1:49312`，A 端点 `07b224bed31b8fbdb1d9e53b45c674fa8d6e30b5fe3f45a893f682533d02ac57`
- Windows B：`asend-desktop.exe serve --bind 127.0.0.1:49300`（data-dir `C:\asend\desk-b`），runtime `0.0.0.0:49311`，B 端点 `4c6cfd646875f61b8fb05d99c39ab41e8e3c5ad9cccf6ed7a27c1b4797cf5212`
- Windows 防火墙放行 TCP `49311`；Windows 用 `real-dual-relay-b.ps1` 读取 serve 页面令牌、`connect/invite`、`runtime/trust` A、`runtime/start` B、轮询 `/api/v1/relay`、显式 `/ignore`、`runtime/stop`。

## 结果

- 本机 A `POST /api/v1/relay/send`（delivery=3, relay_kind=text, text=`real desktop relay hello`）→ `state=delivered`，`message_id=1b13ea5d9ad66e17dd3fea890ce1572e`。
- Windows B 脚本收到：`state=pending_confirmation`、`requires_explicit_action=True`、`executable=False`、正文一致；未自动复制/执行/打开。
- Windows B 显式 `POST /api/v1/relay/1b13ea5d9ad66e17dd3fea890ce1572e/ignore` → `state=ignored`，`record.confirmation=ignored`、`requires_explicit_action=false`、`executable=false`。
- Windows `runtime/stop` → `state=stopped`。

## 验证

- 本次真实双机复验基于当前核心/桌面二进制；此前全量验证：184 测试、fmt/check/clippy、OpenSpec strict 126/126 通过。本次未改产品源码，仅新增测试编排脚本（`target/real-dual-relay-b.ps1`，构建产物目录，不纳入源码）。

## 未测项/限制

- 未在真实 Windows 浏览器中点击 UI 验证接力列表/复制/忽略按钮、真实浏览器剪贴板写入与通知/角标；仅本地 API 编排 + 前端契约桩。
- 未测真实弱网、断网重试（桌面接力本地超时逻辑已有回环测试）、断电、并发/多成员/多端点、文件/托管/治理跨机。
- Windows 脚本依赖本地 `serve` 生成的会话令牌；未验证跨机远程控制桌面 API（Host/Origin 仍限制 loopback，符合安全设计）。
- 未测桌面 runtime 的真实 Windows 平台信号/句柄/高 DPI/屏幕阅读器等；D4.2b2b2b、D4.3b2b、D4.4b2b2b2、D5.2b2b2、D5.4 仍 NOT_RUN。

## 回退

删除 `target/real-dual-relay-b.ps1`；清理 `C:\asend\desk-b` 与 `/tmp/opencode/asend-desktop-a`；还原 `m1-desktop-v0102-loop/tasks.md` D4.2b2c 与 `WORK.md`；删除本证据。

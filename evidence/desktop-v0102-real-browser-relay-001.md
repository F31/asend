# 真实 Windows 浏览器接力 UI 验收（D4.2b2d）

- 日期：2026-12-24
- 范围：`m1-desktop-v0102-loop` D4.2b2d；真实 Windows 浏览器手动验证桌面 serve UI 接力展示与显式复制
- 环境：本机 WSL `10.0.0.184`（desktop serve `127.0.0.1:49301`，runtime `127.0.0.1:49312`，A 端点 `07b224...`）；Windows 11 x64 笔记本 `10.0.0.142`（`asend-desktop.exe serve` `127.0.0.1:49300`，runtime `0.0.0.0:49311`，B 端点 `4c6cfd...`）；Windows Edge/Chrome 打开 `http://127.0.0.1:49300`
- 边界：**人工浏览器操作验证；不是自动化真实浏览器端到端。**

## 结果

- 本机发送接力 `message_id=8a37483f2518dfdc7e88db858d531e80`，正文 `real browser relay fresh copy`；Windows 浏览器刷新后看到待确认记录。
- 用户在 Windows 浏览器点击“复制”，在记事本粘贴得到 `real browser relay fresh copy`。
- Windows 脚本读取 `/api/v1/relay` 确认：`state=copied`、`confirmation=copied`、`direction=incoming`、`text=real browser relay fresh copy`；随后 `runtime_stopped=stopped`。
- 另一条真实跨机接力 `1b13ea5d9ad66e17dd3fea890ce1572e` 在早前脚本中显式 `/ignore` 后为 `state=ignored`、`confirmation=ignored`。
- 真实浏览器忽略按钮：本机发送 `message_id=45d018cf79bf3c21d27eb868b1d15c5c`（正文 `real browser relay ignore ui`）；Windows 浏览器刷新后点击“忽略”，脚本确认 `state=ignored`、`confirmation=ignored`，随后 `runtime_stopped=stopped`。

## 观测问题

- 先前记录 `710c920d87142357bc7e51aec2e0e0d0`（正文 `real browser relay hello`）在页面已渲染但已超过 300s TTL 后，用户点击旧卡片“复制”：浏览器先成功写入剪贴板文本，随后后端 `/copy` 因过期返回 409，最终 `state=expired`、`confirmation=none`。后端未标记已复制，但过期卡片仍可能把正文写入剪贴板；说明前端在写剪贴板前未重新检查当前接力状态/过期，存在陈旧 UI 竞态。
- 修复（D4.2b2e）：`relayAction` copy 前调用 `fetchCurrentRelayRecord` 重查 `/api/v1/relay`；记录不存在/已过期/非 `pending_confirmation` 或不需要显式处理时不写剪贴板、不调用后端 copy 并提示过期；前端契约测试新增陈旧卡片场景断言剪贴板保持原值、后端 copy 调用数不增。
- 真实浏览器过期复验：本机发送 `message_id=95e87cfb07e722ae9416c4def6e57f5e`（正文 `real browser expired stale fix two`，约 13:48:44），Windows 浏览器刷新显示待确认卡片；用户设置剪贴板为 `SENTINEL_BEFORE_EXPIRY` 并保持页面不刷新，等待超过 5 分钟 TTL（约 13:54 后）点击旧卡片“复制”；`Get-Clipboard` 仍输出 `SENTINEL_BEFORE_EXPIRY`，脚本确认后端 `state=expired`、`confirmation=none`，`runtime_stopped=stopped`。

## 未测项/限制

- 非自动化浏览器测试；未采集浏览器版本/UA、控制台错误、网络时序或真实剪贴板权限提示原文；未在 macOS/Linux 浏览器验证。
- 未验证真实屏幕阅读器、高 DPI/缩放、系统通知/角标/标题提醒在 Windows 浏览器中的表现；未验证浏览器离线/刷新恢复。
- 真实浏览器复制、忽略与过期陈旧卡片修复均已验证；未测复制失败/剪贴板不可用回退在真实浏览器的表现（前端契约桩有覆盖），未采集过期提示的精确界面文案。
- D4.2b2b2b、D4.3b2b、D4.4b2b2b2、D5.2b2b2、D5.4 仍 NOT_RUN。

## 回退

删除 `target/real-dual-browser-b.ps1`；清理 `C:\asend\desk-b`、`/tmp/opencode/asend-desktop-a`；还原 `m1-desktop-v0102-loop/tasks.md` D4.2b2d、`WORK.md`、删除本证据。

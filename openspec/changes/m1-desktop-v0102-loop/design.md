## Context
原型 16 页（INBOX/DIRECTORY/CONNECT/DEVICES/SEND/RECEIVE/SYNC/ALERTS/AUDIO/NOTICES/MEMBERS/FILES/ASSISTANT/HOSTING/RECOVERY/HANDOFF）以示例数据运行且未接服务。当前核心具备身份/绑定/配对、业务接受、Envelope 收/发/回执/等级、群发送/成员存储、文件核心、共享快照、AI 库级辅助流程；CLI 已覆盖节点/发送/配对/群/console。桌面只有只读 CLI 辅助流程，缺本地桥接/API/页面投影/动作接线。

## Goals / Non-Goals
**Goals:** 冻结前后端闭环纵向任务与页面-能力映射；落地只读桥接基础（loopback、静态资源、snapshot API、安全头、前端壳、测试）；统一后续 API 安全/错误/证据边界。
**Non-Goals:** 本次不实现完整 16 页 UI、写动作/剪贴板/通知/公告/权限/文件/托管/治理、NodeRuntime 桌面托管、Tauri/WebView 依赖、真实浏览器/双机/跨平台验收。

## Decisions
1. 首个后端桥接使用 loopback HTTP + 同源静态资源，不引入新外部框架/依赖（tokio/serde_json 为既有 workspace 依赖）；先只读 GET，避免 CSRF/远控面；后续写动作需本地会话令牌、Origin/Host 校验与权限复核。
2. `/api/snapshot` 仅返回公开计数与投递元数据（message/state/result/endpoint/target），不返回正文/原始路径/密钥；前端用 textContent 渲染避免注入；CSP 禁止外部脚本/连接。
3. 页面按 D0→D1→D2→D3→D4→D5 纵向切片；每个动作复用核心状态机/回执/存储，不在前端伪造送达/保存/健康；未实现能力显示缺条件/NOT_RUN。
4. 原型中托管/治理/AI 真实动作受前置 OpenSpec 阶段门禁与真实证据约束；当前只落地只读桥接与辅助流程，不把示例/截图当验收。

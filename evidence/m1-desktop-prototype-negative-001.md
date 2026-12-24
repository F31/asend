# 桌面原型权限/撤权/离线恢复/边界负向测试映射

- 时间：2026-12-24
- 范围：`m1-desktop-prototype` 任务 2.3（不改变 2.4 真实平台/模型 NOT_RUN 状态）
- 权限/认证负向：
  - `desktop_inbox_projects_conversations_drafts_and_local_read_state`：无令牌/错误令牌 401、Host/Origin 校验 403、POST/PUT 无 Origin 403、请求体超限、缺失数据库；文件发送新增无 Active 信任端点 403 `NOT_TRUSTED`、缺失本机路径 400 `INVALID_FILE_SEND`、缺失会话 404。
  - `desktop_serve_exposes_loopback_snapshot_api_and_static_ui`：各只读/写端点未认证 401、CSP/安全头、非法请求体与过期/非法令牌。
- 撤权/版本/权限负向：
  - `desktop_members_enforces_permissions_revocation_expiry_and_versions`：成员撤权/过期/版本冲突与写操作权限复核。
  - 群发/接力负向：未绑定目标 403 `NOT_TRUSTED`、非法成员/密钥/地址 400、超时 409 不消费操作键、操作键冲突 409。
- 离线/失败恢复负向：
  - 消息发送静默对端超时 409、原键重试、失败不消费操作键。
  - 接力连接失败自动重试一次、超时失败记录、过期拒绝、原键重试。
  - 群发静默成员超时与原键重试、失败不写操作记录。
  - 文件发送操作幂等重放/异请求冲突、暂停/继续非法状态与重放。
  - 运行时 start/stop/trust/revoke 边界、空闲握手超时不污染运行错误、Ctrl+C 优雅退出、强制终止恢复见已有 M0/Windows 证据。
- 文件/草稿/联系人边界：
  - 文件绑定未知 transfer 404、缺列旧库迁移；草稿超 4096 字节 400、孤立会话 404、空文本清除、操作冲突；联系人空名 400、只读/损坏保护；文件事件不含路径/内容。
- 验证：`cargo test -p asend-desktop --test snapshot desktop_send_message_over_loopback_runtimes_with_trust_and_idempotency --locked` 通过；全量 190 测试通过。
- 未覆盖/限制：真实平台/真实模型/宿主/屏幕阅读器/高 DPI 证据（2.4）与联合放行评审（3.1）仍 NOT_RUN；负向测试为回环/本机，不替代真实双机/断电/弱网平台验收。

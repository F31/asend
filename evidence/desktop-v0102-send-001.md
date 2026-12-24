# M0.4ek 桌面发送消息复用核心 send_envelope（D1.4 收口）

- 日期：2026-12-23
- 范围：`m1-desktop-v0102-loop` D1.4
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 边界：**桌面发送仅复用核心业务会话与 send_envelope（真实回环双运行时）；设备接力确认/离线/过期/失败流程 D4.2 未做。**

## 接口与规则

- `POST /api/v1/messages/send`（令牌+同源 Origin+写前权限复核）：
  - body `{operation_id, local_domain, local_peer, addr, target_domain, target_peer, target_endpoint, delivery(1..=3), text(1..=4096 bytes)}`。
  - 要求目标 `(domain,peer,endpoint)` 在本机 `bindings.json` 中为 `Active`；否则 403 `NOT_TRUSTED`；运行时运行中若本地域/Peer 不匹配 409 `RUNTIME_SUBJECT_MISMATCH`。
  - 加载/生成身份；`BindingStore` + `ProviderPolicy` + `BusinessConfig(envelope,durable_receipt)`；生成 Envelope：随机 `message_id` 由操作键派生确保幂等、`conversation_id` 同派生，`target`、`kind=1`、`text/plain`、ttl 60s、delivery 1/2/3，无 correlation/group/operation 扩展。
  - `prepare_outbound` 后调用 core `send_envelope`（内部连接、发 Envelope、接收回执、按等级写状态）；发送成功记录 `desktop-send.json` 操作（message_id/conversation_id/request_hash/state/result/endpoint_id/result_ms，原子写）。
  - 幂等：同 operation_id + 相同请求 → 返回已记录结果不重发；不同请求复用 → 409 `OPERATION_CONFLICT`；失败不写入成功记录；未认证/格式错误/未信任/存储错误映射 401/400/403/409/500。
  - 正文不写日志/证据；仅本地 `messages.db` 正常存储。
- 前端新增“发送消息”面板：本机域/Peer、对端地址、目标域/Peer/端点、投递等级、正文、发送按钮与状态/结果/错误显示（不清空失败正文）。
- 安全权限矩阵补充 `/api/v1/messages/send`。

## 验证

| 命令 | 退出码 | 结果 |
|---|---|---|
| `node crates/asend-desktop/tests/frontend_contract.mjs` | 0 | 通过 |
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 通过，**183 测试**（新增 desktop 1 个） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 126 passed, 0 failed |

## 测试覆盖

- 双桌面回环：各自生成身份 → 互相 Active 信任 → 启动 NodeRuntime → A POST 发送 delivery=3 → 返回 `Delivered`/result=2/目标端点；同操作键重放返回相同 message_id；不同正文复用操作键 409 `OPERATION_CONFLICT`；B `/api/v1/snapshot` 验证 1 条投递且 message_id/result=2 匹配；未认证 401；双方停止运行时；`desktop-send.json` 存在。

## 未测项/限制

- 仅 Envelope 基础文本发送与投递回执；未实现设备接力目标确认/离线/过期/失败/去重防回传（D4.2）、文件/群/AI/托管跨机流程（D4.3）。
- 发送目标必须是已 Active 信任端点（D3.1b 配对写入 pending 绑定后需显式激活/trust，当前通过 runtime/trust 或 CLI）；未支持多目标/群发重试/超时策略配置。
- 同 operation_id 但请求参数变化冲突依赖 request_hash（含正文哈希，不保存明文到操作记录）；未保存原始请求用于审计/重放展示；操作记录随发送增长无容量清理。
- 真实局域网/双机、断电/弱网、平台打包验收 NOT_RUN；D4.4/D5.2b/D5.4 仍待完成。

## 回退

还原 `crates/asend-desktop/{src/main.rs,assets/index.html,assets/app.js,tests/snapshot.rs,tests/frontend_contract.mjs}`、`docs/asend_V0.10.2_桌面端_威胁模型与权限矩阵.md`；还原 `m1-desktop-v0102-loop/tasks.md` D1.4 与 `WORK.md`；删除本证据与测试数据。

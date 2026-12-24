# M0.4eo 设备接力离线失败记录与过期禁用（D4.2b2a）

- 日期：2026-12-23
- 范围：`m1-desktop-v0102-loop` D4.2b2a（D4.2b2b 超时重试/真实跨机/弱网/断电/平台验收保持未完成）
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 边界：**本地离线发送失败记录与待确认窗口过期；不自动重试/不真实跨机/不做平台验收。**

## 变更

- `crates/asend-desktop/src/main.rs`：
  - 接力记录扩展 `expires_at_ms`（incoming pending 默认 now+300000；outgoing null）与 `failed_reason`（null 或 ≤128 字节字符串）；严格验证 14 字段；状态允许 `failed`/`expired`。
  - `relay_send`：`send_envelope` 失败时按 `NodeSendError` 映射 `CONNECT_FAILED/SEND_FAILED/RECEIPT_FAILED/STORE_FAILED`，写入 outgoing `state="failed"` 记录与 `failed_reason`，不写 operations（同操作键可重试），返回 409 `RELAY_FAILED`；成功仍记 operations。
  - 读模型 `relay_record_view`：pending 超过 `expires_at_ms` 显示 `state="expired"`、`expired=true`、`requires_explicit_action=false`；其他状态附 `expired`。
  - `relay_action`：pending 已过期或 state=expired 时持久化 `expired`/更新时间并返回 409 `RELAY_EXPIRED`；不再允许复制/忽略。
- 前端接力卡：显示失败原因与“已过期”；过期/失败记录不显示待确认按钮。
- 测试扩展：发送第二条 relay 到 B，修改 B `desktop-relay.json` 的 expires_at_ms=1 后 GET 显示 expired/expired=true/requires=false，copy 返回 409 `RELAY_EXPIRED`；停止 B 后 A 发送 relay 失败返回 409 `RELAY_FAILED`，A GET relay 出现 outgoing failed/`failed_reason=CONNECT_FAILED`。

## 验证

| 命令 | 退出码 | 结果 |
|---|---|---|
| `node crates/asend-desktop/tests/frontend_contract.mjs` | 0 | 通过 |
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 通过，183 测试 |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 126 passed, 0 failed |

## 未测项/限制

- D4.2b2b 未实现：连接/回执超时上界与自动重试队列、离线重连后手动重发、清空对端/撤销、弱网/断电/真实跨机/平台验收；失败只记录一次尝试，无重试动作（同 operation_id 可再次调用重试）。
- 过期只按读时/操作时判定并惰性持久化，无后台过期清理；过期阈值固定 300s，不可配置。
- `failed_reason` 仅分类码，不含错误详情/正文；失败记录正文仍存本地 relay 文件，无容量清理。
- 未真实浏览器端到端/平台/双机验收；其余 D3.1c/D3.8/D4.3/D4.4/D5.2b2/D5.4 仍 NOT_RUN。

## 回退

还原 `crates/asend-desktop/{src/main.rs,assets/app.js,tests/snapshot.rs}`；还原 `m1-desktop-v0102-loop/tasks.md` D4.2b2a/b 与 `WORK.md`；删除本证据与测试数据。

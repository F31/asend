# M0.4em 桌面设备接力真实回环投递/目标确认/去重闭环（D3.2 / D4.2a）

- 日期：2026-12-23
- 范围：`m1-desktop-v0102-loop` D3.2、D4.2a（D4.2b 离线/过期/超时失败/清空/真实跨机保持未完成）
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 边界：**真实回环双运行时投递与目标显式确认/忽略/去重；不自动复制、不自动执行命令、不自动打开链接；不做真实局域网/平台验收。**

## 接口与规则

- `POST /api/v1/relay/send`（令牌+同源 Origin+写前权限复核）：
  - body `{operation_id, local_domain, local_peer, addr, target_domain, target_peer, target_endpoint, delivery(1..=3), relay_kind(text|link|command), text(1..=4096 bytes)}`。
  - 目标须 Active 绑定（403 `NOT_TRUSTED`）；复用核心 `prepare_outbound`/`send_envelope`；content_type=`application/x-asend-relay+<kind>`；command 记录 `executable=false`；操作键+request_hash 幂等重放/冲突 409；结果记录 outgoing `sent/accepted/delivered`。
- 接收运行时：`serve_runtime_connection` 在 core `handle_message` 成功处理 Envelope 后，对 relay content_type 登记 incoming `pending_confirmation`（`confirmation=none`、`requires_explicit_action=true`、`executable=false`，按 message_id 去重；内容超 4096/空/非 UTF-8 不登记；不自动复制/执行/打开）。
- `GET /api/v1/relay`（令牌）：返回记录、`counts.incoming_pending/total` 与 `rules{auto_copy:false, auto_execute:false, auto_open_link:false}`。
- `POST /api/v1/relay/{message_id}/copy|ignore`（令牌+Origin+权限复核）：仅 incoming `pending_confirmation` 可确认；copy 置 `copied`/ignore 置 `ignored`；同状态幂等重放；已确认后另一动作 409 `INVALID_RELAY_STATE`；未知 404；写 `desktop-relay.json` 原子持久化。
- 前端：发送区新增接力类型选择与“发送设备接力”按钮；接力列表显示方向/类型/状态/文本、需显式处理提示、复制到剪贴板/忽略按钮；仅用户点击复制时尝试 `navigator.clipboard.writeText`，不自动执行/打开；刷新同步重载。
- 安全权限矩阵补充 relay GET/send/copy/ignore。

## 测试覆盖

- 扩展现有双桌面回环测试：A 发送 command 接力 delivery=3 → 响应 outgoing/delivered/executable=false；同操作键重放同 message_id；不同正文复用操作键 409 `OPERATION_CONFLICT`；B 收到 incoming `pending_confirmation`/`confirmation=none`/`requires_explicit_action=true`/`executable=false`/规则全 false；B ignore 200、重放 200、再 copy 409 `INVALID_RELAY_STATE`；A 侧记录 delivered；`desktop-relay.json` 落盘。

## 验证

| 命令 | 退出码 | 结果 |
|---|---|---|
| `node crates/asend-desktop/tests/frontend_contract.mjs` | 0 | 通过 |
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 通过，183 测试（测试扩展） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 126 passed, 0 failed |

## 未测项/限制

- D4.2b 未实现：离线判定/重试/过期清理/超时失败展示、清空记录不撤销对端、同步设置实际执行、真实跨机/弱网/断电/平台验收；发送失败仅映射 409 `RELAY_FAILED`，无重试队列。
- 显式 `copy` 仅由前端用户点击时尝试浏览器 `navigator.clipboard`（可能因安全上下文/权限失败被静默忽略），后端不写系统剪贴板；真实平台剪贴板适配 D4.4 未做；`Ctrl+Alt+V` 快捷 D5.2b2 未实现。
- 命令仅展示与标记 `executable=false`，未做敏感信息内容检测/链接安全检查；接收记录以明文存 `desktop-relay.json`，无容量清理；消息正文不入日志/证据。
- 去重仅按 `message_id`（同操作键确定性派生）+ 操作记录；无对端回传防环的显式来源标记/跳过自身端点验证。
- 未真实浏览器端到端、真实双机、平台/断电验收；D3.8/D4.3/D4.4/D5.4 仍 NOT_RUN。

## 回退

还原 `crates/asend-desktop/{src/main.rs,assets/index.html,assets/app.js,tests/snapshot.rs,tests/frontend_contract.mjs}`、`docs/asend_V0.10.2_桌面端_威胁模型与权限矩阵.md`；还原 `m1-desktop-v0102-loop/tasks.md` D3.2/D4.2a/b 与 `WORK.md`；删除本证据与测试数据。

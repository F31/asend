# M0.4ej 桌面配对会话与显式双向核验（D3.1b）

- 日期：2026-12-23
- 范围：`m1-desktop-v0102-loop` D3.1b（D3.1c 二维码图像/相机/真实局域网平台保持未完成）
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 边界：**真实 TLS 配对会话与显式对端码核验（回环双桌面验证）；不自动确认、不渲染二维码图像、不做真实局域网/平台验收。**

## 接口与流程

- `POST /api/v1/connect/session/start`（令牌+同源 Origin+写前权限复核；运行时须停止，否则 409 `RUNTIME_RUNNING`）：
  - body `{mode:"listen"|"connect", listen?|addr?, domain, peer}`；严格校验该模式仅给对应地址。
  - 加载/生成身份；`mode=listen` 绑定 TCP 并调用 core `accept_pairing`（`PAIR_ALPN`），`mode=connect` 调用 `connect_pairing`；随后 `PairingChannel::start` 交换信息帧。
  - 返回 `session_id`、`mode`、`local_code`、`remote_code_preview`、`remote_endpoint_id`、`state="awaiting_confirmation"`、`requires_explicit_confirmation=true`、120s 窗口；会话保留在内存等待显式确认，不自动核验/绑定。
- `POST /api/v1/connect/session/{id}/confirm`（令牌+Origin+权限复核；运行时须停止）：
  - body 仅 `{remote_code}`；从会话表一次性取出 `PairingChannel`，调用 core `confirm(Some(remote_code),1,now)` 显式核验；错误 409 `PAIRING_FAILED`，不存在 404 `PAIRING_SESSION_NOT_FOUND`，非法 session/body 400。
  - `PairingOutcome::Confirmed` 后调用 `register_pending_if_confirmed` 写入 `bindings.json`，保存并返回 `state="confirmed"`、`remote_endpoint_id`、`bindings` 数量。
- `POST /api/v1/connect/session/{id}/cancel`：丢弃会话并发送取消（忽略结果），不写绑定，返回 `state="cancelled"`。
- 前端：“连接与邀请”面板增加配对模式/监听或对端地址/本机域 Peer/建立会话、本机码与对端码预览显示、对端码输入+确认、取消按钮与错误状态；提示“对端码需人工核对，不自动绑定”。
- 安全权限矩阵补充 session start/confirm/cancel 行。

## 测试

- 新增独立双桌面回环集成测试：
  - 启动两个 `asend-desktop serve` 进程及各自令牌/数据目录；未认证 start 401、非法 mode 400、缺失 session confirm 404。
  - 监听/连接并发 `session/start`，双方返回 200/awaiting_confirmation；断言 `local_code == 对方 remote_code_preview`、端点 64 hex。
  - 双方并发 confirm 各自对端码，均 200/confirmed/bindings=1；双方 `bindings.json` 各 1 条 pending 绑定，端点与对方 remote_endpoint_id 一致。
  - 缺失 session cancel 404；前端静态断言 session start 路径。
- `node crates/asend-desktop/tests/frontend_contract.mjs` 仍通过（更新假 DOM 元素清单）。

## 验证

| 命令 | 退出码 | 结果 |
|---|---|---|
| `node crates/asend-desktop/tests/frontend_contract.mjs` | 0 | 通过 |
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 通过，**182 测试**（新增 desktop 1 个） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 126 passed, 0 failed |

## 未测项/限制

- D3.1c 未实现：二维码图像渲染/相机扫描、邀请分享/剪贴板、真实局域网/双机平台配对与超时人工观察验收；当前配对码为文本。
- 配对 `start` HTTP 请求会阻塞直到对端 TLS 连接/信息交换完成（最长 core 120s 窗口）；无后台会话列表/进度轮询/并发多会话上限；会话表仅在确认/取消时移除，过期/失败残留需进程退出清理（未实现定期清理）。
- 失败路径未覆盖错误对端码后的重试（会话被消费）、取消握手对端行为、超时过期（未等待 120s）、配对连接上限/并发拒绝；未验证 runtime 运行中配对拒绝的真实竞态。
- 绑定落盘为 pending（300s），未在配对后自动激活/验证业务会话；未接入二维码/分享/真实用户核验流程。
- 未真实浏览器端到端、双机/平台/断电验收；其余 D3/D4/D5 未完成项保持 NOT_RUN。

## 回退

还原 `crates/asend-desktop/{src/main.rs,assets/index.html,assets/app.js,tests/snapshot.rs,tests/frontend_contract.mjs}`、`docs/asend_V0.10.2_桌面端_威胁模型与权限矩阵.md`；还原 `m1-desktop-v0102-loop/tasks.md` D3.1b/c 与 `WORK.md`；删除本证据。

# M0.4ex 群消息桌面发送/回环真实投递（D4.3b1）

- 日期：2026-12-23
- 范围：`m1-desktop-v0102-loop` D4.3b1（D4.3b2 文件/托管/治理真实双机/平台保持未完成）
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 边界：**回环双桌面运行时群发验证；不声称真实双机/平台验收；UI 当前仅支持单成员。**

## 接口与规则

- `POST /api/v1/group/send`（令牌+同源 Origin+写前权限复核）：
  - body `{operation_id, local_domain, local_peer, conversation_id, members[{domain,peer,endpoint,addr,key}], text}`；成员 1..=32；所有域/Peer/会话/密钥非零；text 1..=4096 字节。
  - 每个成员须在本机 `bindings.json` 中为 Active（否则 403 `NOT_TRUSTED`）；sender 不可与成员重复；密钥 16 字节。
  - 复用 core `FixedGroup`、`GroupEndpointKeys`、`dispatch_fixed_group_scheduled`（配置 `durable_receipt/envelope/group_v1`、delivery=3、epoch=1、LoadControl(8)/TrafficScheduler、quota=64）；不重复协议状态机。
  - 操作键 `desktop-group.json` 记录 request_hash/message_id/conversation_id/delivered/offline/failed；相同请求幂等重放，不同请求复用 409 `OPERATION_CONFLICT`；存储/参数错误映射 400/409/500。
- `GET /api/v1/flows` 群流程更新为 local=true/loopback=true、dual_machine=false、缺 `dual_machine_platform`。
- 前端发送区新增群会话 ID、单成员群密钥、发送群消息按钮与结果状态（使用当前发送目标/正文）。
- 安全权限矩阵补充 group/send。

## 验证

| 命令 | 退出码 | 结果 |
|---|---|---|
| `node crates/asend-desktop/tests/frontend_contract.mjs` | 0 | 通过 |
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 通过，183 测试 |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 126 passed, 0 failed |

## 测试覆盖

- 扩展双桌面回环测试：A POST group/send（1 成员 B、密钥 16 字节、delivery=3）→ 200 delivered=1/offline=0/failed=0；同操作键重放同一 message_id；不同正文复用操作键 409 `OPERATION_CONFLICT`；B `/api/v1/snapshot` 收到该 group message_id 的投递；`desktop-group.json` 落盘。

## 未测项/限制

- UI 仅支持单成员群发，未支持多成员动态表单/成员管理/群 epoch 更新/密钥分发；后端支持最多 32 成员但无群组持久化/群列表投影。
- 群成员 Active 绑定要求由桌面校验；未按 D3.5 成员权限规则（scope/allow/deny）逐成员再核权；无群管理员权限。
- 回环双进程测试通过不等于真实双机/局域网/弱网/断电/平台验收；`dual_machine_verified` 仍 false。
- 未实现文件/托管/治理真实双机流程（D4.3b2）、D3.1c 二维码、D3.8 门禁动作、D5.4 真实验收；错误路径部分未覆盖（如成员重复/密钥冲突/离线回退计数）。

## 回退

还原 `crates/asend-desktop/{src/main.rs,assets/index.html,assets/app.js,tests/snapshot.rs,tests/frontend_contract.mjs}`、`docs/asend_V0.10.2_桌面端_威胁模型与权限矩阵.md`；还原 `m1-desktop-v0102-loop/tasks.md` D4.3b1/b2 与 `WORK.md`；删除本证据与测试数据。

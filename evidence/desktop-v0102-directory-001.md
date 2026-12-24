# M0.4dw 桌面通讯录/设备能力只读投影（D2.2）

- 日期：2026-12-23
- 范围：`m1-desktop-v0102-loop` D2.2
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 边界：**仅投影实际存在的设备绑定与显式不可用分区；不伪造联系人/群组/助手/在线状态/名称信任。**

## 变更

- `crates/asend-core/src/pairing.rs`：新增 `BindingEntry` 与 `BindingStore::entries(now)`：按 domain/peer/endpoint 排序，返回 Active/Pending 与 Pending 过期标记（Expired 由桌面投影判定），`expires_at_secs`、不改 `bindings.json` 格式；新增 core 测试覆盖 active/pending/expired/revoked。
- `crates/asend-desktop/src/main.rs`：新增需令牌 `GET /api/v1/directory`：
  - `devices`：实际绑定端点（domain/peer/endpoint/state/expired/expires_at_secs；`name=null`、`name_trusted=false`、无在线状态）；无 `bindings.json` 时为空；损坏返回 500 `CORRUPT_BINDINGS`。
  - `revoked_endpoints`：撤销端点列表。
  - `sections.contacts/groups/assistants/apps/nearby`：`state="unavailable"`、`reason_code="NOT_IMPLEMENTED"`、`items=[]`。
  - `capabilities`：`bindings=true`，其余 false（`presence=false`）。
- 前端：新增“通讯录与设备”面板，渲染设备（无名称显示“未命名设备”、状态、端点/主体、名称未验证/无在线能力）、撤销端点、未接入分区、错误；刷新同步重载。
- 测试：core 新增绑定条目测试；desktop 扩展目录未认证 401、Active/Pending 投影、撤销端点、未接入分区、能力标志、名称 null/未信任、无正文、快照 counts 不变、静态资源断言。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 通过，**176 测试**（新增 core 1 个） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 126 passed, 0 failed |

## 未测项/限制

- 联系人、群组、助手、应用、附近设备真实投影未实现；在线/休眠/忙碌/不可用等状态无真实来源，全部不伪造（presence=false）。
- 名称均不可信/缺失；未接入身份显示名解析与信任确认；未授权字段隐藏规则未定义（当前无此类字段）。
- 仅读本地 `bindings.json` 列表，不启动 mDNS/实时发现，不校验绑定到期自动清理；过期状态按当前时间计算。
- 未做真实浏览器端到端、CSP/可访问性、双机、Windows/macOS/Linux 平台验收；其余页面/动作、NodeRuntime 托管仍 NOT_RUN。
- 未增加 `bindings.json` 写入/撤销动作（仍由 CLI 维护）；桌面端只读展示。

## 回退

还原 `crates/asend-core/src/pairing.rs`、`crates/asend-core/tests/pairing.rs`、`crates/asend-desktop/{src/main.rs,assets/index.html,assets/app.js,tests/snapshot.rs}`；还原 `m1-desktop-v0102-loop/tasks.md` D2.2 与 `WORK.md`；删除本证据。

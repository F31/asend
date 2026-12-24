# M0.4ez 群多成员表单 UI 切片（D4.3b2a）

- 日期：2026-12-23
- 范围：`m1-desktop-v0102-loop` D4.3b2a（D4.3b2b 文件/托管/治理真实双机与平台验收保持未完成）
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 边界：**仅群发 UI 多成员输入解析；后端能力此前已支持 1..=32 成员；不做真实双机/平台验收。**

## 变更

- `assets/index.html`：群发区新增“额外成员”textarea（每行 `domain peer endpoint addr key`），留空时使用上方单成员目标字段+密钥。
- `assets/app.js`：
  - 新增 `parseGroupMembers()`：空则回退单成员结构；非空按行/空格/逗号解析，要求每行 5 个字段，否则抛 `INVALID_GROUP_MEMBER_LINE`。
  - `sendGroup` 使用解析后的 `members` 数组提交 `/api/v1/group/send`；错误显示状态。
- `tests/frontend_contract.mjs`：新增 `/api/v1/group/send` mock 与多成员输入；点击发送后断言请求 `members.length=2`、状态“已投递 2”。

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

- UI 不提供成员增删行编辑器，仅 textarea 文本；未校验输入与上方本机/目标的重复、密钥非零/Active 绑定在 UI 侧（后端会校验并报错）；文本域格式错误仅显示 generic 错误码。
- 未实现群成员列表/保存/epoch 更新/密钥分发；群流程仍为回环验证，双机 false。
- D4.3b2b 未实现：文件真实传输、托管/治理真实双机、平台验收；D3.1c 二维码/相机、D3.8 门禁动作、D5.4 平台/双机/断电未完成。

## 回退

还原 `crates/asend-desktop/{assets/index.html,assets/app.js,tests/frontend_contract.mjs}`；还原 `m1-desktop-v0102-loop/tasks.md` D4.3b2a/b 与 `WORK.md`；删除本证据。

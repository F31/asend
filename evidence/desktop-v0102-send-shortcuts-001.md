# M0.4el 发送键盘快捷切片（D5.2b1）

- 日期：2026-12-23
- 范围：`m1-desktop-v0102-loop` D5.2b1（D5.2b2 Ctrl+Alt+V/剪贴板与真实屏幕阅读器/高DPI/浏览器验收仍待完成）
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 边界：**仅发送表单本地键盘交互；不实现剪贴板/接力快捷、不自动确认目标、无真实浏览器验收。**

## 变更

- `assets/index.html`：发送表单说明补充 Enter 发送、Shift+Enter 换行、Ctrl/⌘+Alt+S 聚焦正文。
- `assets/app.js`：
  - `#send-text` keydown：Enter（无 Shift/Ctrl/Meta/Alt）阻止默认并调用 `sendMessage()`；Shift+Enter 保持换行。
  - 全局 keydown：Ctrl/⌘+Alt+S 聚焦并选择发送正文，提示“确认目标与投递等级后按 Enter 发送”；不清空/不自动发送。
- `tests/frontend_contract.mjs`：新增 `/api/v1/messages/send` mock；断言 Ctrl+Alt+S 聚焦发送正文、Enter 发出请求并显示 Delivered/清空正文、Shift+Enter 不触发发送。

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

- Ctrl+Alt+V 剪贴板/接力快捷未实现（依赖 D3.2 设备接力接收/待复制记录与 D4.4 平台剪贴板）；不伪造复制/粘贴。
- Enter 发送仍要求表单已填入有效本机/目标/地址/端点/正文；不自动填充、不自动确认；真实浏览器键盘事件与焦点行为未执行端到端（仅 Node 最小 DOM 桩）。
- 真实屏幕阅读器、高 DPI、平台快捷键拦截/冲突/输入法组合未验收；D5.2b2/D5.4 仍 NOT_RUN。
- 其余设备接力（D3.2/D4.2）、托管/恢复动作（D3.8）与真实双机/平台验收未完成。

## 回退

还原 `crates/asend-desktop/{assets/index.html,assets/app.js,tests/frontend_contract.mjs}`；还原 `m1-desktop-v0102-loop/tasks.md` D5.2b1/b2 与 `WORK.md`；删除本证据。

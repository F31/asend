# M0.4fa 后台标签页标题交替提醒回退（D4.4b2b2b1）

- 日期：2026-12-23
- 范围：`m1-desktop-v0102-loop` D4.4b2b2b1（D4.4b2b2b2 真实任务栏/文件发送/平台验收保持未完成）
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 边界：**浏览器标签页标题交替提示回退；不声称真实操作系统任务栏闪烁。**

## 变更

- `assets/app.js`：
  - `syncBadge` 计算 `currentTodoTitle`（未读+接力待办 >0 时为 `(n) asend 桌面端`），通过 `syncAttention()` 更新标题。
  - 页面隐藏且存在待办、且未启用 `prefers-reduced-motion: reduce` 时，每 1s 在待办标题与 `● ` 前缀间交替；恢复可见/待办清空/减少动态时立即停止定时器并还原标题。
  - 监听 `visibilitychange`。
- `tests/frontend_contract.mjs`：vm 上下文补 `setInterval/clearInterval`，document 补 `hidden`；断言隐藏后 1.05s 标题以 `● ` 开头，恢复可见后还原 `(1) asend 桌面端`。

## 验证

| 命令 | 退出码 | 结果 |
|---|---|---|
| `node crates/asend-desktop/tests/frontend_contract.mjs` | 0 | 通过（新增 1.05s 定时断言） |
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 通过，183 测试 |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 126 passed, 0 failed |

## 未测项/限制

- Node 桩仅为浏览器标题行为模拟；未在真实浏览器/隐藏标签/系统任务栏验证视觉闪烁、节流定时器、标签切换行为。
- 未实现真实操作系统任务栏闪烁/窗口请求注意力 API（浏览器不可用/未接 Tauri）、真实事件通知链路、真实文件发送与选择器联动、平台剪贴板差异、真实屏幕阅读器/高 DPI/平台验收；D4.4b2b2b2/D5.2b2b/D5.4 仍 NOT_RUN。
- 未实现偏好开关控制标题提醒（仅受减少动态与是否有待办约束）。
- D3.1c 二维码/相机、D3.8 托管/恢复动作、D4.3b2b 文件/托管/治理真实双机、D5.4 双机/断电/弱网未完成。

## 回退

还原 `crates/asend-desktop/{assets/app.js,tests/frontend_contract.mjs}`；还原 `m1-desktop-v0102-loop/tasks.md` D4.4b2b2b1/b2 与 `WORK.md`；删除本证据。

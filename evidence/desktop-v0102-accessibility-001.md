# M0.4eh 桌面前端键盘/焦点/响应式切片（D5.2a）

- 日期：2026-12-23
- 范围：`m1-desktop-v0102-loop` D5.2a（D5.2b 发送/剪贴板快捷键及真实屏幕阅读器/高 DPI/浏览器验收保持未完成）
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 边界：**实现可用的键盘导航、焦点样式、语义标签、客户端快速筛选与 1100 折叠布局；真实屏幕阅读器/高 DPI/浏览器与发送/剪贴板快捷键 NOT_RUN。**

## 变更

- `assets/index.html`：`skip-link` 跳到 `#main`；`main#main tabindex="-1"`；新增带 `<label>` 的 `#quick-filter`；补充节标题 `aria-labelledby`、状态 `role="status"`；修正旧“只读快照”边界说明。
- `assets/style.css`：全控件 `:focus-visible` 3px 轮廓；skip-link 聚焦显眼；`[hidden]` 强制隐藏；筛选输入样式；`@media (max-width:1100px)` 折叠侧栏/隐藏小字/缩窄列表/单列偏好/减小详情内边距；`prefers-reduced-motion`、`prefers-contrast: more`、`forced-colors: active` 适配。
- `assets/app.js`：`applyQuickFilter` 对 inbox/notices/assistant/members/files/directory/devices/projections/runtime-info 卡片按文本客户端筛选；全局 `keydown` Ctrl/⌘+K 聚焦并选择筛选框、Esc 清除并失焦；输入事件实时筛选。
- 测试：`frontend_contract.mjs` 扩展假 DOM 焦点/隐藏属性、document keydown、快捷键/筛选断言并通过；Rust desktop 静态测试断言 `skip-link`、`quick-filter`、`main`、`:focus-visible`、1100、reduced-motion、contrast 样式。

## 验证

| 命令 | 退出码 | 结果 |
|---|---|---|
| `node crates/asend-desktop/tests/frontend_contract.mjs` | 0 | 通过 |
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 通过，181 测试 |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 126 passed, 0 failed |

## 未测项/限制

- D5.2b 未实现：Enter/Shift+Enter 发送/换行、Ctrl+Alt+S/V 发送/粘贴快捷键依赖 D3.2 设备接力与 D4.4 剪贴板/平台适配；当前未绑定以免伪造功能。
- 真实屏幕阅读器（NVDA/VoiceOver/Orca）、高 DPI 硬件缩放、真实浏览器键盘/焦点/1100 折叠渲染与可访问性审计未执行（环境无浏览器）；仅静态契约与 Node 最小 DOM 桩验证。
- 客户端筛选仅按已渲染卡片文本过滤，不改变后端状态/分页；无显式“无结果”占位；不覆盖尚未实现功能页。
- 未接 Windows/macOS/Linux 平台窗口/任务栏/剪贴板；D5.4 真实验收仍 NOT_RUN。

## 回退

还原 `crates/asend-desktop/{assets/index.html,assets/style.css,assets/app.js,tests/snapshot.rs,tests/frontend_contract.mjs}`；还原 `m1-desktop-v0102-loop/tasks.md` D5.2a/b 与 `WORK.md`；删除本证据。

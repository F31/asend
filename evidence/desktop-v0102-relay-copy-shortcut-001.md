# M0.4er 接力人工复制快捷键切片（D5.2b2a）

- 日期：2026-12-23
- 范围：`m1-desktop-v0102-loop` D5.2b2a（D5.2b2b 真实剪贴板平台/屏幕阅读器/高DPI/浏览器验收保持未完成）
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 边界：**快捷键只定位并聚焦最新待确认接力的复制按钮；不自动读取/写入剪贴板、不自动执行命令、不自动打开链接。**

## 变更

- `assets/index.html`：发送/接力说明补充 Ctrl/⌘+Alt+V 定位最新待确认接力且不自动复制/执行/打开。
- `assets/app.js`：
  - `loadRelay` 清空并按最新记录顺序记录首个待确认接力的复制按钮 `latestRelayCopy`。
  - 全局 keydown 新增 Ctrl/⌘+Alt+V：阻止默认行为，重新加载接力列表，聚焦最新待确认复制按钮并提示人工核对后点击；无待确认时提示“暂无待确认接力”。
  - 普通 Ctrl+V 未绑定，保留浏览器原生粘贴；复制仍仅在用户点击按钮时调用 `relayAction("copy")` 并尝试 `navigator.clipboard.writeText`。
- `tests/frontend_contract.mjs`：mock `/api/v1/relay` 返回一条待确认 incoming 记录与 `navigator.clipboard` 桩；断言 Ctrl+Alt+V 聚焦复制按钮、提示人工核对、未发出 `/copy` 自动请求。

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

- 未做真实系统剪贴板/平台快捷键拦截/冲突/输入法与浏览器安全上下文（`navigator.clipboard` 可能被拒绝）验收；Ctrl+Alt+V 仅聚焦，不自动复制。
- 未实现真实屏幕阅读器/高 DPI/浏览器端到端；D5.2b2b/D5.4 仍 NOT_RUN。
- 若最新记录状态刷新延迟或列表加载失败，快捷键只显示提示；多待确认记录仅定位最新一条。
- D3.1c 二维码图像/相机、D3.8 托管/恢复动作、D4.3/D4.4 真实跨端/平台验收仍未完成。

## 回退

还原 `crates/asend-desktop/{assets/index.html,assets/app.js,tests/frontend_contract.mjs}`；还原 `m1-desktop-v0102-loop/tasks.md` D5.2b2a/b 与 `WORK.md`；删除本证据。

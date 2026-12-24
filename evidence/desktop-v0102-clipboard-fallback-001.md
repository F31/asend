# M0.4fk 浏览器剪贴板 execCommand 回退（D5.2b2b1）

- 日期：2026-12-23
- 范围：`m1-desktop-v0102-loop` D5.2b2b1（D5.2b2b2 真实平台/屏幕阅读器/高 DPI/浏览器验收保持未完成）
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 边界：**仅用户显式点击复制时的浏览器剪贴板回退；不自动写入剪贴板；不声称真实平台适配验收。**

## 变更

- `assets/app.js`：
  - 新增 `copyTextFallback(text)`：当 `document.execCommand`/`createElement`/`document.body.appendChild` 可用时，创建只读定位隐藏 textarea、写入文本、`select()`、`document.execCommand("copy")`；仅返回 `true` 视为成功；随后移除临时节点并尝试恢复复制前焦点；API 缺失抛 `CLIPBOARD_UNAVAILABLE`，执行失败抛 `CLIPBOARD_WRITE_FAILED`。
  - 新增 `writeClipboardText(text)`：优先 `navigator.clipboard.writeText`；异常映射 `CLIPBOARD_WRITE_FAILED`；不可用时走回退。
  - `relayAction` copy 仅在 `writeClipboardText` 成功后调用后端 `/copy` 确认；原状态提示/失败不确认逻辑保持。
- `tests/frontend_contract.mjs`：Element 增加 `appendChild/removeChild/remove/setAttribute`、`parentNode/style`；document 增加 `body`；新增回退用例：置 `navigator.clipboard=undefined`，mock `document.execCommand("copy")` 从临时 textarea 读取文本并返回 true；断言剪贴板文本正确、临时节点已移除、后端 copy 确认调用增加。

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

- 未在真实浏览器/非安全上下文/隐藏文档/不同平台（Windows/macOS/Linux）验证 `execCommand("copy")` 行为与焦点恢复；Node 桩仅模拟返回 true。
- 未测 `execCommand` 抛异常路径（返回 false 与不可用路径已断言不确认后端 copy）；未测 textarea 样式在真实布局的影响。
- 未实现真实系统剪贴板平台差异/权限提示/屏幕阅读器/高 DPI/浏览器验收；D5.2b2b2/D5.4 仍 NOT_RUN。
- 剪贴板回退不改变既有“只复制、不自动执行/打开”约束。

## 回退

还原 `crates/asend-desktop/{assets/app.js,tests/frontend_contract.mjs}`；还原 `m1-desktop-v0102-loop/tasks.md` D5.2b2b1/b2 与 `WORK.md`；删除本证据。

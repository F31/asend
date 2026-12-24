# M0.4es 浏览器剪贴板显式复制成功门槛（D4.4a）

- 日期：2026-12-23
- 范围：`m1-desktop-v0102-loop` D4.4a（D4.4b 系统通知/声音/任务栏/文件选择器/真实平台剪贴板保持未完成）
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 边界：**仅浏览器显式点击复制且剪贴板写入成功后，后端才标记接力为 copied；不自动读取/写入剪贴板。**

## 变更

- `assets/app.js`：
  - `relayAction("copy")` 顺序改为：先检查 `navigator.clipboard.writeText` 可用 → 用户点击手势内 `await writeText(record.text)` → 成功后才 POST `/api/v1/relay/{id}/copy` 确认。
  - 剪贴板不可用显示 `剪贴板不可用：未写入，也未标记为已复制`；写入失败显示 `剪贴板写入失败：未标记为已复制`；不发起后端 copy 确认。
  - `ignore` 与 Ctrl/⌘+Alt+V 行为不变（快捷键仅聚焦复制按钮，不自动写入）。
- `assets/index.html`：说明补充“复制仅在浏览器剪贴板写入成功后确认”。
- `tests/frontend_contract.mjs`：`navigator.clipboard.writeText` 记录写入文本；增加 `/copy` mock；Ctrl+Alt+V 聚焦后点击按钮，断言写入 `pending relay` 并发出后端 `/copy` 请求；快捷键本身未自动 copy 的断言保留。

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

- 未在真实浏览器/平台验证 `navigator.clipboard` 权限/安全上下文/写入失败场景与系统剪贴板实际内容；仅 Node 桩模拟成功路径。
- 若浏览器剪贴板写入成功但随后后端 `/copy` 确认失败，剪贴板已写入但记录未标记（重试/刷新需用户重新确认），无两阶段回滚。
- D4.4b 未实现：系统通知、试听音频/音量、任务栏闪烁、应用角标、文件选择器、真实平台剪贴板/快捷键冲突；真实屏幕阅读器/高 DPI/浏览器验收仍 NOT_RUN。
- D3.1c 二维码图像/相机、D3.8 托管/恢复动作、D4.3 真实跨端流程、D5.4 真实验收未完成。

## 回退

还原 `crates/asend-desktop/{assets/index.html,assets/app.js,tests/frontend_contract.mjs}`；还原 `m1-desktop-v0102-loop/tasks.md` D4.4a/b 与 `WORK.md`；删除本证据。

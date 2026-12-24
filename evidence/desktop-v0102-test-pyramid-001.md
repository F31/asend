# M0.4eg 桌面前端契约测试与测试金字塔补齐（D5.3）

- 日期：2026-12-23
- 范围：`m1-desktop-v0102-loop` D5.3
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 环境：Node v22.23.1 可用；无 Chromium/Chrome/Firefox 可执行文件，真实浏览器端到端保持 NOT_RUN
- 边界：**新增 Node 最小 DOM/fetch 前端契约测试；未执行真实浏览器渲染/CSP/无障碍端到端。**

## 新增

- `crates/asend-desktop/tests/frontend_contract.mjs`：
  - 用 Node `vm` + 最小假 DOM/`fetch` 桩加载 `assets/app.js`（不联网、不依赖 npm 包）。
  - 验证初始并行加载的 12 个只读/设置端点均携带 `X-Asend-Token`：snapshot、preferences、notices、inbox、assistant、members、files、devices、directory、hosting、recovery、runtime。
  - 验证渲染：API v1 连接态、消息/投递计数、投递卡、收件箱未读状态、文件空态、runtime stopped。
  - 验证交互：点击未读筛选发起 `/api/v1/inbox?filter=unread`；保存偏好发送 PUT 且 body `base_revision=0` 并显示修订 1；空公告发布提示校验。
- 运行命令：`node crates/asend-desktop/tests/frontend_contract.mjs` → 退出码 0，输出 `frontend contract ok: initial loads, auth header, filters, preferences save, validation`。
- 既有测试层：核心 181 个 cargo 测试（含文件/配对/存储/桌面集成/动作契约/HTTP）；本次未改 Rust 代码，未重跑完整 cargo 套件以外的新增项，但 `node` 脚本通过。
  - 注：本次变更仅新增 JS 测试文件与文档；上次完整验证为 `cargo fmt/check/test/clippy`（181 通过）与 `openspec validate --all --strict`（126/126）。

## 未测项/限制

- 真实浏览器端到端（DOM 实际渲染、CSP、同源 Origin 自动携带、键盘/焦点/屏幕阅读器、高 DPI、1100 折叠）未执行，因环境无浏览器；D5.2/D5.4 仍保持未完成。
- 前端契约测试为最小 DOM 桩，不覆盖真实布局/样式/事件冒泡/无障碍语义；未引入 Playwright/jsdom 等依赖。
- 未验证真实双机/断电/弱网/撤权/版本竞争平台行为；相关项继续 `NOT_RUN`。
- Node 仅本机环境存在；后续 CI 若需运行该脚本需显式保证 Node 可用，否则该项应标注 NOT_RUN。

## 回退

删除 `crates/asend-desktop/tests/frontend_contract.mjs`；还原 `openspec/changes/m1-desktop-v0102-loop/tasks.md` D5.3 与 `WORK.md`；删除本证据。

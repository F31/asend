# UI-GUIDE-01 交付门槛复核：layout / live_browser 真实浏览器验收

2026-12-25，任务 **UI-GUIDE-FINAL-01**（V01～V06 完成后的交付门槛收尾，不是新增 V 卡）。基线 `ffc26a9`；保留 V01～V06 未提交改动与原有未跟踪 `evidence/UI-GUIDE-01/`。本轮只补交付门槛要求的 `layout.mjs` 几何验收与 `live_browser.mjs` 真实接口/可访问性验收，并确保输出到独立证据目录，不覆盖历史 `evidence/UI-01/`。未提交、未推送、未切换分支。

环境：WSL2 Linux，Node v22.23.1，Rust/Cargo 1.96.0；真实 Chrome 为 Windows Chrome via WSL headless；`CHROME_PATH=/mnt/c/Program Files/Google/Chrome/Application/chrome.exe`。

## 1. 红灯：旧验收测试与新界面的真实差异

先把两份测试的输出临时重定向到 `evidence/UI-GUIDE-FINAL-001/red/`，保持历史 `evidence/UI-01/` 不变：

- `layout.mjs` 首跑退出 **1**（`red/layout.log`）：几何输出 `[1440,900,78,320,278,false]`。真实原因：V02 已加入跨日分隔节点，`#timeline` 的 `children.length` 为 33；旧断言仍要求 `children.length===32`，把新增的分隔节点误判为多出消息。改为统计真实 `.event` 节点 `===32`（更强语义，且不再依赖分隔节点数量）。
- `live_browser.mjs` 首跑退出 **1**（`red/live-browser.log`）：真实双服务器与 101 条历史、双向 TLS 文件发送、未读/草稿/联系人/共享文件等 10 项断言中仅 2 项失败：
  - `fileDirection:false`：旧断言写死 V06 前文案“接收 · 文件 1 个 · ”，V06 新任务行展示“接收 · 大小 · SAVED · 进度待获取 · 保存证据 有”。
  - `filesNavVisible:false`：旧断言要求尚未展开折叠区时 `#files-events` 可见文本包含 SAVED；V06 将事件日志按交付门槛移入默认折叠的 `#files-secondary`。
  - 这是验收断言未迁移，不是产品回归。更新为验证 V06 真实任务行（`state-SAVED` 且含“接收”“保存证据 有”）、展开次要区后事件日志可见含 SAVED、点击真实任务行打开“文件任务”弹窗并显示“方向：接收 / 保存证据 有”。

## 2. 变更文件

- `crates/asend-desktop/tests/layout.mjs`
  - 输出目录支持 `ASEND_LAYOUT_OUT`，默认改为独立目录 `evidence/UI-GUIDE-FINAL-001`，不再默认写入历史 `evidence/UI-01/`。
  - 时间线断言由 `#timeline.children.length===32` 改为 `#timeline.querySelectorAll(".event").length===32`，保留原有 32 条消息、发送按钮可达、无横向溢出、无脚本错误与四视口几何检查。
- `crates/asend-desktop/tests/live_browser.mjs`
  - 输出目录支持 `ASEND_LIVE_OUT`（默认 `evidence/UI-GUIDE-FINAL-001`），高分屏截图与普通截图均写入该目录，不再写入历史 `evidence/UI-01/`。
  - 迁移 V06 文件断言：真实文件行方向/保存证据、折叠事件区展开后可见 SAVED、真实文件任务弹窗内容；新增 `fileEventsVisible`、`fileDialogVisible` 交互断言。
- 新增 `evidence/UI-GUIDE-FINAL-001/`：
  - `layout.log`、`1440.png`、`1180.png`、`1024.png`、`760.png`、`reference.png`、`difference.png`（几何对照图仅作记录，不报整体相似度）。
  - `live-browser.log`、`live-browser.png`、`live-browser-highdpi.png`、`frontend-contract.log`、`desktop-build.log`、`ci-check.log`。
  - `red/`：修改前失败日志与截图（`layout-red`、`live-browser-red`）。
- 更新 `WORK.md` 追加本轮记录；无产品源码、无后端/schema/API/依赖改动。

## 3. 验证结果

- `node crates/asend-desktop/tests/layout.mjs`（`CHROME_PATH=...`，`ASEND_LAYOUT_OUT=evidence/UI-GUIDE-FINAL-001`）：退出 **0**（`evidence/UI-GUIDE-FINAL-001/layout.log`）
  - `1440×900`：`78 / 320 / 278`，32 条 `.event`，发送按钮可见可达、无横向溢出、无脚本错误。
  - `1180×800`：`68 / 283 / 248`；`1024×768`：`68 / 283 / 248`；`760×700`：`760 / 0 / 0`（移动布局无横向溢出）。四视口 PNG 尺寸由脚本断言校验。
  - 页面使用 `frontend_contract.mjs` 同一响应夹具（单聊十条会话、同一设备）；`difference.png` 仅作对照记录，不作为还原通过依据。
- `node crates/asend-desktop/tests/live_browser.mjs`（`CHROME_PATH=...`，重建嵌入资源后，真实双 `asend-desktop serve` + 真实运行时 TLS 消息/文件 + Chrome）：退出 **0**（`evidence/UI-GUIDE-FINAL-001/live-browser.log`）
  - 静态真实数据断言 11/11 通过：真实联系人标题、真实草稿、真实未读计数、详情成员、最新历史消息、首屏边界、加载更早按钮可见、V06 文件行方向/保存证据、文件事件数据、共享文件详情、无原始错误。
  - CDP 交互/可访问性/高 DPI 断言 11/11 通过：`加载更早消息` AX 名称、`文件`/`设置` 导航 AX 名称、DPR=2 无横向溢出、点击加载更早加载全部 101 条并隐藏按钮、V06 文件页任务行可见、展开次要区事件日志可见含 SAVED、文件任务弹窗显示方向接收/保存证据有、返回消息页正常。
- `node crates/asend-desktop/tests/frontend_contract.mjs`：退出 **0**（`evidence/UI-GUIDE-FINAL-001/frontend-contract.log`）。
- `cargo build -p asend-desktop --no-default-features --features desktop --locked --offline`：退出 **0**（重建嵌入资源后复跑 `live_browser.mjs` 仍退出 0）。
- `./scripts/ci-check.sh`：退出 **0**，80 result 合计 **307 passed、0 failed**，architecture 22、六目标 feature check/cargo tree、openspec 127 通过（`evidence/UI-GUIDE-FINAL-001/ci-check.log`）。
- `git diff --check`：通过；`git status --short evidence/UI-01` 为空，确认历史证据目录未被覆盖。
- 说明：V01～V06 各卡行为/视觉/真实程序冒烟回归已在 `evidence/V01-001.md`～`evidence/V06-001.md` 记录；本轮只改两份旧验收测试，不重复改产品资源。

## 4. 未测项（NOT_RUN）

- 真实 Tauri/系统 WebView 壳、真实非 headless 人工操作/屏幕阅读器/中文输入法、物理高 DPI 设备、macOS、移动真机、真实跨机/弱网/断电、发布签名与安装包：本轮仍未执行。
- `layout.mjs` 使用的仍是单聊十会话夹具；多人群聊/空库/未绑定/长历史/文件任务夹具分别由 V02～V06 的独立浏览器测试覆盖，未合并成单一原型同态对照页面。
- `difference.png` 不参与通过判定，不报告整体相似度；动态头像、时刻等未做遮罩后像素比对。
- 真实双机文件全状态与桌面端真实多人群聊浏览器端到端仍沿用 V04/V06 的 NOT_RUN 记录，本轮未新增真实后端夹具。

## 5. 回退方式

- 还原 `crates/asend-desktop/tests/layout.mjs`（输出目录默认值、事件计数断言）与 `crates/asend-desktop/tests/live_browser.mjs`（输出目录、V06 文件断言与新增交互断言）。
- 删除 `evidence/UI-GUIDE-FINAL-001/` 与 `evidence/UI-GUIDE-FINAL-001.md`，撤销 `WORK.md` 本轮记录；保留 V01～V06 未提交改动与历史 `evidence/UI-01/` 不变。无产品/数据迁移，无提交/推送。

## 6. 下一步

V01～V06 与交付门槛的浏览器几何/真实接口/可访问性收尾均已完成并停止。后续如需：按明确范围提交/推送 V01～V06（注意保留原有未跟踪 `evidence/UI-GUIDE-01/` 与历史 `evidence/UI-01/`），或另立真实 Tauri/系统 WebView/跨平台/双机验收任务；未经明确指令不提交、不推送、不覆盖历史证据，不把回环/夹具写成真实平台或双机通过。

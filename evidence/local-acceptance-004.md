# local-acceptance-004

2026-12-25，基线 HEAD `bb357ad`，工作目录 `/mnt/e/projects/asend`。任务：继续推进真实浏览器（桌面 Web 宿主）与 Android NDK 交叉构建验收。环境：WSL2 Ubuntu 24.04 x86_64，root；Node v22.23.1；Windows Chrome 159.0.8154.108（`/mnt/c/Program Files/Google/Chrome/Application/chrome.exe`）经 WSL localhost/文件路径调用；Android NDK `27.0.12077973`（toolchain clang `aarch64-linux-android21-clang`）、rust `aarch64-linux-android` 目标可用。

## 真实 Chrome 桌面 Web 回归

### 前端契约与布局

- `node crates/asend-desktop/tests/frontend_contract.mjs` 退出 0：输出 `frontend contract ok: initial loads, auth header, filters, preferences save, validation`、`conversation, device tabs and binding recovery ok`。
- `CHROME_PATH="/mnt/c/Program Files/Google/Chrome/Application/chrome.exe" node crates/asend-desktop/tests/layout.mjs` 退出 0，四个视口断言通过：
  - `[1440,900,78,320,278,true]`
  - `[1180,800,68,283,248,true]`
  - `[1024,768,68,283,248,true]`
  - `[760,700,760,0,0,true]`
  - 生成/校验 `evidence/UI-01/*.png`（本轮不提交二进制截图变更，仓库既有基线截图保持不变）。

### 真实 Chrome 端到端与 CDP 交互

- `CHROME_PATH="/mnt/c/Program Files/Google/Chrome/Application/chrome.exe" node crates/asend-desktop/tests/live_browser.mjs`：
  - 首次运行退出 1：DOM 断言 12 项全部 true；交互断言仅 `axLoadOlder=false`，其余 8 项 true。
  - 原因定位：测试脚本在 CDP 中等到收件箱出现联系人名后立即读取 AX 树，未等待异步会话历史加载完成及 `load-older` 按钮变为可见（按钮初始 `hidden`，不在 AX 树中）；不是产品逻辑失败。
  - 修复：等待条件补充 `#load-older` 可见且 `#timeline` 已出现 `history-message-101` 后再读取 AX 树（`crates/asend-desktop/tests/live_browser.mjs`）。
  - 重跑退出 0：
    - DOM 断言 12/12 true：`contactTitle`、`draftVisible`、`inboxCount`、`detailMember`、`historyLatest`、`historyFirstPageBoundary`、`olderButtonVisible`、`fileDirection`、`fileSaved`、`fileEvent`、`sharedFileDetail`、`noRawError`。
    - CDP 交互 9/9 true：`axLoadOlder`、`axFilesNav`、`axSettingsNav`、`highDpiRatio2`、`highDpiNoHorizontalOverflow`、`olderClickLoadedFirst`、`olderButtonHiddenAfter`、`filesNavVisible`、`messagesNavVisible`。
  - 场景：两个真实 `asend-desktop serve` 进程通过真实 API 建立信任/运行时/会话，经真实网络发送 101 条消息与真实文件；Windows Chrome headless 经 WSL 访问页面，验证收件箱计数、历史分页、草稿、联系人、文件 SAVED/事件、无原始错误、AX 树、模拟高 DPI 2x 无横向溢出与点击加载更早消息。
- 未测：真实 Tauri/系统 WebView 宿主、真实屏幕阅读器、真实系统剪贴板/通知/任务栏/文件选择器、人工手动浏览器与高 DPI 物理屏；这些仍 NOT_RUN。

## Android NDK 交叉构建（aarch64）

- 环境变量：
  - `CC_aarch64_linux_android=$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android21-clang`
  - `AR_aarch64_linux_android=$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin/llvm-ar`
  - `CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=.../aarch64-linux-android21-clang`
  - 独立 `CARGO_TARGET_DIR=/tmp/opencode/target-android`。
- 验证：
  - `cargo check --workspace --all-targets --target aarch64-linux-android --locked --offline` 退出 0（11.36s）。
  - `cargo clippy --workspace --all-targets --target aarch64-linux-android --locked --offline -- -D warnings` 退出 0（8.12s）。
  - `cargo build --release --workspace --target aarch64-linux-android --locked --offline` 退出 0（37.86s）：`asend-cli` 8.8M、`asend-desktop` 9.9M、`asend-bench` 8.1M（ELF64 ARM aarch64 PIE，解释器 `/system/bin/linker64`），`libasend_mobile.rlib` 49K。
  - `cargo build --release -p asend-mobile --examples --target aarch64-linux-android --locked --offline` 退出 0（6.38s）：`examples/snapshot` 3.5M ARM64。
- 未测：真实 Android 设备/模拟器运行、APK/Gradle/JNI/Activity/系统权限与后台生命周期、armv7/x86_64 等其他 ABI、iOS 真机/NDK 对应构建；仍 NOT_RUN。

## 文档/回归检查

- `cargo test -p asend-core --test architecture --locked --offline`：22 passed。
- `openspec validate --all --strict`：127 passed，0 failed。
- `git diff --check`：通过。
- 本轮 `live_browser.mjs` 仅增加测试等待条件，产品 Rust 代码/schema/协议未变；上一轮全量 ci-check/baseline 结果仍有效（见 `evidence/local-acceptance-003.md` 与 `evidence/local-acceptance-002.md`）。

## 未测项（NOT_RUN）

- 真实 Tauri/系统 WebView、屏幕阅读器、系统剪贴板/通知/任务栏/高 DPI 物理屏、人工浏览器操作。
- 真实 Android 设备/模拟器、APK 打包与系统集成；iOS 真机；其他 ABI。
- 真实断电、介质损坏/掉盘、文件系统级 EIO；Windows/macOS 实际运行。
- GitHub Actions 托管 runner（未推送）。
- 真实双机/弱网/独立实现互通。
- 10 GiB 第 3 轮与 10 分钟长时稳态。
- 发布签名、安装包与生产分发校验。

## 回退方式

- 还原 `crates/asend-desktop/tests/live_browser.mjs` 的等待条件修改；删除本证据、`WORK.md` 对应记录及 `docs/architecture.md` 补充句。无产品源码/数据格式变更；临时 `target-android` 等目录在仓库外可删除。

## 下一步

真实浏览器与 Android aarch64 交叉编译已推进；剩余项需真实 Tauri/移动设备、故障介质、双机网络、托管 CI（或明确授权推送）与长时基准环境。

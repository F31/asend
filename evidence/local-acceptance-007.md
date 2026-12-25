# local-acceptance-007

2026-12-25，基线 HEAD `a895c6b`，工作目录 `/mnt/e/projects/asend`。任务：在真实 Windows 上完成原生 MSVC 构建与全量测试，修复 Windows 暴露的产品/测试问题。环境：Windows 侧 Rust 1.96.0 MSVC（`C:\Users\32791\.rustup\toolchains\1.96.0-x86_64-pc-windows-msvc`）、Visual Studio 18 Community `vcvars64.bat`、Cargo registry 缓存 `E:\projects\nai\target-windows\tool-cache\cargo`、`CARGO_TARGET_DIR=E:\projects\asend\target\native-win`；Linux 侧 WSL2 Ubuntu 24.04，rustc/cargo 1.96.0。

## 原生 Windows 构建与测试发现

- 首次原生 Windows 并行构建因页面文件/内存不足导致 rustc 0xc0000409 与 link 失败（环境资源问题，非产品失败）；改为 `CARGO_INCREMENTAL=0` + `cargo ... -j 1` 后全 workspace 测试二进制构建成功。
- 首次 `cargo test --workspace --locked --offline --no-fail-fast -j 1` 结果：**265 passed，5 failed（3 个目标）**：
  1. `asend-cli --test file_cli`：3 项失败。手工复现 receiver 进程 stderr 为 `thread 'main' has overflowed its stack`（退出 253）；sender 因 receiver 崩溃得到连接重置/拒绝；discovery 无接收者用例在 Windows 收到 `os error 10054`（WSAECONNRESET，UDP ICMP port unreachable），返回 `discovery io error` 而非“无附近接收者”。
  2. `asend-cli --test node::send_persists_queued_delivery_when_connect_fails`：临时目录清理时 SQLite store 未 drop，Windows 报 os error 32。
  3. `asend-desktop --test arc07_http_lifecycle::http_connection_limit_request_limit_body_limit_and_timeout`：413 响应只收到状态行；Windows 在服务端未读取完 20,000 字节请求体即关闭连接时发送 RST，导致响应体丢失。
- 根因与产品修正：
  - **异步入口栈大小**：Windows 主线程默认栈约 1 MiB，CLI/desktop/bench 的 `#[tokio::main]` 在大型文件接收 future 上栈溢出。新增 `asend_kernel::config::RUNTIME_THREAD_STACK_BYTES = 8 * 1024 * 1024`；CLI（messaging profile）、desktop、bench 改为在 8 MiB 栈线程上构造多线程 Tokio runtime 并设置 worker `thread_stack_size(8 MiB)`，保持 Linux 默认栈语义并跨平台稳定。
  - **UDP 瞬时错误**：`asend_core::discovery` 的 `probe_once`/`browse_once`/responder `recv_from` 忽略 `ConnectionReset`/`ConnectionRefused`/`ConnectionAborted`/`Interrupted`（Windows ICMP 端口不可达返回 WSAECONNRESET），继续等待超时；closed-port 发现返回空候选/超时，不再返回原始系统错误。
  - **HTTP 关闭排空**：`DesktopHttpConfig` 新增 `close_drain_timeout`（默认 100ms，`validate` 要求非零）；桌面 `finish_http_response` 写完响应、shutdown 写半端后，在超时内排空客户端未读请求字节再关闭，确保 Windows 客户端收到完整 413/408/503 响应。
  - **测试清理**：`node.rs` 在 `remove_dir_all` 前 `drop(store)`；此前 3 个 store-sqlite 测试的同类修正已在 `a895c6b` 完成。
- 修复后原生 Windows 全量测试：`cargo test --workspace --locked --offline --no-fail-fast -j 1` **退出 0**：
  - 79 个 test result 全部 ok，**270 passed，0 failed，0 ignored**（Linux 为 284 passed；Windows 未编译 14 个 `cfg(unix)` 专属测试）。
  - 覆盖所有 Rust 测试目标：protocol/kernel/store-sqlite/core（含公开回环网络、文件、群组、发现、调度、清理）、CLI（含 file_cli 5 项、node 13 项）、desktop（含文件/消息/HTTP 生命周期/安全/配对）、bench A06 故障恢复、架构 22 项守卫。

## Linux 回归

- `./scripts/ci-check.sh` 退出 0：fmt/check/clippy `-D warnings`、architecture 22、六目标 feature check、`cargo tree`、全量 workspace 79 个 result 合计 **284 passed**、`openspec validate --all --strict` **127 passed**。
- `./scripts/baseline.sh` 退出 0：分页 120 会话/20 条/6 页/每页 3 读批次/共 18 查询、RSS 增量 192 KB；arc06_runtime 3 passed；arc07_http_lifecycle 3 passed；16 MiB + 20 消息 `file_ms=2848 failures=0 p50_us=182 p95_us=356 p99_us=507 rss_hwm_kb=9344`。
- `CARGO_TARGET_DIR=/tmp/opencode/target-windows cargo clippy --workspace --all-targets --target x86_64-pc-windows-gnu --locked --offline -- -D warnings` 退出 0。
- `git diff --check` 退出 0。

## 变更文件

- `crates/asend-kernel/src/config.rs`：`RUNTIME_THREAD_STACK_BYTES`、`DesktopHttpConfig::close_drain_timeout` 与校验。
- `crates/asend-cli/src/main.rs`、`crates/asend-desktop/src/main.rs`、`crates/asend-bench/src/main.rs`：异步入口改用 8 MiB 栈线程 + Tokio runtime。
- `crates/asend-core/src/discovery.rs`：忽略瞬时 UDP reset/refused 错误。
- `crates/asend-desktop/src/{config,http,routes}.rs`：`close_drain_timeout`、`finish_http_response` 排空关闭。
- `crates/asend-cli/tests/node.rs`：清理前 drop SQLite store。

## 未测项（NOT_RUN）

- macOS 实机。
- 真实 Android/iOS 设备/模拟器、APK/Gradle/JNI/Activity；真实 Tauri/系统 WebView、屏幕阅读器、系统剪贴板/通知/任务栏、物理高 DPI。
- 真实断电、介质损坏/掉盘、文件系统级 EIO；此前仅进程内 EIO/ENOSPC 注入。
- 真实双机/跨网卡/断网/独立实现互通；严格 10 分钟（≥600s）长时稳态。
- GitHub Actions 托管 runner（未推送）；发布签名/安装包/生产分发校验。
- Windows 安装包/服务化、FAT/网络文件系统、长时间高并发 Windows 基准。

## 回退方式

- 还原上述源码与测试变更（删除 `RUNTIME_THREAD_STACK_BYTES`/`close_drain_timeout` 与新入口封装，恢复 discovery 错误返回与 `finish_http_response` 旧写法，撤销 node 测试 drop），删除本证据、`WORK.md` 对应记录与 `docs/architecture.md` 补充句。
- 产品数据格式/schema/协议未改变，无需数据迁移；仓库外临时 target/脚本可删除。

## 下一步

原生 Windows MSVC 全量 Rust 测试已通过并修复 Windows 特有的栈溢出、UDP RESET 与 HTTP 关闭 RST 问题；剩余验收需 macOS/移动真机/Tauri/系统宿主、断电介质、真实双机网络、托管 CI（或明确授权推送）与严格长时基准环境。

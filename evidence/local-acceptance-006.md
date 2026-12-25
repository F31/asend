# local-acceptance-006

2026-12-25，基线 HEAD `f90b6f4`（产品 Rust 源码与 Windows release 构建 `817b5c0` 后未变；仅文档/JS 测试/存储测试调整），工作目录 `/mnt/e/projects/asend`。任务：利用 WSL Windows 互操作在真实 Windows 内核上验证发布可执行文件，并用 MinGW 交叉构建的 Windows 测试二进制复核测试可移植性。环境：WSL2 Ubuntu 24.04 x86_64，Windows Chrome/EXE 互操作可用；Windows 路径 `E:/projects/asend` 与 WSL `/mnt/e/projects/asend` 同一目录；Windows 侧 Rust 工具链 1.96.0 存在。

## 真实 Windows 内核运行（MinGW release 可执行，经 WSL interop）

产物：`/tmp/opencode/target-windows/x86_64-pc-windows-gnu/release/asend-{cli,desktop,bench}.exe`（PE32+；源码与当前工作区产品源码一致）。

### CLI 与路径/SQLite

- `asend-cli.exe capabilities`、`config-check --concurrency 4 --sample-ms 50 --shutdown-ms 500`、`asend-desktop.exe capabilities` 退出 0。
- 在 `E:/projects/asend/target/win-accept/group` 上执行 `asend-cli.exe group-save --conversation-id ... --epoch 1 --member ...` 退出 0；`group-show` 退出 0 返回 epoch=1/1 成员；Linux 侧确认 Windows 生成 `messages.db`、`messages.db-wal`、`messages.db-shm`、`.asend-data.lock`。

### 桌面 HTTP/状态/锁/身份

- `asend-desktop.exe serve --data-dir E:/projects/asend/target/win-http --bind 127.0.0.1:0` 在 Windows 上监听，Linux 侧可经 `127.0.0.1:<port>` 访问：
  - `PUT /api/v1/preferences` rev0→volume50 返回 200，rev1→volume60 返回 200；Windows 文件 `desktop-preferences.json` 内容 `format_version=1`、`storage_revision=2`、`volume=60`。
  - `POST /api/v1/connect/invite` 返回 200 并生成 `cert.der` 315B、`key.pk8` 83B。
  - 桌面进程持有数据目录写锁时，另起 `asend-cli.exe group-save` 同目录退出 1，stderr 为 `data directory is already in use by another writer`；结束桌面进程后再次 `group-save` 退出 0，说明 Windows 文件锁随进程释放。
  - 重启桌面后 `GET /api/v1/preferences` 返回 200、revision=2、volume=60，持久化/读取一致。

### 真实 Windows TLS 文件/消息基准

- `asend-bench.exe m0-accept --file-bytes 16777216 --messages 20 --rounds 1 --block-bytes 65536 --sample-ms 10` 退出 0：
  - `M0_ROUND round=1 file_ok=true file_ms=1759 messages=20 failures=0 p50_us=22 p95_us=73 p99_us=203 max_us=203`；摘要/SQLite/文件校验通过。
- `asend-bench.exe m0-accept --file-bytes 67108864 --messages 1000 --rounds 1 --block-bytes 262144 --sample-ms 10` 退出 0：
  - `M0_ROUND round=1 file_ok=true file_ms=2747 messages=1000 failures=0 p50_us=93 p95_us=188 p99_us=330 max_us=684`。
- 说明：Windows 无 `/proc/self/status`，基准的 Linux RSS 采样字段为 0 属预期，不据此评价 Windows 内存；Windows 基准仅在 16/64 MiB 规模，未做大规模/长时 Windows 基准。

## MinGW Windows 测试二进制运行与修复

- 构建：`CARGO_TARGET_DIR=/tmp/opencode/target-windows cargo test --workspace --no-run --target x86_64-pc-windows-gnu --locked --offline` 退出 0，生成 74 个 Windows 测试可执行文件。
- 通过 WSL interop 顺序运行全部 74 个测试二进制：首次 **201 passed、19 个二进制失败**。失败分为三类：
  1. **真实测试清理缺陷（7 项/3 个二进制）**：`asend-store-sqlite` 的 `durability_contract`、`ports_contract`、`storage_pagination_queue` 在 SQLite store/reader/manager 尚未 drop 时调用 `remove_dir_all`，Windows 报 os error 32（文件仍被进程使用）。修复：在清理临时目录前显式 `drop(...)`。
     - 重新构建并运行 `asend-store-sqlite` Windows 测试：6 个二进制、**21 passed、0 failed**（含 schema 9、storage pagination 5、ports 3、durability 2、baseline 1、unit 1）。
  2. **交叉运行路径差异（16 个二进制）**：测试内 `env!("CARGO_MANIFEST_DIR")` 指向 Linux `/mnt/e/projects/asend`、`env!("CARGO_BIN_EXE_*")` 指向 Linux `/tmp/...`，Windows 进程无法解析这些路径，另有 `architecture.rs` 调用 `cargo metadata/tree` 不可用；这些是 WSL 互操作运行交叉编译测试的环境/路径问题，不是产品失败（对应产品路径已用真实 Windows `asend-cli.exe`/`asend-desktop.exe`/`asend-bench.exe` 独立验证，见上）。
  3. 无其他产品逻辑失败被观察到。
- 说明：原生 Windows MSVC 全量构建/测试尝试因本机 cmd 环境调用 Rust/链接器失败（未判定为产品失败），因此原生 Windows 全量测试保持 NOT_RUN；本轮产品验证基于真实 Windows 内核上的 MinGW release 可执行。

## Linux 回归

- 修复后 `cargo test -p asend-store-sqlite --locked --offline --no-fail-fast` 退出 0（6 个测试二进制共 21 passed：unit 1、baseline 1、durability 2、ports 3、schema 9、storage pagination 5）。
- `./scripts/ci-check.sh` 退出 0：fmt/check/clippy `-D warnings`、architecture 22、六目标 feature check、`cargo tree`、全量 workspace 79 个 result 合计 284 passed、`openspec validate --all --strict` 127 passed。
- `git diff --check` 退出 0。
- 本轮代码变更仅为 3 个 `asend-store-sqlite` 测试文件在 `remove_dir_all` 前显式 drop 句柄；产品源码/schema/协议未变。

## 未测项（NOT_RUN）

- 原生 Windows MSVC 全量 `cargo test`（本机环境链接/工具链失败，未判定产品失败）；Windows ACL/NTFS 只读权限、FAT、真实信号/服务/安装包/大规模长时基准。
- macOS 实机。
- 真实 Android/iOS 设备或模拟器、APK/Gradle/JNI/Activity；真实 Tauri/系统 WebView、屏幕阅读器、系统剪贴板/通知/任务栏、物理高 DPI。
- 真实断电、介质损坏/掉盘、文件系统级 EIO（此前仅为进程内 EIO/ENOSPC 注入）。
- GitHub Actions 托管 runner（未推送）。
- 真实双机/跨网卡/断网/独立实现互通；严格 10 分钟长时稳态。
- 发布签名、安装包与生产分发校验。

## 回退方式

- 还原 `crates/asend-store-sqlite/tests/{durability_contract,ports_contract,storage_pagination_queue}.rs` 的 `drop(...)` 清理修正；删除本证据、`WORK.md` 对应记录与 `docs/architecture.md` 补充句。产品源码/格式无变化；仓库外 `target-windows`/`target/win-*` 可删除。

## 下一步

真实 Windows 关键路径已验证并修复存储测试句柄清理；剩余需原生 Windows 完整测试环境、macOS/移动真机/Tauri/系统宿主、真实双机网络、断电介质与托管 CI（或明确授权推送）环境。

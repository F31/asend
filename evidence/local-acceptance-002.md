# local-acceptance-002

2026-12-25，基线 HEAD `040d3cf`，工作目录 `/mnt/e/projects/asend`。任务：继续推进本机可执行的跨平台编译与存储故障验收子项（Windows GNU 目标交叉编译、真实 ENOSPC 注入、多轮规模基线）。环境：WSL2 Ubuntu 24.04 x86_64，root；rustc/cargo 1.96.0、MinGW `x86_64-w64-mingw32-gcc` 可用；内核支持 `mount -t tmpfs`；Windows 运行时（Wine）未安装。

## 源码修正：Windows 目标编译告警

- 初始 `CARGO_TARGET_DIR=/tmp/opencode/target-windows cargo check --workspace --all-targets --target x86_64-pc-windows-gnu --locked --offline` 退出 0，但产生告警：
  - `crates/asend-core/src/signals.rs`：非 Unix 分支中 `wait_with_exit(mut self)` 的 `mut` 未使用；
  - `crates/asend-core/src/persist.rs`：非 Unix 分支参数 `mode` 未使用；
  - `crates/asend-core/tests/m0_4_platform_handle.rs`、`m0_4_shutdown_signal.rs`、`crates/asend-cli/tests/node.rs`：仅 Unix 测试使用的导入未按 `cfg(unix)` 门控。
- 修正：`signals.rs` 按目标解构 `Self` 避免非 Unix 的 `mut`；`persist.rs` 非 Unix 显式使用 `mode`；三个测试文件将仅 Unix 使用导入加 `#[cfg(unix)]`。不改变 Unix 行为。
- 修正后：
  - `cargo check --workspace --all-targets --target x86_64-pc-windows-gnu --locked --offline` 退出 0，无告警；
  - `cargo clippy --workspace --all-targets --target x86_64-pc-windows-gnu --locked --offline -- -D warnings` 退出 0；
  - `cargo build --release --workspace --target x86_64-pc-windows-gnu --locked --offline` 退出 0（51.97s），产物 `asend-cli.exe` 13M、`asend-desktop.exe` 14M、`asend-bench.exe` 13M，`file` 确认为 PE32+ x86-64；`asend-mobile` 为库。
  - 说明：仅证明交叉编译与链接通过，未在真实 Windows/Wine 运行；Windows 运行时/FAT/NTFS ACL/信号/句柄/端口释放仍 NOT_RUN。

## 真实 ENOSPC 注入（tmpfs 512 KiB，填满至 0 空闲字节）

### 桌面 JSON 原子持久化

- 以 `target/debug/asend-desktop serve --data-dir <tmpfs>/data --bind 127.0.0.1:0` 启动；`PUT /api/v1/preferences`（base_revision=0, volume=50）返回 `HTTP/1.1 200 OK`，生成 `desktop-preferences.json` 534 字节（sha256 前 16 位 `6d6f7a1aeb651d65`）。
- 原始写 `filler.bin` 至 `ENOSPC`（errno=28），`statvfs` 空闲 0 字节。
- 再次 `PUT /api/v1/preferences`（base_revision=1, volume=55）返回 `HTTP/1.1 500 Internal Server Error`，错误码 `IO_ERROR`，消息含 `No space left on device (os error 28)`。
- 结果：原 `desktop-preferences.json` 字节不变（sha256 相同）；数据目录无 `.tmp` 残留；随后 `GET /api/v1/preferences` 仍返回 200、revision=1、volume=50；第二次失败 PUT 仍保持原文件不变。验收脚本退出 0。

### SQLite 群组写入与重试恢复

- `asend-cli group-save --data-dir <tmpfs>/data --conversation-id <hex> --epoch 1 --member ...` 退出 0；`group-show` 返回 epoch=1、1 个成员；`messages.db` sha256 记录基线。
- 填满 tmpfs 后再次 `group-save --epoch 2 --member ...` 退出 1，stderr 为 `asend-group save failed: storage error: database or disk is full`；失败后 `group-show` 仍可读并返回 epoch=1、1 个成员；`messages.db` 主文件 sha256 不变。
- 删除 filler 后重试 `group-save --epoch 2` 退出 0；`group-show` 返回 epoch=2、1 个成员。验收脚本退出 0。
- 说明：覆盖真实 ENOSPC 下的错误传播、旧状态保留、无半截状态与释放空间后恢复；真实 EIO/介质错误、断电与 Windows 文件系统仍 NOT_RUN。

## 多轮规模基线（release `asend-bench`，单机回环）

- 命令：`target/release/asend-bench m0-accept --file-bytes 1073741824 --messages 10000 --rounds 3 --block-bytes 4194304 --sample-ms 100`，退出 0，耗时 35.18s：
  - round 1：`file_ms=10704 failures=0 p99_us=963 max_us=43015 rss_hwm_kb=74340 samples=109 rss_min=5164 rss_max=70364 rss_avg=51549`
  - round 2：`file_ms=8667 failures=0 p99_us=1426 max_us=30610 rss_hwm_kb=120872 samples=88 rss_min=39236 rss_max=120872 rss_avg=104538`
  - round 3：`file_ms=8629 failures=0 p99_us=1647 max_us=344516 rss_hwm_kb=121008 samples=88 rss_min=88496 rss_max=121008 rss_avg=106769`
  - `M0_SUMMARY rounds=3 file_bytes=1073741824 messages=10000 failures=0`
- 观察：3 轮均无消息失败；进程 RSS HWM 从首轮 74 MB 升至约 121 MB 后在后续轮稳定（未随轮次线性增长，可能含分配器/Tokio 保留内存）。10 GiB 仍为上一轮单轮结果（`evidence/local-acceptance-001.md`）；10 GiB 多轮与 10 分钟长时稳态仍 NOT_RUN。

## 全量回归

- `./scripts/ci-check.sh` 退出 0：fmt/check/clippy `-D warnings`、architecture 22 项、六目标独立 feature check、`cargo tree`、全量 workspace 79 个 result 合计 284 passed（日志含独立 architecture 复跑共 306 总用例）、`openspec validate --all --strict` 127 passed。
- `./scripts/baseline.sh` 退出 0：分页 192 KB 增量、arc06_runtime 3 passed、arc07_http_lifecycle 3 passed、16 MiB + 20 消息 `file_ms=3272 failures=0 p50_us=314 p95_us=459 p99_us=609`。
- `actionlint -no-color` 退出 0；`git diff --check` 退出 0。

## 未测项（NOT_RUN）

- Windows/macOS 真实运行时（含 Wine）；本轮仅 Windows GNU 交叉编译与链接。
- 真实 EIO/介质损坏、断电、ENOSPC 下的 SQLite WAL 断电恢复（本轮 ENOSPC 为进程存活内错误回滚）。
- GitHub Actions 托管 runner（未推送）。
- Android/iOS 真机、真实浏览器/Tauri 宿主、双机/弱网/独立实现。
- 10 GiB 多轮、10 分钟长时稳态与高并发多任务 RSS 上限。
- 发布签名、安装包与全 feature 组合穷举。

## 回退方式

- 还原 `crates/asend-core/src/signals.rs`、`persist.rs` 与三个测试文件的 `cfg(unix)` 导入修正；删除本证据与 `WORK.md` 对应记录及 `docs/architecture.md` 补充句。
- 产品数据格式/schema/协议未变；ENOSPC 验收临时 tmpfs 已卸载清理，无残留。

## 下一步

本地可执行的跨编译与 ENOSPC 验收已推进；剩余项需真实 Windows/macOS/移动宿主、故障注入/断电环境、双机网络、托管 CI（或明确授权推送）与长时基准环境。

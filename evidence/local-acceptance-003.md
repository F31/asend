# local-acceptance-003

2026-12-25，基线 HEAD `817b5c0`，工作目录 `/mnt/e/projects/asend`。任务：继续推进本机可执行的故障注入、规模/稳态与构建矩阵验收子项（真实 EIO 系统调用注入、10 GiB 多轮、声明 feature 组合穷举、musl 静态发布构建）。环境：WSL2 Ubuntu 24.04 x86_64，root；rustc/cargo 1.96.0；`cc` 与 `musl-gcc` 可用。本轮未修改产品源码/测试。

## 真实 EIO 注入

使用仓库外临时 LD_PRELOAD 库（`/tmp/opencode/eio.c` 编译为 `/tmp/opencode/eio.so`，按 `/proc/self/fd` 目标路径匹配拦截 `write`/`pwrite`/`pwrite64` 返回 `-1, errno=EIO`），分别对桌面 JSON 与 SQLite WAL 写入注入 EIO；未改动产品代码。

### 桌面 JSON 原子持久化

1. 正常启动 desktop 并 `PUT /api/v1/preferences`（base_revision=0, volume=50）→ `HTTP/1.1 200 OK`，`desktop-preferences.json` 534 字节（sha256 前 16 位 `6d6f7a1aeb651d65`）；停止进程。
2. 以 `LD_PRELOAD=/tmp/opencode/eio.so ASEND_EIO_NEEDLE=desktop-preferences.json` 重启同一数据目录，`PUT /api/v1/preferences`（base_revision=1, volume=55）→ `HTTP/1.1 500 Internal Server Error`，错误 `IO_ERROR`，消息含 `Input/output error (os error 5)`。
3. 结果：原 `desktop-preferences.json` 字节不变（sha256 相同）；无 `.tmp` 残留；随后 GET 返回 200、revision=1、volume=50。验收脚本退出 0。

### SQLite WAL 写入

1. `asend-cli group-save --epoch 1` 退出 0；`group-show` 返回 epoch=1、1 个成员；记录 `messages.db` sha256。
2. 以 `LD_PRELOAD=/tmp/opencode/eio.so ASEND_EIO_NEEDLE=messages.db-wal` 执行 `group-save --epoch 2` → 退出 1，stderr 为 `asend-group save failed: storage error: disk I/O error`。
3. 失败后 `group-show` 仍可读，epoch=1、1 个成员，`messages.db` 主文件 sha256 不变；去除 LD_PRELOAD 后重试 `group-save --epoch 2` 退出 0，`group-show` 返回 epoch=2、1 个成员。验收脚本退出 0。

说明：这是进程内系统调用错误注入，覆盖真实 `EIO` errno 路径与旧状态保留/重试恢复，不等于介质损坏或断电恢复；真实介质/断电仍 NOT_RUN。

## 10 GiB 多轮规模基线

- 命令：`target/release/asend-bench m0-accept --file-bytes 10737418240 --messages 10000 --rounds 2 --block-bytes 4194304 --sample-ms 100`，退出 0，耗时 **363.44s**：
  - round 1：`file_ms=124501 failures=0 p50_us=196 p95_us=368 p99_us=804 max_us=3835120 rss_hwm_kb=93684 rss_samples=1246 rss_min_kb=4740 rss_max_kb=85672 rss_avg_kb=48000`
  - round 2：`file_ms=167482 failures=0 p50_us=222 p95_us=551 p99_us=1392 max_us=3169978 rss_hwm_kb=93684 rss_samples=1680 rss_min_kb=15556 rss_max_kb=81244 rss_avg_kb=54939`
  - `M0_SUMMARY rounds=2 file_bytes=10737418240 messages=10000 failures=0`
- 观察：20 GiB 累计文件传输与 20000 条消息无失败；两轮进程 VmHWM 均为 93684 KB（未随轮次增长），单轮内 RSS 采样均值约 48/55 MB。10 GiB 第 3 轮与 10 分钟长时稳态仍 NOT_RUN（本轮约 6.1 分钟）。

## 声明 feature 组合穷举检查

- 枚举 package 声明的全部 feature 子集并执行 `cargo check -p <pkg> --no-default-features [--features ...] --locked --offline`（独立 `CARGO_TARGET_DIR=/tmp/opencode/target-features`）：
  - `asend-core` 声明 features `full/network/messaging/transfer/headless`：2^5 = **32** 组合全部退出 0；
  - `asend-cli` 声明 features `minimal/messaging/transfer/headless`：2^4 = **16** 组合全部退出 0；
  - `asend-store-sqlite` 声明 features `transfer`：2^1 = **2** 组合全部退出 0。
  - 合计 **50 组合、50 passed、0 failed、50.0s**（`/tmp/opencode/feature-matrix.log`）。
- 说明：覆盖 Cargo 声明的所有 feature 子集编译检查；未对每个组合运行独立测试或发布构建（六目标独立 profile 的构建/裁剪测试仍见 ARC-12 与 ci-check）。

## musl 静态发布构建

- 命令：`cargo build --release --workspace --target x86_64-unknown-linux-musl --locked --offline`（独立 target），退出 0，耗时 46.34s。
- 产物均为 ELF64 `static-pie linked`：`asend-cli` 8.8M、`asend-desktop` 10M、`asend-bench` 8.0M。
- 动态运行冒烟：musl `asend-cli capabilities` 退出 0（headless 安全三元组保留）、`asend-cli config-check --concurrency 4 --sample-ms 50 --shutdown-ms 500` 退出 0、`asend-desktop capabilities` 退出 0（desktop profile）。未运行完整 musl 测试/传输基准；发布签名、安装包与替换 glibc 产物未执行。

## 未测项（NOT_RUN）

- 真实断电、介质损坏/掉盘、文件系统错误与内核级 EIO；本轮为进程内 EIO 注入与 tmpfs ENOSPC。
- Windows/macOS 实际运行（Windows GNU 仅交叉编译通过，见 `evidence/local-acceptance-002.md`）。
- GitHub Actions 托管 runner（未推送）。
- Android/iOS 真机与 NDK 交叉构建；真实浏览器/Tauri 宿主。
- 真实双机/弱网/独立实现互通。
- 10 GiB 第 3 轮与 10 分钟长时稳态、高并发多任务 RSS 上限。
- 发布签名、安装包与生产分发校验。
- musl 二进制完整测试/传输基准。

## 回退方式

- 本轮未改产品源码、测试、schema 或协议格式；仅新增本证据、`WORK.md` 与该补充记录（以及 `docs/architecture.md` 补充句）。回退时删除/撤销上述文档变更即可；`/tmp/opencode/eio.*`、`/tmp/opencode/target-*` 为仓库外临时产物，可删除。

## 下一步

本机可执行的构建矩阵、EIO/ENOSPC 故障注入与 10 GiB 双轮已完成；剩余验收需真实平台/断电介质/移动宿主/双机网络/长时基准环境，或明确授权推送触发 GitHub Actions。

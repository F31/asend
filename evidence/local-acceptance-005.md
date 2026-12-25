# local-acceptance-005

2026-12-25，基线 HEAD `19201d6`，工作目录 `/mnt/e/projects/asend`。任务：补齐其余 Android ABI 交叉构建、10 GiB 三轮规模基线，并执行单机网络降级（netem）下的故障恢复回归。本轮未修改产品源码/测试/schema/协议。

## Android 全已装目标交叉构建

NDK `27.0.12077973`，Rust 已安装目标均为 API 21 clang wrapper；独立 `CARGO_TARGET_DIR=/tmp/opencode/target-{armv7,i686,x86_64}`，每条命令 `--locked --offline`：

| 目标 | workspace release build | mobile examples | 产物（ELF PIE） |
| --- | --- | --- | --- |
| `armv7-linux-androideabi` | 退出 0 | 退出 0 | cli 6.8M、desktop 7.6M、bench 6.1M、snapshot 3.1M、libasend_mobile.rlib 43K（ARM32 `/system/bin/linker`） |
| `i686-linux-android` | 退出 0 | 退出 0 | cli 9.3M、desktop 11M、bench 8.3M、snapshot 3.5M、rlib 44K（x86 32-bit `/system/bin/linker`） |
| `x86_64-linux-android` | 退出 0 | 退出 0 | cli 8.9M、desktop 10M、bench 8.1M、snapshot 3.4M、rlib 48K（x86-64 `/system/bin/linker64`） |

加上上一轮 `aarch64-linux-android`（`evidence/local-acceptance-004.md`），已安装的 4 个 Android Rust 目标全部完成 workspace check/clippy/release 构建（aarch64 另含 clippy `-D warnings` 与 check）。仅交叉编译/链接，未在真实 Android 设备/模拟器运行，未生成 APK/Gradle/JNI/Activity 宿主；iOS 目标未安装且未构建，仍 NOT_RUN。

## 10 GiB 三 轮规模基线

- 命令：`target/release/asend-bench m0-accept --file-bytes 10737418240 --messages 10000 --rounds 3 --block-bytes 4194304 --sample-ms 100`，退出 0，耗时 **523.26s**（约 8.7 分钟连续运行）：
  - round 1：`file_ms=157418 failures=0 p50_us=292 p95_us=1099 p99_us=5049 max_us=9065388 rss_hwm_kb=106084 samples=1576 rss_min=4968 rss_max=101904 rss_avg=71991`
  - round 2：`file_ms=115627 failures=0 p50_us=170 p95_us=428 p99_us=1131 max_us=3381285 rss_hwm_kb=127028 samples=1157 rss_min=69128 rss_max=126964 rss_avg=114458`
  - round 3：`file_ms=111498 failures=0 p50_us=229 p95_us=550 p99_us=1324 max_us=3800598 rss_hwm_kb=132756 samples=1116 rss_min=77636 rss_max=125248 rss_avg=110036`
  - `M0_SUMMARY rounds=3 file_bytes=10737418240 messages=10000 failures=0`
- 观察：累计 30 GiB 文件传输与 30000 条消息无失败；进程 RSS 采样均值前两轮上升后第三轮 110036 KB 略低于第二轮 114458 KB，VmHWM 106/127/132 MB 未出现线性失控增长。严格 10 分钟稳态（≥600s）本轮 523s 仍差约 1.3 分钟，标记 NOT_RUN；本轮覆盖 10 GiB 三轮与约 8.7 分钟连续运行。

## 单机弱网模拟（network namespace + tc netem）

- 在 `unshare -n` 独立网络命名空间内启用 loopback，配置 `tc qdisc add dev lo root netem delay 20ms loss 1%`（`qdisc netem ... delay 20ms loss 1%`），运行当前 `asend-bench` A06 故障恢复测试二进制（4 项）：
  - 退出 0，4 passed，耗时 4.31s：`crash_after_commit_lost_receipt_restart_keeps_single_row_and_recovers`、`crash_before_commit_reports_no_success_then_recovers`、`expired_and_revoked_rejected_without_receipt_or_rows`、`late_receipt_recovers_unknown_and_wrong_endpoint_keeps_state`。
- 说明：这是单机同一网络命名空间内的 loopback TCP/TLS + 人工 20ms 延迟/1% 丢包模拟，不等同真实双机、跨网卡、NAT/防火墙、断网重连或弱网长时间稳定性；真实双机/弱网仍 NOT_RUN。

## 回归检查

- `git diff --check`：通过；本轮无 Rust 源码变更，architecture 22 项与 openspec 127 项沿用上一轮已通过结果并在提交前复核。
- `cargo test -p asend-bench --test a06_fault_recovery --locked --offline` 正常回环另行通过（4 passed）。

## 未测项（NOT_RUN）

- 真实 Android 设备/模拟器运行、APK/Gradle/JNI/Activity/系统权限/后台生命周期；iOS 真机/构建；其他未安装 Rust 目标。
- 真实双机、跨网卡、NAT/防火墙、断网重连、弱网长时稳定性与独立实现互通。
- 严格 10 分钟（≥600s）长时稳态与高并发多任务 RSS 上限。
- 真实断电、介质损坏/掉盘、文件系统级 EIO；本轮弱网为 loopback netem 模拟。
- 真实 Tauri/系统 WebView、屏幕阅读器、系统剪贴板/通知/任务栏、物理高 DPI；Windows/macOS 实际运行。
- GitHub Actions 托管 runner（未推送）；发布签名/安装包/生产分发校验。

## 回退方式

- 本轮无产品源码/测试/格式变更；仅新增本证据、`WORK.md` 与 `docs/architecture.md` 补充记录。回退时删除/撤销即可；仓库外 `/tmp/opencode/target-*` 可删除。

## 下一步

本地可执行的多 ABI 交叉构建、10 GiB 三轮与单机弱网恢复验证已完成；剩余项需真实移动设备/宿主、真实断电介质、真实双机网络、托管 CI（或明确授权推送）与严格长时基准环境。

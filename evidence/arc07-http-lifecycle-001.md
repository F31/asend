# arc07-http-lifecycle-001

2026-12-25，仓库 HEAD `d597267`，工作目录 `/mnt/e/projects/asend`，任务：ARC-07 HTTP 与运行时生命周期资源控制。工具链 rustc/cargo 1.96.0、OpenSpec 1.3.1、Linux（root）。

## 行为测试与首次失败

新增 `crates/asend-desktop/tests/arc07_http_lifecycle.rs`（3 项）：

- HTTP 资源控制：32 条空闲连接占满连接上限后新连接返回 busy/关闭；16 个并发长请求（`/api/v1/nearby/scan` 约 2 秒）占满在途请求上限后第 17 个请求返回 `503 SERVER_BUSY`；慢客户端只发送半截请求头在约 2 秒后被 `408 REQUEST_TIMEOUT` 关闭；超过 16 KiB 请求体返回 `413 PAYLOAD_TOO_LARGE`。
- 运行时启停冲突：两个并发 `POST /api/v1/runtime/start` 只有一个成功，另一个返回 `409 RUNTIME_RUNNING` 或 `RUNTIME_STARTING`；随后正常 stop 返回 200。
- 退出编排：慢 HTTP 连接未完成时发送 SIGINT，停止接单、通知运行时、排空 HTTP 任务，超过 1 秒排空上限后强制 abort 并以明确退出码 1 返回；stdout 显示 drain timeout，监听端口在进程退出后可立即重新绑定。

首次运行 2 项通过、1 项失败：连接上限拒绝请求的 `SERVER_BUSY` 实际返回 `500 Internal Server Error`，原因是 `api_error` 状态文本映射缺少 408/503；补齐 `408 Request Timeout` 与 `503 Service Unavailable` 后 3 项全部通过（真实错误修复，非测试放宽）。

## 实现变更

- HTTP 连接与请求资源控制（`asend-desktop/src/main.rs`）
  - 常量集中：`MAX_HTTP_CONNECTIONS=32`、`MAX_HTTP_IN_FLIGHT_REQUESTS=16`、`HTTP_REQUEST_TIMEOUT=2s`、`HTTP_DRAIN_TIMEOUT=1s`、`RUNTIME_STOP_TIMEOUT=10s`；沿用 `MAX_BODY=16 KiB`、`MAX_HEADERS=8 KiB`。
  - serve 使用 `Semaphore` 准入连接，持有 `OwnedSemaphorePermit` 贯穿连接任务；超过连接上限直接写 `503 SERVER_BUSY` 并关闭，不创建无界任务。
  - HTTP 连接任务纳入 `JoinSet` 监督，每轮 accept 前回收已完成任务；不再使用无跟踪 `tokio::spawn(handle_connection(...))`。
  - 请求读取统一由 `read_http_request` 完成并设置总截止时间 `HTTP_REQUEST_TIMEOUT`（替代过去按单次 read 5 秒导致慢速持续发包无总时限）；超时返回 `408 REQUEST_TIMEOUT`，头部/正文超限返回 `413 PAYLOAD_TOO_LARGE`。
  - 完整请求进入处理前尝试获取在途请求许可，上限耗尽返回 `503 SERVER_BUSY`；连接上限与请求上限独立。
  - 文件数据握手仍由 ARC-06 的 `DataAcceptor` 单独准入（握手并发 8、连接许可走 NodeBudget），与 HTTP 连接/请求预算隔离。
- 运行时启停锁与启动取消路径
  - 新增 `RuntimeHost.starting` 标志：在短临界区检查 `RUNTIME_RUNNING` 并占用 starting，释放锁后执行全部准备操作。
  - 抽出 `runtime_start_prepare` 在锁外完成身份加载/生成、SQLite 打开、绑定加载、`NodeRuntime` reset/listen/listen_data、UDP 发现 socket、`FileManager::open`、`DiscoveryResponder::new`、数据接受器启动与运行时任务 spawn；错误路径在锁外回滚 engine；成功后短锁提交 stop/task/discovery_task 并清 starting。
  - 并发 start 只有一个成功，第二个返回 `409 RUNTIME_RUNNING`/`RUNTIME_STARTING`；starting 期间 stop 返回 `409 RUNTIME_STARTING`，不会在启动半途释放/覆盖。
  - 删除持有 `state.runtime` 锁跨越身份、DB、监听、文件管理器与发现等 await/IO 的路径。
- 统一退出编排
  - 新增 `stop_desktop_runtime`：短锁取出 stop/task/discovery_task，发送停止信号，等待运行时任务（超时 abort），等待 discovery 任务（1 秒超时 abort），清空宿主字段并汇总错误；runtime_stop API 与 serve 退出复用。
  - `serve` 收到 Ctrl-C 后：跳出 accept 循环并立即 drop listener 停止接单 → `stop_desktop_runtime` 通知并等待运行时 → 在 `HTTP_DRAIN_TIMEOUT` 内排空 HTTP JoinSet，超时 abort_all 并继续等待任务退出 → 再次检查并停止启动期间可能产生的运行时任务 → 若节点引擎未 Stopped 执行 shutdown 释放采样任务等资源 → 返回 `130`（正常）或 `1`（运行时/排空失败）。
  - discovery 任务不再脱离监督：保存在 `RuntimeHost.discovery_task`，停止时等待或超时 abort。
  - 数据接受器、节点运行时连接集合、HTTP 连接集合、运行时任务、发现任务与采样任务均纳入结束流程。
- 架构守卫
  - `crates/asend-core/tests/architecture.rs` 增加桌面 HTTP 连接/请求上限、请求/排空超时、`runtime_start_prepare`、`starting` 标志、退出编排函数存在且无无跟踪 `tokio::spawn(handle_connection` 的检查。

## 通过验证

| 命令 | 退出码 | 结果 |
| --- | --- | --- |
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --all-targets --locked --offline` | 0 | 通过 |
| `cargo clippy --workspace --all-targets --locked --offline -- -D warnings` | 0 | 无警告 |
| `cargo test --workspace --locked --offline --no-fail-fast` | 0 | 63 个 test result 全通过，合计 248 passed |
| `openspec validate --all --strict` | 0 | 127 passed，0 failed |
| `git diff --check` | 0 | 无空白错误 |

定向测试：desktop `arc07_http_lifecycle` 3 项、`arc06_runtime` 3 项、`snapshot` 9 项（含既有 Ctrl-C 130 回归）通过。

## 未测项（NOT_RUN）

- Windows/macOS 实机信号、端口释放、连接重置与进程退出码复验。
- 非 root 用户权限、真实掉电/强制终止恢复。
- 高并发长时间压测下的文件描述符/任务泄漏、慢速持续发包攻击与内存峰值（本轮为回环定向上限测试）。
- 文件数据握手准入上限在真实多发送端并发弱网下的压力验收（仅保留 ARC-06 单接受者与握手任务上限实现）。
- 真实双机、独立实现与性能基准（吞吐/延迟 P95/P99）NOT_RUN。

## 回退与下一步

- 回退：恢复未受限的无跟踪 `tokio::spawn(handle_connection)`、原单次 read 5 秒超时与无请求上限路径；把 `runtime_start` 内联回持锁执行并移除 starting/prepare 拆分；恢复 serve 原 Ctrl-C 处理与移除 HTTP JoinSet/semaphore、`stop_desktop_runtime`、discovery 任务跟踪与 408/503 状态映射；还原 `WORK.md` 本卡记录。回退会重现慢客户端长期占用、并发任务无上限、启动持锁阻塞与退出任务脱管。
- 下一步：按顺序推进 ARC-08 共享应用服务层。

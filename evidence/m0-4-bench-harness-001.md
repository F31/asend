# M0.4o 混合流量本地基准入口

- 日期：2026-12-22
- 范围：M0.4o（`asend-bench m0-accept` 参数化本地混合负载；并发 scheduled 文件传输与 BusinessDuplex Ping/Pong 延迟统计；P50/P95/P99/max、峰值额度与 RSS HWM；失败非 0 退出）
- 工作目录：`/mnt/e/projects/asend`（Git，分支 `main`，基线 `ced306f`，本次改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**仅本地回环冒烟；正式 10 GB 背景文件/10000 消息/3 轮/长时间稳态、双机同局域网、真实断电/介质耐久、Windows/NFC/K06、独立实现与 M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-bench/src/m0.rs`（新增）：`m0-accept` 实现
  - 参数：`--file-bytes`（默认 1 MiB）、`--messages`（默认 100）、`--rounds`（默认 1）、`--block-bytes`（默认 64 KiB，1..=4 MiB）。
  - 每轮独立临时目录/身份/绑定/监听器；源文件按 1 MiB 块流式生成。
  - 文件业务监听与消息业务监听分开；并发执行：
    - 文件：`send_file_transfer_scheduled` / `receive_file_transfer_scheduled`，发送侧端点 [1;16]；校验 echo、接收文件大小与 BLAKE3 与源一致。
    - 消息：`BusinessDuplex` 顺序 Ping/Pong 往返，端点 [2;16]；服务端普通 `BusinessConnection.receive` 自动 Pong；记录每条往返延迟。
  - 发送侧共享 LoadControl/TrafficScheduler（文件与消息端点隔离），接收侧独立 LoadControl；输出每轮 M0_ROUND 与 M0_SUMMARY；消息失败/文件错误/内容不符退出非 0。
- `crates/asend-bench/src/main.rs`：新增 `m0-accept` 分发与 usage。
- `crates/asend-core/src/transfer.rs`、`group.rs`：scheduled 接口调度器参数从 `&mut` 改为 `&TrafficScheduler`（与共享调度器一致）；测试清理多余 `mut`。
- 更新 `WORK.md` 与 OpenSpec。

## 过程说明

本卡基准入口未先写失败测试（流程偏差），以本地冒烟运行验证；实现过程中修正参数类型/克隆/格式化与测试多余 mut，未改变产品协议逻辑。

## 本地冒烟结果

命令：

`cargo run -q -p asend-bench -- m0-accept --file-bytes 1048576 --messages 100 --rounds 1`

输出：

```
M0_ROUND round=1 file_ok=true file_ms=196 file_bytes=1048576 messages=100 failures=0 p50_us=449 p95_us=885 p99_us=8671 max_us=37087 sender_peak_app_items=1 sender_peak_tx_slots=1 receiver_peak_tx_slots=0 rss_hwm_kb=12164
M0_SUMMARY rounds=1 file_bytes=1048576 messages=100 failures=0
```

退出码：0。说明：单次本机回环，无预热/冷却，非正式基准结论。

## 命令与结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 74 通过 |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `cargo run -q -p asend-bench -- m0-accept --file-bytes 1048576 --messages 100 --rounds 1` | 0 | 冒烟通过，100 消息/1 MiB 文件，0 失败 |
| `openspec validate --all --strict --no-interactive` | 0 | 27 passed, 0 failed |

## 未测项与已知限制

- 仅单进程本机回环；未做双机同局域网/真实网卡、独立实现互通、正式 10 GB 背景文件、10000 消息/控制、3 轮、预热 60s/测量 10min、CPU/磁盘/网络/真实 RSS 峰值与完整分位统计；NOT_RUN。
- 消息接收端走普通 BusinessConnection（不计接收侧调度/额度），只有发送侧严格共享调度器/预算；文件与消息并发但接收侧文件调度器独立。未测慢消费者背压/公平性/失败注入/超时。
- RSS 读取 Linux `/proc/self/status VmHWM`，其他平台输出 0；指标无基线/历史对比，不构成正式基准报告。
- 文件收发在临时目录；大文件清理依赖测试结束；未测磁盘满/权限/中断恢复。
- 双机/断电/Windows/NFC/K06/M0 复核与 V0.10.1 后续里程碑仍 NOT_RUN。
- 回退：移除 `m0.rs` 与 main 分发、还原 transfer/group 参数与测试 mut 清理及 OpenSpec/WORK，删除本证据。

## 规模运行补记（2026-12-22）

命令（release 构建）：

`./target/release/asend-bench m0-accept --file-bytes 268435456 --messages 10000 --rounds 3 --block-bytes 1048576`

输出：

```
M0_ROUND round=1 file_ok=true file_ms=9239 file_bytes=268435456 messages=10000 failures=0 p50_us=724 p95_us=1479 p99_us=4503 max_us=54226 sender_peak_app_items=1 sender_peak_tx_slots=1 receiver_peak_tx_slots=0 rss_hwm_kb=27476
M0_ROUND round=2 file_ok=true file_ms=6382 file_bytes=268435456 messages=10000 failures=0 p50_us=732 p95_us=1319 p99_us=3311 max_us=255629 sender_peak_app_items=1 sender_peak_tx_slots=1 receiver_peak_tx_slots=0 rss_hwm_kb=30588
M0_ROUND round=3 file_ok=true file_ms=5596 file_bytes=268435456 messages=10000 failures=0 p50_us=821 p95_us=2983 p99_us=5229 max_us=65579 sender_peak_app_items=1 sender_peak_tx_slots=1 receiver_peak_tx_slots=0 rss_hwm_kb=34628
M0_SUMMARY rounds=3 file_bytes=268435456 messages=10000 failures=0
```

退出码 0。说明：本机回环 release 构建、每轮临时目录清理，非正式 10 GB/长稳态/双机验收；进程 VmHWM 包含三轮累计峰值（34628 KB）。正式 10 GB 背景文件、预热/10 分钟稳态、完整资源采集与双机仍 NOT_RUN。

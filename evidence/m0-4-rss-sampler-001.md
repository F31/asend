# M0.4as 基准独立周期 RSS 采样

- 日期：2026-12-22
- 范围：1.5b2 基准每轮运行期间独立周期采样进程 VmRSS 并汇总
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**10 分钟稳态、非 Linux 平台内存测量、慢磁盘/跨机/双机/断电/Windows/NFC/K06/独立实现/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-bench/src/m0.rs`：Config 增加 `sample_ms`（`--sample-ms`，默认 100，必须 >0）；每轮启动 tokio interval 采样任务读取 `/proc/self/status` 的 VmRSS，轮末停止；输出新增 `rss_samples/rss_min_kb/rss_max_kb/rss_avg_kb`，保留 `rss_hwm_kb`。

## 验证结果

运行命令：

`./target/release/asend-bench m0-accept --file-bytes 67108864 --messages 100 --rounds 1 --block-bytes 1048576 --sample-ms 50`

输出：

```
M0_ROUND round=1 file_ok=true file_ms=688 file_bytes=67108864 messages=100 failures=0 p50_us=214 p95_us=369 p99_us=777 max_us=1141 sender_peak_app_items=1 sender_peak_tx_slots=1 receiver_peak_tx_slots=0 rss_hwm_kb=24776 rss_samples=15 rss_min_kb=5128 rss_max_kb=19896 rss_avg_kb=16176
M0_SUMMARY rounds=1 file_bytes=67108864 messages=100 failures=0
```

退出码 0。

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 105 通过 |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 56 passed, 0 failed |

## 未测项与已知限制

- 未执行 10 分钟稳态运行；采样间隔/汇总未在长时运行下验证时钟漂移或采样抖动。
- 非 Linux 环境无 `/proc/self/status`，采样字段将输出 0；未做 Windows/macOS RSS 采集。
- 采样只覆盖基准进程 VmRSS/VmHWM，不包含子进程或独立接收端进程树。
- 采样任务与主负载共享 runtime；高负载下 interval tick 可能被延迟，`rss_samples` 数量仅代表实际获得样本。
- 正式双机/断电/Windows/NFC/K06/独立实现/M0 复核 NOT_RUN。
- 回退：还原 `m0.rs` 改动、删除新 OpenSpec 变更、本证据并还原 WORK/勾选。

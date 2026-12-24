# M0.4ap 本机回环 10 GB / 10000 消息 / 3 轮规模运行

- 日期：2026-12-22
- 范围：3.5 / 1.5a 本机 release 回环规模测量（真实 RSS HWM、延迟分位、10 GB 文件 + 10000 消息 + 3 轮）
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**双机同局域网、真实断电/介质耐久、Windows/NFC/K06、独立实现互通、10 分钟预热稳态与慢消费者专项背压测量仍 NOT_RUN；本证据仅代表本机回环 release 运行。**

## 命令

release 构建：

`cargo build --release -p asend-bench`

先验证 1 GiB 规模：

`./target/release/asend-bench m0-accept --file-bytes 1073741824 --messages 10000 --rounds 3 --block-bytes 4194304`

正式规模运行：

`./target/release/asend-bench m0-accept --file-bytes 10737418240 --messages 10000 --rounds 3 --block-bytes 4194304`

## 1 GiB 结果（退出码 0）

```
M0_ROUND round=1 file_ok=true file_ms=7712 file_bytes=1073741824 messages=10000 failures=0 p50_us=208 p95_us=978 p99_us=3784 max_us=35754 sender_peak_app_items=1 sender_peak_tx_slots=1 receiver_peak_tx_slots=0 rss_hwm_kb=97748
M0_ROUND round=2 file_ok=true file_ms=6361 file_bytes=1073741824 messages=10000 failures=0 p50_us=187 p95_us=410 p99_us=802 max_us=25793 sender_peak_app_items=1 sender_peak_tx_slots=1 receiver_peak_tx_slots=0 rss_hwm_kb=123492
M0_ROUND round=3 file_ok=true file_ms=6652 file_bytes=1073741824 messages=10000 failures=0 p50_us=173 p95_us=515 p99_us=2703 max_us=26565 sender_peak_app_items=1 sender_peak_tx_slots=1 receiver_peak_tx_slots=0 rss_hwm_kb=123492
M0_SUMMARY rounds=3 file_bytes=1073741824 messages=10000 failures=0
```

## 10 GiB 结果（退出码 0）

```
M0_ROUND round=1 file_ok=true file_ms=122719 file_bytes=10737418240 messages=10000 failures=0 p50_us=183 p95_us=403 p99_us=822 max_us=4665916 sender_peak_app_items=2 sender_peak_tx_slots=1 receiver_peak_tx_slots=0 rss_hwm_kb=85336
M0_ROUND round=2 file_ok=true file_ms=95028 file_bytes=10737418240 messages=10000 failures=0 p50_us=218 p95_us=395 p99_us=645 max_us=10599 sender_peak_app_items=1 sender_peak_tx_slots=1 receiver_peak_tx_slots=0 rss_hwm_kb=111284
M0_ROUND round=3 file_ok=true file_ms=94685 file_bytes=10737418240 messages=10000 failures=0 p50_us=214 p95_us=637 p99_us=1641 max_us=3143929 sender_peak_app_items=1 sender_peak_tx_slots=1 receiver_peak_tx_slots=0 rss_hwm_kb=131236
M0_SUMMARY rounds=3 file_bytes=10737418240 messages=10000 failures=0
```

## 观察

- 三轮 10 GiB 文件均成功，消息失败 0；每轮 10000 条 Ping/Pong 延迟 P99 分别为 822 / 645 / 1641 us。
- 进程 VmHWM 累计峰值 131236 KiB（三轮累计，含临时/DB/TLS/文件哈希内存），发送峰值应用项 ≤2、Tx 槽 1。
- 本机回环文件耗时 122.7 / 95.0 / 94.7 秒（含生成源文件、发送、接收摘要、发布与输出校验）；RSS 未随 10 GiB 线性增长。

## 未测项

- 未做 10 分钟预热/稳态与独立采样周期；VmHWM 为累计峰值。
- 未做慢消费者网络背压专项；未做双机同局域网、真实断电/介质、Windows/NFC/K06、独立实现互通与 M0 复核。
- 本机文件系统缓存/SSD 性能影响明显，结果不作为跨机性能承诺。

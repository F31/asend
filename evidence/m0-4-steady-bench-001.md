# M0.4at 约 10 分钟稳态回环基准

- 日期：2026-12-22
- 范围：1.5b2 连续稳态运行与独立周期 RSS 采样
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；release 二进制；无外部服务
- 边界：**本机回环测量；双机/慢盘/断电/Windows/NFC/K06/独立实现/M0 复核仍 NOT_RUN。**

## 命令

`./target/release/asend-bench m0-accept --file-bytes 1073741824 --messages 10000 --rounds 64 --block-bytes 4194304 --sample-ms 1000`

先以 1 轮测得单轮 wall 约 9.48s，64 轮覆盖约 10 分钟稳态运行；退出码 0，`M0_SUMMARY rounds=64 file_bytes=1073741824 messages=10000 failures=0`。

## 汇总

- 轮数：64；总文件：64 GiB（68719476736 字节）；总消息：640000；消息失败：0。
- 每轮 file_ms：min 6191 / median 6958 / max 12768；总和 471012 ms。
- 每轮 p50_us：min 169 / median 227 / max 337。
- 每轮 p95_us：min 390 / median 725.5 / max 4637。
- 每轮 p99_us：min 808 / median 2940 / max 20276。
- 每轮 max_us：min 15601 / median 313796.5 / max 738923。
- RSS HWM：min 89844 / median 128532 / max 145920 KiB。
- 周期 VmRSS：样本 520；每轮样本 min 7 / median 8 / max 13。
- 周期 VmRSS min：5124 / max 141448 KiB；周期 avg：median 106696.5 / max 125859 KiB。
- 峰值发送应用项 max 2；发送 Tx 槽峰值 max 1；接收 Tx 槽峰值 max 0。

## 说明

- 数据来自独立周期采样任务（1000ms）与每轮统计汇总；无产品代码修改。
- 所有轮次均 `file_ok=true`、`failures=0`；RSS 未随累计 64 GiB 文件线性增长，HWM 最高 145920 KiB。
- 单轮 p99 max 20276us 与 max_us 738923us 为偶发调度/IO 抖动，未做跨机/慢盘定位。

## 未测项

- 双机同局域网、真实断电/介质耐久、Windows x64/NFC/K06、独立实现互通、M0 复核。
- 真实慢磁盘/跨机背压、非 Linux 平台 RSS 采样、进程树 RSS。

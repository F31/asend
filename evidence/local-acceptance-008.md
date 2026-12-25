# local-acceptance-008

2026-12-25，基线 HEAD `e20ff81`，工作目录 `/mnt/e/projects/asend`。任务：完成严格 ≥600 秒的连续长时稳态验收。本轮未修改产品源码、测试、schema 或协议。

## 严格 10 分钟长时稳态

- 构建：`cargo build --release -p asend-bench --locked --offline` 退出 0。
- 命令：`target/release/asend-bench m0-accept --file-bytes 10737418240 --messages 10000 --rounds 4 --block-bytes 4194304 --sample-ms 100`
- 结果：退出 0，进程内连续运行 **604 秒**（≥ 600 秒），共 **4 轮 × 10 GiB 文件传输 = 40 GiB**、**4 × 10000 = 40000 条消息**，`M0_SUMMARY rounds=4 file_bytes=10737418240 messages=10000 failures=0`。
- 每轮采样（100ms 间隔，`/proc/self/status` VmRSS/VmHWM）：

| round | file_ms | messages | failures | p50_us | p95_us | p99_us | max_us | rss_hwm_kb | rss_samples | rss_min_kb | rss_max_kb | rss_avg_kb |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 142299 | 10000 | 0 | 176 | 331 | 459 | 9959 | 76576 | 1425 | 4060 | 68840 | 39913 |
| 2 | 87777 | 10000 | 0 | 199 | 392 | 561 | 51268 | 120356 | 879 | 36312 | 119972 | 102093 |
| 3 | 102754 | 10000 | 0 | 154 | 317 | 435 | 52273 | 120452 | 1029 | 80584 | 120360 | 109526 |
| 4 | 83815 | 10000 | 0 | 260 | 5208 | 15571 | 2946697 | 133328 | 839 | 88300 | 126456 | 110797 |

- 观察：4 轮文件摘要/接收内容校验与消息计数均通过，无失败；进程 VmHWM 76/120/120/133 MB，RSS 均值 39.9/102.1/109.5/110.8 MB，后两轮均值趋于稳定（第 4 轮较第 3 轮 +1.1%），未见随轮次线性失控增长。第 4 轮出现一次 p99 毛刺（p99=15571us、max=2946697us），其余轮次 p99 均低于 600us，所有消息仍成功。
- 边界：该验收为**单机回环、单进程内连续 4 轮**的 ≥600s 长时稳态，并含每轮并发文件传输 + 消息收发；不等同真实双机跨网卡/弱网、真实断电或 Windows 长时高并发基准。真实双机/跨网卡、断电介质、macOS、移动真机、Tauri/系统宿主、Windows 安装包/服务化/FAT/长时高并发 Windows 基准、GH Actions 托管 runner 与发布签名仍 NOT_RUN。

## 回归检查

- 本轮无源码/测试变更，`git diff --check` 通过；architecture 与 openspec 结果沿用基线 HEAD 已通过记录并在提交前复核。

## 回退方式

- 本轮无产品源码/测试/格式变更；仅新增本证据并更新 `WORK.md`、`docs/architecture.md`。回退时删除本证据并撤销文档记录即可；`/tmp/opencode/local-accept8-*.log` 为仓库外临时日志。

## 下一步

- 在本机补做 `kill -9` 进程强制终止一致性演练（桌面 JSON 与 SQLite 写入期间强杀、重启恢复、锁释放、无半写/临时文件残留）；其结果仍与真实断电/掉盘耐久严格区分。
- GitHub Actions 托管 runner 需明确授权推送；其余平台/设备/真实网络/断电介质/安装包项需对应环境。

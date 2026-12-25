# local-acceptance-001

2026-12-25，基线 HEAD `6673bf9`，工作目录 `/mnt/e/projects/asend`。任务：继续推进真实环境验收中可在本机执行的子项（非 root/只读权限、workflow 静态校验、架构重构后的正式规模基线）。环境：WSL2 Ubuntu 24.04 x86_64（内核 6.6.87.2-microsoft-standard-WSL2），root 执行，非 root 通过 `setpriv --reuid=65534 --regid=65534 --clear-groups` 切换 `nobody`；rustc/cargo 1.96.0、OpenSpec 1.3.1、actionlint 1.7.12。

## 失败到通过

1. 以 `nobody` 顺序运行 73 个非架构测试二进制（`cargo test --workspace --no-run --locked --offline` 产物，排除 `architecture.rs`；`HOME`/`TMPDIR` 指向 `/tmp/asend-nonroot`），初跑 **261 passed / 1 failed**。
   - 失败测试：`asend-core` `tests/pairing.rs::bindings_pending_persist_restart_and_activation_rules`。
   - 原因：测试夹具硬编码 `/tmp/opencode/a03-bindings-test.json`（非 root 不可写）且泄漏临时文件；属测试可移植性/清理缺陷，不是产品逻辑失败。
   - 修复：改用 `std::env::temp_dir()` 下按进程号+时间戳唯一的目录与 `bindings.json`，测试结束删除目录。
   - 回归守卫：`architecture.rs` 新增 `tests_use_portable_temp_paths` 扫描 `crates/*/tests/**/*.rs` 禁止硬编码 POSIX 临时路径；守卫首次运行误匹配自身字面量而失败（21 passed/1 failed），改为运行期拼接匹配串后 22 passed。
2. 修复后以 `nobody` 重跑 73 个非架构测试二进制：**73 个 result 全 ok、262 passed、0 failed**（覆盖只读目录/文件、绑定/数据目录、SQLite 只读与分页、CLI/desktop/mobile 等；`architecture.rs` 因依赖 `/root/.cargo` 仍以 root 运行 22 passed）。

## 验证结果

- 非 root 权限/只读目录：上述 262 项在 `nobody` 下通过；先前 root 运行可能绕过 DAC 的只读断言，本轮在非 root 下复核。不等同 Windows/macOS ACL 或真实只读挂载验收。
- Workflow 静态校验：`actionlint -no-color` 退出 0（`.github/workflows/ci.yml` 无语法/表达式问题；未执行 GitHub 托管 runner）。
- 正式规模基线（release `asend-bench`，单机回环）：
  - `target/release/asend-bench m0-accept --file-bytes 1073741824 --messages 10000 --rounds 1 --block-bytes 4194304 --sample-ms 100` 退出 0：`file_ms=8139 failures=0 p50_us=261 p95_us=571 p99_us=1373 max_us=25708 rss_hwm_kb=78788 rss_samples=82 rss_min_kb=4968 rss_max_kb=70740 rss_avg_kb=52798`；`M0_SUMMARY rounds=1 file_bytes=1073741824 messages=10000 failures=0`，进程耗时 10.22s。
  - `target/release/asend-bench m0-accept --file-bytes 10737418240 --messages 10000 --rounds 1 --block-bytes 4194304 --sample-ms 100` 退出 0：`file_ms=171936 failures=0 p50_us=233 p95_us=547 p99_us=2138 max_us=6637743 rss_hwm_kb=69428 rss_samples=1721 rss_min_kb=4632 rss_max_kb=69372 rss_avg_kb=37292`；`M0_SUMMARY rounds=1 file_bytes=10737418240 messages=10000 failures=0`，进程耗时 225.65s。
  - 说明：10 GiB 单轮成功且 RSS 未随文件大小线性增长；`max_us=6637743` 为长文件传输期间单次消息尾延迟，记录为当前单机回环观测值，不作跨机性能承诺。
- 全量适用检查（修复后）：
  - `./scripts/ci-check.sh` 退出 0：fmt/check/clippy `-D warnings`；architecture 独立 22 passed；六目标独立 feature check；`cargo tree` 依赖断言；全量 workspace 79 个 result 全 ok、合计 **284 passed**；`openspec validate --all --strict` 127 passed。
  - `./scripts/baseline.sh` 退出 0：分页 120 会话/20 条/6 页/每页 3 读批次/共 18 查询、RSS 增量 192 KB；`arc06_runtime` 3 passed；`arc07_http_lifecycle` 3 passed；16 MiB + 20 消息 `file_ms=5805 failures=0 p50_us=240 p95_us=458 p99_us=506 rss_hwm_kb=8460`。
  - `actionlint -no-color` 退出 0；`git diff --check` 退出 0。

## 未测项（NOT_RUN）

- GitHub Actions 托管 runner 实际执行（需推送后触发；本轮未推送）；仅完成 `actionlint` 静态校验。
- Windows/macOS 实机构建与 ACL/锁/rename/信号/句柄/端口释放。
- 真实掉电、强杀注入、ENOSPC/EIO；本轮未做故障存储注入。
- Android/iOS 真机、真实浏览器/Tauri 宿主、安全外设/剪贴板/通知复验。
- 真实双机/弱网/独立实现互通。
- 10 GiB 多轮/10 分钟长时稳态、高并发多任务 RSS 与正式吞吐承诺（本轮为 1 GiB 与 10 GiB 各 1 轮；历史 3 轮 10 GiB 记录见 `evidence/m0-4-formal-bench-001.md`，但那是重构前代码）。
- 发布签名、安装包、交叉编译与全 feature 组合穷举。

## 回退方式

- 还原 `crates/asend-core/tests/pairing.rs` 的唯一临时目录修复与 `crates/asend-core/tests/architecture.rs` 的 `tests_use_portable_temp_paths` 守卫；删除本证据与 `WORK.md` 对应记录；如需恢复旧临时路径夹具（不建议，非 root/跨平台不可用）。
- 产品源码、schema、JSON 协议格式均未变化，无需数据迁移或产品回退。

## 下一步

本地可执行的验收子项已推进；剩余 NOT_RUN 需在对应平台/网络/托管 CI 环境（或明确授权推送触发 GitHub Actions）后继续。

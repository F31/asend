## Why

M0.4aw 的 CHECK 在接收任务内同步哈希，无法在计算期间响应 STATUS/CANCEL 或按超时立即返回；现改为 spawn_blocking 后台计算并在等待期间处理控制消息。

## What Changes

- 抽取 `staged_final_digest(root, manifest)` 供后台任务使用；FileManager 暴露 root，新增 `timeout_check` 与 `complete_check_with_digest`。
- 接收端 CHECK：begin_check 后 spawn_blocking 计算摘要；select 同时等待计算结果、check 超时与 STATUS/CANCEL；超时暂停并返回 CheckTimeout/STATE，计算完成后用 complete_check_with_digest 转 READY 再发 DATA_READY。
- 既有 FileManager CHECK 超时/正常摘要测试继续覆盖状态机；全量文件传输回归覆盖新路径。

## Capabilities
### New Capabilities
- `m0-4-async-check`: 后台 CHECK 与控制面并发。

## Impact
- 修改 `files.rs`、`transfer/receive.rs`；更新 WORK/OpenSpec。

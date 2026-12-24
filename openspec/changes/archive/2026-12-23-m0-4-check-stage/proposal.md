## Why

接收端 DATA_END 后同步执行 data_end 且无 CHECK 超时配置；需要拆分 CHECK 开始/完成、记录开始时间并在超时后暂停且报 CHECK_TIMEOUT。

## What Changes

- transfers 表增加 check_started_ms；FileManager 新增 begin_check(epoch,now) 与 complete_check(now,timeout)，超时返回 CheckTimeout 并转 Paused；计算前后均检查超时。
- TransferTimeouts 增加 check（默认 60s）；接收端 DataEnd 先只结束 D 读取，丢弃 D 后 begin_check/complete_check 再发 DATA_READY。
- DataChannel 新增 deferred_end 接收方法，保留旧同步 receive_and_apply 兼容。
- 新增 FileManager 超时/正常摘要测试。

## Capabilities
### New Capabilities
- `m0-4-check-stage`: CHECK 阶段拆分与超时。

## Impact
- 修改 `files.rs`、`data.rs`、`transfer/common.rs`、`transfer/receive.rs`；扩展 `tests/m0_3_files.rs`、`tests/m0_4_file_timeouts.rs`；更新 WORK/OpenSpec。

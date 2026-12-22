## Why

M0.3c 完成正常文件传输，但 DATA 断开、STATUS、RESUME、CANCEL/REJECT 终态保护尚未接入控制面。需补齐恢复与终态语义以支撑 M0.3 退出所要求的对账。

## What Changes

- FileManager 增 pause_on_disconnect/cancel/reject 与状态名字符串。
- transfer 接收端 DATA 错误自动 PAUSED 并等待 RESUME/STATUS/CANCEL；新增 resume_file_transfer 与 ResumeState 区间/末标记/新代次票据；SAVED 后 Status/Cancel/Resume 保持终态。

## Capabilities
### New Capabilities
- `m0-3-transfer-recovery`: 控制面恢复、状态查询与终态保护。

## Impact
- 修改 `files.rs`、`transfer.rs`、`tests/m0_3_transfer_control.rs`、`WORK.md`。
- 提前 CANCEL/REJECT 并发 select、错误帧发送、超时器、D 背压、双机/断电/Windows/NFC/M0.4 不在本卡。

## Why

M0.3b 已具备文件帧编解码与 D 通道，但控制面尚未串联 Offer/Manifest/Accept/Commit/SAVED。需要完成端到端编排以证明文件从邀请到原子发布闭环。

## What Changes

- 新增 `transfer`：发送/接收端控制面与数据面编排。
- 复用协议文件帧、BusinessConnection、DataChannel、FileManager 票据与提交恢复核心。

## Capabilities

### New Capabilities
- `m0-3-transfer-control`: 文件传输控制面端到端编排。

## Impact

- 新增 `transfer.rs`、`tests/m0_3_transfer_control.rs`；修改 `data.rs`、`lib.rs`、`WORK.md`。
- RESUME/STATUS/CANCEL 等控制面条目与双机/断电/Windows 不在本卡。

## Why

M0.3 核心已完成清单/块/屏障/提交恢复，但帧 20～34 与 D 通道尚未接入协议与 TLS 传输。需要先补齐文件帧严格编解码、`asend-data/1` 会话与票据消费，才能继续控制面编排。

## What Changes

- 协议新增文件帧 20～34 严格 schema/编解码与嵌套 Entry 校验，带限长帧入口。
- `identity` 新增 DATA_ALPN；`FileManager` 新增票据签发/过期/一次性消费/三失败作废。
- 新增 `DataChannel`：D 通道 TLS、OPEN/BLOCK/DATA_END 与 FileManager 对接。

## Capabilities

### New Capabilities
- `m0-3-files-wire`: 文件帧与数据通道接入。

## Impact

- 新增 `data.rs`、`tests/m0_3_files_wire.rs`；修改 `protocol/mod.rs`、`identity.rs`、`files.rs`、`lib.rs`、`WORK.md`。
- 控制面在 `asend/1` 上的端到端编排不在本卡；双机/断电/Windows 保持 NOT_RUN。

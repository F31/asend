## Why

DataChannel 目前只能单所有者顺序收发，读超时固定 30 秒且 read_exact 被 timeout 取消时可能丢失已读进度。需要可拆分读写半部以支持并发收发，并提供可配置、帧级可恢复的读超时。

## What Changes

- DataChannel 内部改为 `DataReadHalf`/`DataWriteHalf`，新增 `into_split()`；原 DataChannel API 保持兼容。
- 读半部使用内部帧缓冲与可取消的块读取，超时后保留已读字节，连接可继续接收；读/写超时可分别配置。
- 新增测试：超时后可继续接收；拆分的读写半部并发双向收发。

## Capabilities
### New Capabilities
- `m0-4-data-duplex`: DataChannel 双工拆分与可配置读超时。

## Impact
- 修改 `data.rs`；新增 `tests/m0_4_data_duplex.rs`；更新 `WORK.md`/OpenSpec。

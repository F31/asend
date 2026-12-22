## Why

M0.1 已交付单目标持久消息与双进程恢复，但 M0.2 要求附近发现、绑定复用与固定群逐端分发，且 M0.1 双机验收仍为 NOT_RUN。需要在不改写参考契约、不将回环冒充双机的前提下，先完成可本地复验的发现/候选/群组路径。

## What Changes

- 新增 `discovery`：ASND v01 Probe 严格编解码、UDP 探测/应答、5 秒窗口、90 秒候选缓存、同 alias 不合并。
- 新增 `group`：固定群带外名册校验、陌生/错目标/版本/能力拒绝、逐端分发与回执、offline/failed 单列。
- 扩展 `storage`：群投递原子配额预留与逐目标投递快照，满额无部分预留。
- 复用 A03/A04 绑定 pin + HELLO/AGREE，确保同名别名不误投。

## Capabilities

### New Capabilities
- `m0-2-discovery-group`: 附近发现报文/候选与固定群逐端分发。

## Impact

- 新增 `crates/asend-core/src/discovery.rs`、`group.rs`、`tests/m0_2_discovery_group.rs`；修改 `storage.rs`、`lib.rs`、`WORK.md`。
- 不改 `reference/`、不新增依赖；双机/断电耐久/独立实现互通保持 NOT_RUN。

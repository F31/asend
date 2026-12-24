## Why

此前只有 `receive_file_transfer_with_load`/`_scheduled_with_load` 挂接共享 LoadControl，默认接收入口传 None，调用方可绕过 Rx 文件槽与清单 2MiB 预算（D03 K05）。

## What Changes

- 所有默认接收高层入口（direct/scheduled、`_with_timeouts`、`_with_policy`）新增必填 `load: Arc<LoadControl>, load_target: Subject`，内部向 shared LoadControl 预留清单预算并在 D accept 后立即 attach_load（Rx 槽随通道 Drop 归还）。
- receive_file_transfer_io 的 load 参数由 Option 改为必填二元组，移除无约束路径。
- 删除冗余的 `receive_file_transfer_with_load` / `receive_file_transfer_scheduled_with_load`（默认入口已具备相同能力）。
- 更新测试与基准调用方，Rx 槽挂载测试改用默认入口。

## Capabilities
### New Capabilities
- `m0-4-default-load`: 默认文件接收入口强制共享 LoadControl 约束。

## Impact
- 修改 `transfer/receive.rs`、`transfer.rs`、测试与 `asend-bench/m0.rs`；更新 WORK/OpenSpec。

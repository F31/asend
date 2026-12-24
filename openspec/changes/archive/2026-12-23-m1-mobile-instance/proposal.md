## Why

移动平台评估选择原生壳+独立 FFI 桥接；先做 Rust 侧显式实例生命周期与只读快照辅助流程原型，不引入 Android/iOS 工程或新依赖。

## What Changes

- 新增 workspace crate `crates/asend-mobile`（仅依赖 asend-core）：`MobileInstance::open(dir)` 缺失 messages.db 返回 NotFound 且不建库；`snapshot()` 经核心 read_snapshot 返回脱敏元数据；`close()` 可重复调用并释放存储，关闭后 snapshot 返回 Closed；`is_open`/`data_dir`。
- 测试：无 db NotFound；open→snapshot 计数/元数据→close→Closed→重复close→reopen→missing NotFound。
- 任务：m1-mobile-background 2.2 勾选（仅 Rust 实例辅助流程；Android/iOS 壳/FFI绑定/真机未做）；2.3/2.4/3.1 未完成。

## Capabilities
### New Capabilities
- `m1-mobile-instance`: 移动原型 Rust 实例生命周期与只读快照。

## Impact
- 新增 `crates/asend-mobile`；修改 workspace `Cargo.toml`/`Cargo.lock`；更新 WORK/OpenSpec。

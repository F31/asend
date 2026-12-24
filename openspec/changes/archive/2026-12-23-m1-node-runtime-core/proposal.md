## Why

m1-node-runtime 已立项；先落一个无界面/无桌面依赖的共享核心运行时骨架，把 LoadControl、TrafficScheduler、周期 PressureSampler 与停机暂停/检查点/结束串起来，并默认关闭扩展、自动公网与默认贡献上传。

## What Changes

- 新增 runtime 模块：RuntimeConfig（默认并发8、采样1s、停机5s、extensions_enabled=false、auto_public=false、contribute_uploads=false；零并发/零采样/零超时拒绝启动）。
- 新增 NodeRuntime::start 启动 LoadControl+TrafficScheduler+PressureSamplerTask；暴露 load()/scheduler()/config()；shutdown(now) 停止采样、begin_shutdown_at、暂停调度队列、保存检查点并 finish_shutdown_at。
- 测试默认安全开关、无效配置拒绝、启动/停机暂停排队与预算归还/Stopped 后拒绝提交。

## Capabilities
### New Capabilities
- `m1-node-runtime-core`: 节点运行时核心生命周期骨架。

## Impact
- 新增 `src/runtime.rs`、`tests/m0_4_runtime.rs`、lib 导出；更新 m1-node-runtime 任务标注；更新 WORK。

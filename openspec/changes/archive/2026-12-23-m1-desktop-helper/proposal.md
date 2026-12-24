## Why

桌面原型评估首选独立桌面 crate + 核心只读快照；先落最小可执行辅助流程原型验证显式触发与脱敏快照边界，不引入 Tauri/WebView 依赖。

## What Changes

- 新增 workspace crate `crates/asend-desktop`（仅依赖 asend-core，无新增外部依赖）：`asend-desktop --data-dir DIR` 显式触发，db 缺失/打开失败退出1且不创建空库，参数非法退出2。
- 复用 `asend_core::node::read_snapshot`，输出 `asend-desktop snapshot messages/deliveries/receipt_evidence` 与 delivery 元数据（message/state/result/endpoint/target），不输出正文。
- 测试：Queued 投递元数据/不含 secret、非法参数退出2、无 db 退出1。
- 任务：m1-desktop-prototype 2.2 勾选（仅辅助流程原型；Tauri GUI/真实平台证据未做）；2.3/2.4/3.1 未完成。

## Capabilities
### New Capabilities
- `m1-desktop-helper`: 桌面占位 crate 最小只读辅助流程。

## Impact
- 新增 `crates/asend-desktop`；修改 workspace `Cargo.toml`/`Cargo.lock`；更新 WORK/OpenSpec。

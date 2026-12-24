## Why

D03 要求调度余额上限至少容纳一个最大合法调度单元，未使用份额可借用；当前 DRR 仅给活跃优先级各自名义份额，空优先级份额被浪费，且余额无上限。

## What Changes

- `refill_deficits` 将所有优先级总权重 15 份按活跃优先级权重比例分配（最大余数按优先级顺序补 1），空优先级份额借给活跃类；余额上限 `MAX_CONTROL_FRAME`（65536 字节）。
- 新增仅 P2/P4 活跃时 P2 借用空份额的测试。

## Capabilities
### New Capabilities
- `m0-4-drr-borrow`: DRR 未用份额借用与余额上限。

## Impact
- 修改 `scheduler.rs`；扩展 `tests/m0_4_scheduler.rs`；更新 WORK/OpenSpec。

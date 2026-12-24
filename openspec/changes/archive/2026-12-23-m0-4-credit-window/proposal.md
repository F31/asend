## Why

M0 已有 CREDIT 严格编码与 P0 分类，但缺少 P11 累计额度窗口校验：回退不得收回额度但须记异常，新额度不得超过已消费字节加 65,536，越窗/溢出为 FLOW_ERROR（D02 P11、K05.4）。

## What Changes

- 新增 `credit` 模块：CreditWindow 维护累计 limit/used/anomaly，grant() 对等值/回退/增长分别处理并校验上限与溢出，consume() 校验发送/接收字节不超窗口并返回剩余额度。
- 新增测试读取参考 `test-vectors/credit.json` 5 条逐条比对，并覆盖字节消费、异常计数、越窗与溢出回滚。

## Capabilities
### New Capabilities
- `m0-4-credit-window`: P11 累计 CREDIT 与字节窗口核心状态机。

## Impact
- 新增 `src/credit.rs`、`tests/m0_4_credit.rs` 与 lib 导出；更新 WORK/OpenSpec。

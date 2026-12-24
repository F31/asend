## Context
D02 P11: CREDIT 为累计可发送字节上界；等值忽略，回退忽略并记异常；超过已消费字节+65,536 或溢出则 FLOW_ERROR；已发额度不得收回。D03 K05.4: 消费者释放空间后才增加累计 CREDIT。

## Goals / Non-Goals
**Goals:** 纯内存 CreditWindow 实现累计额度/消费字节/异常计数/溢出与越窗 FLOW_ERROR，并对齐参考 credit.json。
**Non-Goals:** 响应流 STREAM_OPEN/DATA/FIN/RESET 传输与业务会话接线、自动 CREDIT 调度、D 文件接收叠加窗口、正式基准/双机。

## Decisions
1. `limit` 为当前累计上界，`used` 为已消费/已发送字节；grant 以 `used.checked_add(65536)` 为新上界上限。
2. 回退返回 Regressed、limit 不变并递增 anomalies；等值 Equal；增长在界内 Advanced；FlowError 不修改状态。
3. consume 以 checked_add 校验不超 limit，成功返回剩余可用额度。

## 限制
- 未实现 stream_v1 响应流会话与自动补发 CREDIT；本卡只提供窗口状态机与契约向量验证，调用方/未来 M1a 响应流接入时复用。

## Context
MessageStore 已支持等级2 result=1/Accepted 与等级3 result=2/Delivered；CLI send 原先硬编码等级3与 Delivered 校验。

## Goals / Non-Goals
**Goals:** --delivery 2|3 解析；等级决定 Envelope 字段、回执预期状态与输出 state；客户端持久状态校验；等级2端到端测试与非法值测试。
**Non-Goals:** 等级1（无回执语义）发送；等级3 result=4过期/5代存；多收件人/群组/配对流程；双机验收。

## Decisions
1. 仅允许 2 与 3；等级1 无 Receipt 流程不在本卡范围，解析失败退出2。
2. 收尾按 expected_state 与学生状态比较；错误消息沿用 `state {:?}` 以便 Rejected 路径保持行为。
3. 服务端无需改动：receive_envelope 已按 delivery 生成 result 1/2 与存储状态。

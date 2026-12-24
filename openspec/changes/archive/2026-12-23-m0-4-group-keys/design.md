## Context
GroupSchedule 原持有 `&HashMap<Subject,[u8;16]>`，只发送时查键。

## Goals / Non-Goals
**Goals:** 显式配置类型、插入校验、发送前整体校验、兼容 HashMap 转换。
**Non-Goals:** 默认调用方切换到 scheduled API、键持久化/轮换、并发群分发、正式基准/双机。

## Decisions
1. `GroupEndpointKeys` 保存 HashMap；insert 拒绝零 subject/key；validate_for 遍历 group.members 排除 sender。
2. 保留 MissingEndpointKey 错误；From<HashMap> 方便迁移但绕过单条校验（发送前仍做完整性检查）。

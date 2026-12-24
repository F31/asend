## Context
commit_prepare 写 INTENT；publish_rename 仅 INTENT 可执行并写 PUBLISHED；commit_finish 仅 PUBLISHED 转 SAVED 且 Saved 幂等返回原 echo。

## Goals / Non-Goals
**Goals:** 验证阶段不可跳过、不可重复 rename、finish 幂等、Saved 后不回退。
**Non-Goals:** COMMITTING 超时计时（同步本地阶段）、异步 CHECK、跨进程崩溃注入（已有 recover 测试覆盖）。

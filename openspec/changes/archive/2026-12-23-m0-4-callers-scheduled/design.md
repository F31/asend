## Context
`*_scheduled` 接口与 bench 调用已存在；剩余直发调用只在测试中。1.6d2 要求调用方默认切换而非删除直发兼容 API。

## Goals / Non-Goals
**Goals:** 仓库内 tests/bench/cli 不再直接调用直发文件/群组 API；scheduled 变体在文件控制、超时、策略、确认、群组并发路径均被回归覆盖；保留直发 API 供显式旧调用方使用。
**Non-Goals:** 删除直发 API、为未来 CLI 业务流程写真实调用、双机/平台验收。

## Decisions
1. 文件测试调用统一改为 scheduled 对应变体；接收侧 scheduler 用独立 `TrafficScheduler::new(Arc::new(LoadControl::new(8)))`，仍把测试原共享 LoadControl 作为接收槽/清单约束传入。
2. 发送侧 endpoint=[1;16]、target=receiver_subj；接收侧 endpoint=[2;16]、target=sender_subj；群组端点键 [0x71..]、[0x72..]。
3. 仅迁移调用方，不改公开直发 API 行为；bench 已使用 scheduled。

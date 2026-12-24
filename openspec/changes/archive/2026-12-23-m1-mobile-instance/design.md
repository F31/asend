## Context
移动评估建议独立 FFI 桥接不进入核心默认依赖；本卡先在 Rust 侧实现显式实例生命周期/脱敏快照边界，作为后续 JNI/Swift 桥接的测试缝。

## Goals / Non-Goals
**Goals:** 独立 crate；显式 open/close；关闭后拒绝；缺失库不建库；复用核心快照；生命周期/错误测试。
**Non-Goals:** Android/iOS 原生工程/JNI/Swift 绑定/Keystore/后台任务/推送/权限UI/UI布局/真机证据。

## Decisions
1. MobileInstance 持有可选 MessageStore；close 置空并幂等；Drop 自然释放。
2. 不暴露原始存储/数据库句柄；snapshot 仅经核心 read_snapshot；错误只含类别/存储消息不含正文。
3. Rust 实例辅助流程不替代真机后台/权限/平台安全存储证据；2.3/2.4/3.1 NOT_RUN。

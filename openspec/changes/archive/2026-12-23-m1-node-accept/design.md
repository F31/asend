## Context
既有 accept_business 已处理 TLS、双方 Hello、能力协商、AGREE 与绑定激活；NodeRuntime 已有 listener 和 shutdown。本卡只做生命周期内调用衔接，不重复协议逻辑。

## Goals / Non-Goals
**Goals:** accept_one 委托 accept_business；无 listener 快速报错；环回验证批准 peer 完成握手、绑定激活、停机。
**Non-Goals:** CLI 身份/绑定配置与 accept 调度循环、自动重试/并发超时、错误分类映射、拒连指标、配对流程、桌面/双机验收。

## Decisions
1. NodeRuntime::accept_one 直接借用内部 listener 委托 accept_business，不复制握手逻辑，不新增依赖。
2. 无 listener 用 `BusinessError::Io("listener not bound")` 表示（不新增错误变体以免扩大 API）。
3. 测试使用 pending 绑定，通过既有 AGREE 流程激活，验证运行时 shutdown 仍可正常关闭。

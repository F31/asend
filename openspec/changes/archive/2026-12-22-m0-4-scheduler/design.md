## Context
K05.3/K05.4/K05.12/K05.13 定义 P0 预留、P1～P4 DRR、端点轮转、拥塞并发与有界队列；M0.4 核心与发送路径注入已具备。

## Goals / Non-Goals
**Goals:** 有界队列+额度预留；P0 16 连续上限；DRR 权重 8/4/2/1；端点轮转；in-flight 受拥塞并发限制；撤权/退出清理并归还额度；可测峰值。
**Non-Goals:** 接入实时 socket 读写循环、自动压力采样、每端点独立额度队列、DRR 借用、进程信号/句柄回收、正式基准/双机/断电/Windows/NFC。

## Decisions
1. TrafficScheduler 以 VecDeque 控制队列与 P1～P4 队列保存 WorkItem；提交时通过 NodeBudget 预留，完成/清理时释放。
2. P0 连续服务最多 16 项后必须服务普通队列；DRR 用赤字与 4 KiB×权重补充，每项按字节扣减；同优先级选择首个端点不同于上次的项实现轮转。
3. 在途项数受 `LoadControl::concurrency()` 限制，拥塞降级自动降低批次容量；撤权只移除该目标排队项；退出暂停队列并归还额度。

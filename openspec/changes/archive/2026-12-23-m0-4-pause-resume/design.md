## Context
pause_queued_on_shutdown 只丢弃排队并计数；无恢复路径。D03 K05.4 要求暂停类恢复后重新入轮，预算不能悬空。

## Goals / Non-Goals
**Goals:** 暂停保留工作、释放预算；恢复重新申请并回到原类别/端点队列；失败原子回滚；撤权/关机清理。
**Non-Goals:** 在途工作取消、持久化暂停队列、接收 CREDIT/字节窗口、默认接收入口强制挂 LoadControl、正式基准/双机。

## Decisions
1. paused 为 Vec<WorkItem>；pause_queued 按控制→端点轮转应用→数据顺序摘出并清空排队状态，释放控制/应用/Tx 槽预算。
2. resume_paused 在锁外逐项重新申请预算；任一失败释放已申请额度并把已保留+失败+剩余项按序放回 paused；全部成功后一次入队恢复控制/应用/数据结构和计数。
3. 恢复要求 Lifecycle Running（避免 Block/应用绕过停止）；撤权项在恢复时丢弃并计入 dropped_revoked。revoke 同时清理 paused 中目标并计入丢弃。

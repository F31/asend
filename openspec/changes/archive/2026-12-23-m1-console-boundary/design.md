## Context
console 已实现缺失 db 与正常读取；未覆盖损坏 db 与参数错误。补最小边界断言，不改产品逻辑。

## Goals / Non-Goals
**Goals:** 损坏库失败不覆盖/不输出；未知参数退出2；任务拆分记录。
**Non-Goals:** 权限/撤权/离线恢复产品模型；SQLite 只读锁；UI/导出。

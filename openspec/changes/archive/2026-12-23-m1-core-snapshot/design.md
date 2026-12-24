## Context
Console 评估指出 UI/宿主不应直接访问数据库；当前 console 调 storage 两个方法。抽到核心 node 模块供桌面/移动/CLI 共用。

## Goals / Non-Goals
**Goals:** 核心 read_snapshot 返回 counts+脱敏投递列表；CLI 调用核心；行为/输出不变。
**Non-Goals:** 分页/游标/订阅、策略/账号/服务状态、字段扩展、直接暴露数据库句柄、权限/撤权视图。

## Decisions
1. NodeSnapshot 复用 StoreCounts/DeliverySnapshot，不新增格式；读取仍经 MessageStore 事务/脱敏接口。
2. 不改变 CLI 输出与测试；后续分页/版本模型另行扩展。

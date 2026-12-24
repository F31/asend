## Context
群消息已有 MessageStore；成员持久化放同一 SQLite DB，用事务整体替换成员列表，撤权为标记字段。

## Goals / Non-Goals
**Goals:** 事务保存成员与 epoch；稳定展示排序；撤权后加载排除且 incoming 校验 NotMember；未知成员撤权返回 false。
**Non-Goals:** 群 epoch 变更/密钥轮换、远程撤权同步、GUI 展示层、正式基准/双机。

## Decisions
1. 表 group_conversations(conversation_id,epoch) 与 group_members(conversation_id,member_domain,member_peer,endpoint_id,display_order,revoked)。
2. save_group 接受已按展示顺序排序的成员列表并事务替换；load_fixed_group 过滤 revoked 后 restore(conversation, epoch)。
3. sorted_members 按 subject domain/peer 与 endpoint_id 字节序排序。

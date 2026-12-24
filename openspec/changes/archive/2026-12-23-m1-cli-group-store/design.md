## Context
storage 已有 save_group/load_group/revoke_group_member；CLI 使用 data-dir/messages.db。本卡提供最小管理面，不引入新存储格式。

## Goals / Non-Goals
**Goals:** 三个子命令参数/错误；保存/展示/撤权与退出码；群不存在明确错误；展示包含 revoked 标记；端到端测试。
**Non-Goals:** group-save 版本冲突/迁移、删除成员/恢复成员、与 send-group 自动加载群配置、地址/端点键持久化、UI/双机验收。

## Decisions
1. 展示按 load_group 返回顺序输出公开 hex，不输出消息内容。
2. group-show 与 group-revoke 在 messages.db 不存在时不创建空库并明确失败。
3. 撤权 changed=false 退出1，便于脚本识别无变更。

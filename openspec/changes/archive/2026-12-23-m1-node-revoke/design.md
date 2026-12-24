## Context
BindingStore 已有 revoke/revoked 与 JSON 持久化；CLI 仅传递空的 revoked 切片。启动参数撤销是最小可审计方式，不等同热撤销。

## Goals / Non-Goals
**Goals:** --revoke hex 解析/交叉校验；撤销移除绑定；revoked 快照传入 accept_one；原客户端握手失败；重启保持未信任；非法参数退出2。
**Non-Goals:** 在线/热撤销、撤销列表撤销恢复、撤销管理子命令/文件锁、配对流程、文件/群组业务、双机验收。

## Decisions
1. 启动顺序：加载 bindings.json → 合并 --trust → 应用 --revoke，撤销优先于同次 --trust。
2. 由于 accept_one 同时持 &mut bindings 与 revoked 切片，连接循环前克隆 revoked 列表（仅启动固定，不在线变化）。
3. 撤销仅通过移除绑定+revoked 记录生效，沿用现有 BindingStore/Business 校验；不新增协议字段。

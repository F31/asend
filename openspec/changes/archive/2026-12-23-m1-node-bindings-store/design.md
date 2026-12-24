## Context
BindingStore 已有 JSON save/load；CLI data-dir 已存放身份。持久化让重启复用已有 active/pending/revoked 状态。

## Goals / Non-Goals
**Goals:** 启动加载/重建空 store；--trust 合并；损坏文件失败且不覆盖；停机保存；端到端重启握手与损坏文件测试。
**Non-Goals:** 原子写/备份/文件锁/并发实例、权限加密、绑定撤销命令、热加载/动态信任、配对流程、双机验收。

## Decisions
1. 文件固定为 data-dir/bindings.json；不存在视为空，存在即 load，失败直接退出1避免静默丢弃信任。
2. 命令行 --trust 在加载后通过 register_pending+activate_after_agree 合并；重复 endpoint 同主体按 store 语义幂等。
3. 仅在 runtime.shutdown 成功后保存；保存失败返回1；不尝试临时文件替换（非原子为已知限制）。

## Context
已有 EndpointIdentity save/load 与 CLI node 生命周期；本卡只做身份目录入口与持久化语义，不实现配对/绑定/监听。

## Goals / Non-Goals
**Goals:** --data-dir 解析；新目录生成；已有目录加载；半目录报错；ready 仅输出公开 endpoint_id；测试重启一致性与权限。
**Non-Goals:** 配对流程/信任绑定/密钥加密/配置格式/监听地址/密钥轮换/备份/Windows ACL/双机验收。

## Decisions
1. 判定基于 cert.der/key.pk8 是否存在；生成后 save 再 load_from_dir 确保返回与磁盘一致且校验证书。
2. 半目录直接错误，不覆盖已有文件。
3. 仅输出 SPKI SHA-256 公开 endpoint_id hex，不打印密钥或证书内容。

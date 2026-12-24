## Context
参考要求 mDNS 查询抑制/撤销委托系统或库，禁止应用与系统同时注册同一实例；本卡不引入新依赖，只实现协议记录模型、缓存约束与委托 trait/重复注册保护，具体系统库适配后续单独评估许可证/平台。

## Goals / Non-Goals
**Goals:** 标签/TXT/TTL/去重/接口移除/广告校验；系统库委托边界与重复注册保护；纯本地测试。
**Non-Goals:** 实际 mDNS 套接字/组播发送、DNS 报文编解码、系统库适配（未引入库）、未授权网卡权限探测、真实双机。

## Decisions
1. 常量：服务名 _asend._tcp.local. / _asend._udp.local.、q=q1、缓存上限 90s。
2. InstanceLabel 16 字节随机非零，编码/解析严格 32 小写 hex，全零拒绝。
3. T 空 TXT；Q 必须恰好一个 q=q1（缺失/重复/错值拒绝）；广告校验端口/主机/接口/TTL 非零。
4. MdnsCache 以 (interface,address,scope_id,port,kind) 去重，到期 now>=expires_at 清理，remove_interface 撤销。
5. MdnsRegistrar 在 backend.register 前登记 active 集合，阻止同接口/kind/label 重复；backend.unregister 成功后移除；browse 结果逐项校验。

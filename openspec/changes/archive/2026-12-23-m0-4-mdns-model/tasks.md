## 1. 实现
- [x] 1.1 InstanceLabel/MdnsServiceKind/TXT 校验/广告校验
- [x] 1.2 MdnsCache TTL 上限/去重/接口移除
- [x] 1.3 MdnsBackend trait 与 MdnsRegistrar 重复注册保护

## 2. 验证
- [x] 2.1 标签/TXT/缓存/广告/重复注册测试；fmt/check/test/clippy/openspec

## 3. 后续不在此卡
- [x] 3.1 实际 mDNS 套接字/DNS 编解码、系统库适配依赖评估、接口权限、真实双机

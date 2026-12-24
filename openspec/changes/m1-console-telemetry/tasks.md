## 1. 立项（本卡范围）
- [x] 1.1 建立变更并写明范围、参考与放行证据边界
- [x] 1.2 标注实施/真机/真实模型任务未开始

## 2. 原型与验证（未开始）
- [x] 2.1 平台/框架/隐私/依赖评估（已完成 platform-review.md：本地只读CLI/JSON首选、无远控/默认上传、无新增依赖；真实宿主NOT_RUN）
- [x] 2.2 最小界面或辅助流程原型（本地只读诊断 CLI console 辅助流程已落地 m1-console-cli，只读快照接口已抽核心 m1-core-snapshot；桌面/移动宿主 UI 未做）
- [x] 2.3a 边界失败负向测试（console 缺失/损坏数据库不覆盖与参数退出2；由 m1-console-boundary 实施）
- [x] 2.3b-local 本地只读权限与离线/恢复负向测试：核心新增 MessageStore::open_read_only（SQLite READ_ONLY + query_only），console 改用只读打开；缺失库不创建、损坏库不覆盖、只读句柄写入被拒绝、数据库字节前后不变、重复读取结果稳定；证据 evidence/m1-console-negative-local-001.md、evidence/m1-console-windows-readonly-001.md（Windows 实机只读文件 SHA-256 不变）
- [ ] 2.3b-permission 远端遥测/用户权限/撤权/策略与账号模型负向测试（相关产品模型未实现，NOT_RUN）
- [x] 2.4a 本地只读 console 真实 Windows 主机证据：Windows 实机只读 messages.db 上退出0、脱敏 counts、SHA-256 不变；见 evidence/m1-console-windows-readonly-001.md
- [ ] 2.4b 真实桌面/移动宿主 UI、策略/账号/服务状态模型、远端遥测与真实平台/模型证据（NOT_RUN）

## 3. 放行（未开始）
- [ ] 3.1 按 D04/D05/附件23 组织联合验收并记录脱敏诊断证据

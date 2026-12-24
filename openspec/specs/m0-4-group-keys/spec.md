# m0-4-group-keys Specification

## Purpose
TBD - created by archiving change m0-4-group-keys. Update Purpose after archive.
## Requirements
### Requirement: group 端点键配置
GroupEndpointKeys MUST 拒绝零主体或零键插入；scheduled 群分发 MUST 在发送前确保除 sender 外所有成员存在端点键，否则返回 MissingEndpointKey 且无投递。

#### Scenario: 配置校验与缺失键
- **WHEN** 插入零键/零主体，或成员缺少键时调度，补齐全部键后再次 validate_for
- **THEN** 零值返回 InvalidGroup；缺键返回 MissingEndpointKey；补齐后校验通过


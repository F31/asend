# m0-4-manifest-pages Specification

## Purpose
TBD - created by archiving change m0-4-manifest-pages. Update Purpose after archive.
## Requirements
### Requirement: 清单分页字节预算
清单页 MUST 至少一条、至多 50 条且编码帧不超过控制帧上限；MUST 不跨页拆条；单条超过上限 MUST 拒绝。

#### Scenario: 长路径清单分页
- **WHEN** 清单包含多条长路径使 50 条编码超过 65,536 字节
- **THEN** 产生多页，每页非空、不超过 50 条且帧长不超上限，拼接后仍为完整清单


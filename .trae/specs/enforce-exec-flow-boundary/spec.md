# 命令臂分层收口（S48）Spec

## Why

S1–S47 已把单体拆成十层目录，`exec/dispatch.rs` 从 2,228 行降到 446 行；但当前分层主要保证「文件放在哪」，还没有完全保证「依赖朝哪走」。

`src/exec/arms/` 仍有 **50 处 `crate::game::` 直接引用**（13 个文件），全局 `exec→game` 共 **120 处**，是分层审计里最大的一组逆向依赖。命令臂同时承担协议解析、玩法判定和落盘编排，导致：

- `exec` 无法脱离玩法层单独测试或替换；
- 同类玩法调用散落在多个 arm 文件里，改一条规则要全仓 grep；
- 新臂继续复制「直接调 game」的写法，S47 的棘轮只能记录，不能阻止。

## What Changes

- 新增 `flow` 命令级用例模块：`flow::conquer`、`flow::land_info`、`flow::guild_ops`、`flow::mail`、`flow::tax`、`flow::misc`，承接本批 13 个 arm 的业务调用。
- 迁移 `exec/arms` 中的 50 处 `crate::game::` 引用；arm 只保留参数解析、调用 `flow`、构造回包/推送。
- `tools/layer_audit.py` 增加一条硬规则：`src/exec/arms/` 下出现 `crate::game` 即判红，不依赖棘轮基线。
- 按新计数更新 `tools/layer_audit_baseline.json`；要求逆向依赖总量 **≤ 314**，`exec→game` **≤ 70**。`exec→flow` 增加属于本批预期，写入 `ARCH_LAYERS.md`。
- 更新 `ARCH_LAYERS.md` 的 S48 记录。
- **不改协议、不改存档格式、不改玩法数值与行为。**

## Impact

- Affected specs：十层依赖方向、命令臂拆分、协议回归。
- Affected code：
  - `src/exec/arms/{conquer,land_pick,guild_cmd,guild_mark,guild_task,mail,tax,task,profile,progress,rank,ai_host,exercise}.rs`
  - 新增 `src/flow/{conquer,land_info,guild_ops,mail,tax,misc}.rs`
  - `tools/layer_audit.py`、`tools/layer_audit_baseline.json`
  - `ARCH_LAYERS.md`
- 数据/协议：无变化；`probe_all.py` 的 14 条只读命令回包与推送应保持同形。

## ADDED Requirements

### Requirement: 命令臂不得直接依赖玩法层

`src/exec/arms/` 下的任何文件 SHALL NOT 出现 `crate::game::` 引用。

#### Scenario: 审计硬规则命中

- **WHEN** 在 `src/exec/arms/` 新增或保留一处 `crate::game::...`
- **THEN** `python tools/layer_audit.py --gate` 退出码为 1，并指出文件与行号

#### Scenario: 命令臂只做适配

- **WHEN** 检查任一 `exec/arms/*.rs`
- **THEN** 它只包含参数解析、`flow::...` 调用、`CmdCtx`/回包/推送组装，不含世界、公会、邮件等玩法规则

### Requirement: flow 提供命令级用例

`flow` SHALL 提供本批 13 个 arm 所需的命令级入口，并保持原 arm 的回包字符串、推送顺序与落盘副作用。

#### Scenario: 出征与地块面板

- **WHEN** 执行 `cmd 6` 或 `cmd 21`
- **THEN** 回包与推送序列与迁移前一致（`cmd 6` 的落地/拒绝分支、`cmd 21` 的城池与资源地字段不变）

#### Scenario: 公会、邮件与税收

- **WHEN** 执行 `621/622/623/624`、`202/204/208/211`、`750/751`
- **THEN** 回包、`90005`/`2121`/`2122` 推送与文件写入与迁移前一致

### Requirement: 分层闸门保持不退化

迁移后逆向依赖总量 SHALL ≤ 314，`exec→game` SHALL ≤ 70；不得新增未记录的逆向依赖组。

#### Scenario: 闸门通过

- **WHEN** 运行 `python tools/layer_audit.py --gate`
- **THEN** 输出 GREEN，且 `exec→game` 计数 ≤ 70

#### Scenario: 行为回归

- **WHEN** 运行 `cargo build --release`、`cargo test --release`、`python tools/probe_all.py`
- **THEN** 构建 0 warning、110 个测试全绿、14 条探针全绿

## MODIFIED Requirements

### Requirement: 十层依赖方向

原规则只按 depth 统计逆向依赖；本次补充「命令臂硬边界」：`exec/arms` 是最外层协议适配，必须经 `flow` 访问玩法层。

`exec→flow` 的计数增加是本批的预期结果，但 `exec→game` 必须从 120 降到 ≤70；`flow→game`、`game→logic` 等既有例外保持原状，不在本批处理。

## REMOVED Requirements

无（本次不移除任何协议、命令或存档字段）。

## Non-goals

- 不迁移 `exec/reply/*` 的剩余 `game` 引用（下一批）。
- 不处理 `game→logic` 的 48 处逆向依赖（需要 `UserCtx` 独立成模型层）。
- 不重写分层审计的 depth 模型，不新增/删除命令，不改数值。
- 不修改运行时存档与 `data/` 下的夹具。

# 公会作战任务协议与运行说明

面向服务端/工具开发者。人类客户端与 AI 盟管读写同一份 `guild_operations.txt`，不存在两套任务状态。

## 1. 数据与状态

- 任务表：`data/guild_operations.txt`（TSV，`#` 头）
- 事件流：`data/guild_operation_events.jsonl`
- 要塞绑定：`data/guild_op_forts.txt`（`op_id / wid / role / uid`）
- 队伍绑定：`data/guild_op_teams.txt`（`op_id / uid / team / role`）
- 主动退出：`data/guild_op_optout.txt`（`op_id / uid`）
- 玩家前线要塞：`data/player_forts.txt`
- 分组：`data/guild_groups.txt`

状态：`1 recruiting`、`2 preparing`、`3 waiting_attack`、`4 executing`、`5 succeeded`、`6 failed`、`7 cancelled`、`8 expired`。

状态推进只看三类事实，不靠人工点按钮：

1. 目标是否已归本公会（城查 `world`，地块查地主所属公会）→ `succeeded`；
2. 当前时间是否进入/超过攻击窗 → `executing` / `failed`；
3. 要塞与队伍绑定是否达到门槛 → `waiting_attack`；建设截止前未达标 → `expired`。

## 2. 创建/编辑标记时携带任务

沿用原版 `621 ADD` / `623 EDT` 的 `[wid, title, content]`，第 4 个参数可选任务对象；不带对象就是原版纯标记，旧客户端不受影响。

```json
[120880, "集结东门", "主力先上", {
  "kind": "city",
  "scope": "all",
  "targets": [120890],
  "radius": 12,
  "fort_main": 2,
  "fort_reserve": 1,
  "fort_min_level": 2,
  "allow_existing": true,
  "build_deadline": 1763900000,
  "attack_start": 1763903600,
  "attack_end": 1763905400,
  "main_per": 1,
  "siege_per": 1,
  "main_total": 6,
  "siege_total": 4,
  "min_troops": 3000,
  "min_main_attack": 100,
  "min_main_intel": 80,
  "min_main_power": 200,
  "min_siege": 60,
  "dual_role": false
}]
```

字段口径：

- `kind`：`fort` 建要塞、`city` 攻城、`pass` 破关、`war` 对公会战争。
- `scope`：`all` 全体、`groups` 指定分组（`groups` 为分组 id）、`members` 指定成员（`members` 为 uid）。
- `radius`：1–40 格（切比雪夫距离，与地图格子一致）。
- `fort_total` 必须等于 `fort_main + fort_reserve`；不传时按两项之和服务端补齐。
- `fort_min_level` 1–10；要塞必须是本人在范围内已建成的前线要塞。
- 主力判定：当前有效兵力 ≥ `min_troops`，攻击 ≥ `min_main_attack`，智力 ≥ `min_main_intel`，主战评分 ≥ `min_main_power`。
- 攻城判定：当前有效兵力 ≥ `min_troops`，攻城值 ≥ `min_siege`。
- 主战评分 = 攻击 × 2 + 智力 + 兵力 ÷ 100。
- 攻城值来自 `DB_hero.destroy_base/destroy_grow` 加武将加成，不用兵力代替。
- `dual_role=false` 时同一队不能同时占主力与攻城名额。
- 攻击时间窗必须满足 `attack_start > now` 且 `attack_end > attack_start`；有要塞要求时 `now < build_deadline ≤ attack_start`。

## 3. 扩展命令（自定义，供脚本/后续原生表单）

| 命令 | 请求 | 回包 | 说明 |
| --- | --- | --- | --- |
| 625 | `[op_id]` | `[{任务 JSON + progress}]` | 详情；查询时顺带推进状态 |
| 626 | `[op_id, 1/0]` | `[0]` / `[-2]` | 报名/退出；退出只影响本人 |
| 627 | `[]` | `[{...},{...}]` | 本公会全部任务 |
| 628 | `[op_id]` | `[0]` / `[-1]` | 取消；创建者或会长/副会长/指挥官 |
| 629 | `[op_id, "team"/"fort", id, role]` | `[0]` / `[-2..-4]` | 绑定队伍或要塞；`role 1=主力/主要塞，2=攻城/备用` |

`629` 绑定队伍前按任务门槛重新评估，不达标返回 `-3`；重复绑定返回 `-4`。

## 4. 原生客户端操作入口

客户端已有「同盟标记」新建/编辑表单：标题（10 字）+ 描述（60 字节）。不需要重打包客户端：**标题以 `@OP` 开头，描述填紧凑任务串**，服务端在 621/623 时自动建任务。

标题示例：`@OP攻城`

描述示例（正好 60 字节）：

```text
T120890 R10 F2,1 L2 S6,4 N3000 A100 I80 P200 G60 O1:1 H2000
```

字段含义：

| 键 | 值 | 说明 |
| --- | --- | --- |
| `T` | 目标 wid，逗号分隔 | 不填则用插旗坐标 |
| `R` | 半径格数 | 1–40，默认 10 |
| `F` | 主要塞,备用要塞 | 如 `F2,1`；总数为两者之和 |
| `L` | 要塞最低等级 | 1–10 |
| `S` | 主力队总数,攻城队总数 | 如 `S6,4` |
| `N` | 每队最低兵力 | |
| `A` | 主力最低攻击 | |
| `I` | 主力最低智力 | |
| `P` | 主力最低主战评分 | |
| `G` | 攻城队最低攻城值 | |
| `O` | 参与范围 | `O0` 全体；`O1:1,2` 分组；`O2:100001,100002` 指定成员 |
| `H` | 攻击开始时间 HHMM | 服务器本地时区；已过则顺延到次日 |
| `D` | 攻击结束 HHMM | 可省略，默认开始后 30 分钟 |
| `B` | 建设截止 HHMM | 可省略，默认开始前 15 分钟 |

标题/描述两处任意一处带 `@OP` 即触发；正文可以写中文说明，再在末尾追加 `@OP ...`，但总字节仍受 60 字节限制。驻地表单显示的坐标就是插旗点，`T` 可改成别的攻击坐标。

任务详情通过 625/627 返回完整 JSON 与实时进度；原版标记列表的 `content` 第一段会被服务端替换为 `[状态] 要塞x/y 队x/y | 任务摘要`，所以不装新客户端也能直接看到「待攻/进攻中/完成」和当前进度。原版详情页读的也是这个字段。

## 5. AI 盟管与成员

配置 `data/guild_ai_config.txt`：

```ini
enabled=1
dry_run=1
guilds=
max_active=2
```

- `enabled` 总开关。
- `dry_run=1` 只写日志，不建地图标记、不建任务；确认目标合理后改 `0`。
- `guilds` 留空表示所有 AI 当会长的公会；填逗号分隔 id 做测试盟白名单。
- `max_active` 同公会活动任务上限，默认 2，与人类发布共用。

AI 盟管发布流程：选本州阶段目标城或 50 格内最近非本会城 → 建“AI 作战任务”标记 → 建任务（1 主 1 备、Lv1、攻击窗 20–60 分钟）→ 推 2121 标记与红点。

AI 成员每 tick 按任务顺序执行：

1. 绑定合格主力队，再绑定合格攻城队；
2. 挂本会已建成、范围内、等级达标的要塞；不够则在自家范围内空地建 Lv1 要塞；
3. `waiting_attack/executing` 且进入攻击窗后，用指定队调用 `attack_city_with_team`，伤害按该队攻城值结算。

AI 不绕过人类权限：任务取消仍按创建者/官员判定，绑定仍按参与范围与门槛判定。

## 6. 验证

```powershell
cd E:\f2\fanby\server
& "$env:USERPROFILE\.cargo\bin\cargo.exe" test --release
& "$env:USERPROFILE\.cargo\bin\cargo.exe" build --release
```

当前结果：`68 passed`，release 构建通过，进程已重启监听 `9100/8091`。

## 7. 已知边界

- 原生入口复用现有「标题 + 描述」输入框，没有新增独立下拉框/复选框；分组、要塞、队伍等用 `@OP` 紧凑串表达。要得到真正的分控件表单，仍需可回编的客户端 JS 工程或额外原生壳。
- 服务端已允许描述 120 字节，但未重打包的客户端仍限制 60 字节；60 字节足够上面这条完整示例。
- 前线要塞建造/升级时长仍用服务端常量（Lv1 建造 3600s、升级 1800s、上限 5 级），尚未与原版 `DB_world_build` 逐项对齐。
- `world::attack_city_with_team` 已支持按队出征与按攻城值拆耐久，但客户端战报展示仍是原有格式。

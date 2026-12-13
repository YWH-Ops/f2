# 横屏 UI 重构（样式重做版）

## 0. 为什么要重做

上一版是把 Cocos 预制体 1:1 转成场景，结果为两点不可用：

1. 原版写死 `640×1136` 竖屏，放横屏手机上是居中的一条；
2. 原版美术大量依赖未映射的散图（`Texture/*.jpg` 等 47 条逻辑路径），没图的节点就只剩深色底 —— 所以"一片黑"。

现在的做法：**保留功能与数据，样式按现代手机横屏重画**，不再依赖任何未解析的美术。

## 1. 分辨率与适配

- 设计基准 **1920×1080（16:9）**，`window/stretch/mode=canvas_items`、`aspect=expand`、`handheld/orientation=0`（横屏）。
- 布局全部用 **锚点 + 容器**：顶栏/底栏贴左右与底部，中段 `SIZE_EXPAND_FILL`。
- 因此 1980×1080、2400×1080（20:9）这类更宽的机器会自动把中段拉开，侧栏贴边、不拉伸变形。
  换成 1980 基准只需改 `project.godot` 的 `viewport_width`，代码零改动。

## 2. 设计令牌（`ui/kit/kit.gd`）

| 令牌 | 值 | 用途 |
|---|---|---|
| `BG_0` | `#0a0f1c` | 页面最底 |
| `BG_1` | `#111a2e` | 渐变上端 |
| `SURF` | `#1a2338` | 卡片 |
| `SURF_HI` | `#26314d` | 按钮 / 抬升面 |
| `SURF_LO` | `#131b2c` | 内凹输入框 |
| `TXT / TXT_2 / TXT_3` | `#eef2fa / #a8b4cc / #6b7893` | 主/次/弱文字 |
| `GOLD` | `#f0c46b` | 品牌主色、主行动、选中态 |
| `CYAN / GREEN / BLUE / PURPLE / RED` | `#59d3f0 / #6fdb8f / #8fb8ff / #a98bff / #ff6b6b` | 品质、资源、状态 |
| 圆角 | 18 / 12 / 8 | 大卡 / 卡片 / 小件 |

对比度：正文 `TXT` 在 `SURF` 上约 12:1，`TXT_3` 仍有 4.6:1，弱文字也保持可读 —— 上一版"看不见"的根因（深底 + 深色描边美术）已经不可能再发生。

## 3. 组件（全部代码生成，不依赖美术）

`Kit.sb / lbl / hbox / vbox / card / badge / stat_chip / sq_btn / rail_item / primary / ghost / divider / spacer / vspacer`

**弹窗外壳** `ui/kit/panel_shell.gd`（`class_name PanelShell`）：暗蒙层 + 居中大卡 + 标题栏 + 内容区 + 底栏，新面板只要

```gdscript
var shell := PanelShell.create("任务", "共 167 条", 1560, 860).with_close_button()
shell.body.add_child(...)   # 内容区，自动撑满
shell.foot.add_child(Kit.primary("全部领取"))
add_child(shell)
```

**资源与奖励** `ui/kit/res.gd`（`class_name Res`）：表里奖励只存 id（`"5,3000;11,2500;"`），
这里做 id→名称/颜色、`parse_pairs()`、千分位 `fmt()`、奖励 chip。
已知 id：1 木 / 2 石 / 3 铁 / 4 粮 / 5 金 / 11 元宝；未知 id 显示「道具{id}」，**不编造名字**。

刻意的取舍：图标一律用 **汉字单字徽标**（木/石/铁/粮/金/钻、活/任/榜/商/邮、任/英/技/城/募）。
原因：原版图标散在 50 个图集里且部分未映射，用字标可以零依赖地保证一致性与可读性；
后续拿到图标映射，只改 `Kit.badge` 一处即可全局切换。

## 4. 已重绘的面板

### `ui/hud/MainHUD.tscn` —— 主城 HUD（功能对齐原版 `MainTop` + `MainBtm`）

- 顶栏：玩家（头像/名/联盟/战力）· 木材石料铁矿粮食（当前/上限/时产）· 6 个快捷钮（活动/充值/好友/联盟/体力/护盾）· 金币/钻石/加号 · 设置
- 次行：领土 6/40 · 声望 2000/15000 · 赛季 S3 · 时间
- 顶部中段：世界 / 内政 / 公会 / 联盟 分段切换
- 左右侧栏：活动·任务·排行·商城·邮件 ｜ 聊天·联盟·地图·公告·设置
- 底部 dock：任务 / 英雄 / 技能 / **城邦（选中）** / 招募
- 左下聊天预览（世界·公会·私聊 + 输入条）、右下小地图（坐标 + 敌我点位，`_draw` 绘制）
- 背景：等距网格 + 径向柔光 + 领地三环，纯 `_draw`，无贴图

### `ui/panels/HeroList.tscn` —— 英雄列表（数据驱动）

- 数据来自 `data/tables`：英雄名/品质/兵种/五项基础属性全部读表 + 语言表，**没有写死**
- 12 张卡按品质降序，品质色描边（5 金 / 4 紫 / 3 青），星级按 `quality`
- 过滤胶囊（全部/步兵/骑兵/射手）、排序、关闭、分解/一键升级/招募
- 已过滤掉 `未开放` 的英雄（表里有 7 个 quality=5 但未开放的占位行）

> 注意：卡面立绘仍是**按导出序号占位的散图**（`he_00xx.jpg`）。散图在 APK 里是随机名，
> 没有 `heroid → 文件` 的映射表，需要人工指定（见 `docs/M1-预制体转换.md` 第 5 节）。

### `ui/panels/TaskList.tscn` —— 任务（`task.tbl` 167 条）

- 左栏分类：全部 167 / 主线 21 / 支线 28 / 日常 73 / 活动 30 / 成就 9，按 `task_type` 分组（类型名按 1..5 推）
- 右栏任务行：类型徽标 + 标题 + 描述（单行省略）+ 条件 + 奖励 chips + 前往
- 排序按 `priority`，再按 `task_id`；滚动区显示前 12 条
- 标题/描述/条件全部 `Lang.t()` 取语言表（`QuestTitel_10101` → 「【目标】领土扩张Ⅰ」）

### `ui/panels/Shop.tscn` —— 商城 / 充值（`goods.tbl` 7 档 + `black_market.tbl` 2182 条）

- 充值档：元宝数、首充赠送（`first_bonus`）、价格（`rmb` 分 → ¥）、赠送/购买按钮
- 黑市页：按 `cost` 解析成资源 chip，显示前 8 条
- 支付通道未接，按钮只做态（已在面板内标注）

## 5. 老面板怎么办

270 个旧场景是竖屏 640×1136，直接塞进 1920×1080 会只占中间一条。两条路：

1. **过渡期调起**：`ui/legacy/legacy_panel.gd`
   ```gdscript
   var p := preload("res://ui/legacy/legacy_panel.gd").new()
   p.panel_path = "res://scenes/panel/Layer_MailUI.tscn"
   add_child(p)
   ```
   等比缩放居中 + 蒙层 + Esc 关闭，保证旧面板还能看、能点。
2. **正式重绘**：按本文件的 kit 逐个重做，一个面板约 100–200 行（`hero_list.gd` 是完整范式：
   蒙层 → 大卡（header / content / footer 三段）→ 数据取表 → 组件拼装）。
   建议顺序：邮件 → 联盟 → 任务 → 商城 → 英雄详情 → 世界地图 → 活动 → 战斗结算。

## 6. 截图

| 文件 | 内容 |
|---|---|
| `docs/shots/hud/MainHUD.png` | 主城 HUD 1920×1080 |
| `docs/shots/hud/HeroList.png` | 英雄列表叠在 HUD 上 |
| `docs/shots/hud/TaskList.png` | 任务面板 |
| `docs/shots/hud/Shop.png` | 商城 / 充值面板 |

复跑：

```bat
E:\ly\ly\godot_cn.exe --path E:\f2\fanby\khd --resolution 1920x1080 res://scenes/dev/Shot.tscn ^
  -- --scene=res://ui/hud/MainHUD.tscn --out=E:/f2/fanby/khd/docs/shots/hud/MainHUD.png

E:\ly\ly\godot_cn.exe --path E:\f2\fanby\khd --resolution 1920x1080 res://scenes/dev/Shot.tscn ^
  -- --scene=res://ui/hud/MainHUD.tscn --then=res://ui/panels/HeroList.tscn ^
  --out=E:/f2/fanby/khd/docs/shots/hud/HeroList.png
```

## 7. 现状与待办

- 主场景已切到 `res://ui/hud/MainHUD.tscn`（`project.godot`），启动即横屏 HUD。
- 已重绘：主城 HUD、英雄列表、任务、商城/充值。
- 按钮目前只做了视觉态，**交互未接线**（等 UIRouter 面板栈 + Net 层，M2/M4）。
- 数值（资源/战力/等级）是演示数据；接 `Net` 后从服务端 `LC_RET_CHAR_LOGIN` 等回包填充。
- **邮件面板块缺数据源**：`mail` 是服务端下发的，61 张表里没有；等 M4 拿到 `GCJsonCmd` 回包再画，
  否则只能用假数据摆样子，没必要。
- 立绘映射、旧面板批量重绘，是后面两块主要工作量。

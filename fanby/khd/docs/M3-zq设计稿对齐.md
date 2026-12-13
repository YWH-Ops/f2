# M3 — 按 E:\zq 设计稿重做 HUD

设计源：`E:\zq\game_project\frontend_web`（Go 后端 + 原生 HTML/JS 前端的那套 SLG）。
本轮只做客户端样式与地图渲染层，不接那套后端（它是另一套协议，与 `E:\f2\fanby\server` 的 XOR 包不同）。

## 一、从设计稿提取的规范（照抄，不改）

| 设计稿来源 | 值 |
| --- | --- |
| `.menu` / `#city-view` / 弹窗 | 面板底 `#2c3e50`，高亮块 `#34495e` |
| `.top-right-btn`、`#btn-exit-city` 等 | 主金 `#f1c40f`，描边铜 `#d35400` |
| 边框、分隔线 | `#7f8c8d`；圆角 5 / 8 / 10 |
| 正文 / 次要 / 更暗 | `#ecf0f1` / `#bdc3c7` / `#95a5a6` |
| 产出绿、敌对红、蓝、紫 | `#2ecc71`、`#e74c3c`、`#3498db`、`#9b59b6` |
| `#resources-panel` | 顶部居中，黑色 60% 胶囊，高 36px，圆角 10 |
| `#top-right-currency` | 右上，金/银/铜三枚 |
| `#task-list-panel` | 左上 `top:80 left:10 w:220`，`rgba(44,62,80,.8)` |
| `#tile-info-panel` | `rgba(38,33,84,.7)`，1px `#7f8c8d`，圆角 5，选中地块后才出现 |
| `#chat-preview-bubble` | 左下 400×50，黑 30%，圆角 8 |
| `#bottom-left-menu .bottom-btn` | 黄底 `#f1c40f`、深字 `#2c3e50`、1px `#d35400`，80×40 |
| 招募 | 右下 `im/zhaomu.fw.png` 大图钮（原本 80px 高） |
| 地图 | canvas 等距，`TILE_WIDTH=160` `TILE_HEIGHT=80`，世界 1000×1000，领地绿/红/蓝/紫格 |

web 是给 1366 宽浏览器写的，1080p 下整体放大 **S = 1.4**（`main_hud.gd` 的 `f()`）。

## 二、落地文件

- `ui/kit/kit.gd` —— 令牌整组换成上面的 web 调色；新增 `pill / gold_btn / board_btn / round_btn / hairline`。
  `card()` 多一个 `stroke_w` 参数，弹窗能画 2px 金边（web 弹窗就是 `2px solid #f1c40f`）。
- `ui/kit/panel_shell.gd` —— 弹窗外壳改为 `#2c3e50` + 2px 金边 + 圆角 10，HeroList / TaskList / Shop 自动跟着变。
- `ui/map/iso_map.gd` —— **新增**，等距地块渲染层：
  - 菱形格 160×80，草地贴图用 `draw_polygon` 的 uv 直接铺进菱形（canvas 是 clip + drawImage，效果一致）
  - 归属格：贴图上叠半透明色（乘算会把红/蓝压成褐色，草地质感全丢，所以用叠加）
  - 湖泊、松树（从设计稿 `im/dt.png` 图集里抠的独立素材）、山石格、主城 + 金色地环
  - 左键拖拽平移 / 滚轮缩放 / 单击选中（选中发 `tile_picked`，HUD 弹地块信息卡）
  - 装饰按 `x+y` 深度排序后统一画，近处盖远处
  - 平时 20fps 重绘（`_pulse` 只驱动选中脉冲），拖拽时立即补绘
- `ui/hud/main_hud.gd` —— 整份重写，按设计稿摆位：
  头像 60px 圆 + 战力/领土金边小牌 → 当前任务卡 → 顶部资源条（+产出 / 存量两行）→
  右上货币三枚 + 地图/标记金框钮 → 选中地块信息卡 → 左下聊天预览 + 好友/邮件圆钮 →
  底部黄钮 武将/技能/联盟/排行/商城/设置 → 右下招募大图 + 放大/缩小/回城圆钮。
- 素材：`assets/ui/zq/`（`grass_big.png` 草地、`city.png` 主城、`deco_tree.png` 松树、
  `tile_rock.png` 山石格、`recruit.png` 招募图、`hero_ph.png` 武将头像占位）。

## 三、功能接线

| 入口 | 行为 |
| --- | --- |
| 当前任务卡 | 打开 `ui/panels/TaskList.tscn`（167 条真实任务） |
| 底部「武将」 | `HeroList.tscn`（596 行 hero 表，过滤「未开放」） |
| 底部「商城」 | `Shop.tscn`（goods 7 档 + 黑市 2182 条） |
| 底部「技能」 | 弹窗列表，取 `hero_type` 19 个兵种 + 各自 `hero_type_skill` 条数 |
| 底部「联盟」 | 弹窗列表，取 `union_level`（等级 / 人数上限 / 木材加成） |
| 底部「排行」 | 弹窗列表，`hero` 按 `attack_base` 排序前 15 |
| 底部「设置」 | 弹窗列表（音量/画质/镜头/版本，纯本地态） |
| 好友 / 邮件 | 弹窗列表（邮件取 `notice` 2 条） |
| 地图 / 回城 | 相机回到主城 |
| 标记 | 点过的地块坐标列表（最多 30 个） |
| 顶/底坐标 | 选中地块后弹信息卡：归属 / 坐标 / 状态 / 四资源产出 / 等级 / 战力 / 耐久 |

**仍是假数据**：资源存量与产出、战力、领土数、聊天消息、湖泊与领地分布。
这些在原作里是服务端下发的（`CG_*` 协议），等接 `E:\f2\fanby\server` 时替换；表驱动的部分（英雄/任务/商城/联盟/技能/排行/邮件）已经是真数据。

## 四、截图 / 复跑

```powershell
# 首次或改图后
& 'E:\ly\ly\godot_cn.exe' --headless --path 'E:\f2\fanby\khd' --import

# 主 HUD
& 'E:\ly\ly\godot_cn.exe' --path 'E:\f2\fanby\khd' --resolution 1920x1080 `
  res://scenes/dev/Shot.tscn -- --scene=res://ui/hud/MainHUD.tscn `
  --out=E:/f2/fanby/khd/docs/shots/hud/zq_main.png

# 带地块信息卡（--selftest 自动选中主城旁地块）
... -- --scene=res://ui/hud/MainHUD.tscn --selftest --out=...zq_tile.png

# 面板叠在 HUD 上
... -- --scene=res://ui/hud/MainHUD.tscn --then=res://ui/panels/HeroList.tscn --out=...

# 直接跑
& 'E:\ly\ly\godot_cn.exe' --path 'E:\f2\fanby\khd' --resolution 1600x900 --position 80,40
```

实测 1600×900 下 `[IsoMap] fps=240`（`-- --fps` 打开打印）。

## 五、还没做

1. 地图数据仍是本地哈希生成的领地/湖泊，未接 `world_city` / `region` 表与服务端地图。
2. 立绘 `heroid → 散图文件` 映射仍缺（散图随机名不可逆），HeroList 用导出序号占位。
3. 270 个旧竖屏面板没重绘，仍走 `ui/legacy/legacy_panel.gd` 等比缩放壳。
4. 行军线、选中队伍、战斗结算、内城视图尚未实现。

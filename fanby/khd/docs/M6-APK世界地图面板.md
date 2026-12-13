# M6 · APK 世界地图面板（原图接入）

## 一、这张图是什么

`E:\f2\fanby\godot_export\02_sprites_loose\jpg\jp_0012.jpg` —— 554×546，有 10 州州界、中心一圈环形（禁地）。
`jp_0011.jpg` 同尺寸、同构图，无州界（底稿）。

它是原版「世界地图」面板的整幅大陆示意图，配套 UI 帧在 `ui_main_mini_map`：
`map_border`(24×6 九宫格)、`map_all_border`(8×8)、`map_sign_frame`(46×32)、`map_sign`(26×38)、
`city_main`(22×21)、`city_state`(24×23)、`pass_gate`(29×21)。

之前漏掉的原因：`tools/_find_bigimg.py` 只筛宽或高 ≥1000px 的图，554 的没进列表。

## 二、它不能当地表主视角（结论有数据支撑）

主视角是 1250×1250 等距世界（`world_city` 6215 行，`wid = x*10000+y`）。这张图与它不是同一坐标系：

1. **等距仿射拟合**（`tools/_fit_worldmap.py`）：`u=(x-y)a+cx, v=(x+y)b+cy` 全网格搜索，最佳解把 6215 个点压成一块规整菱形塞进大陆中部，叠加图 `docs/shots/hud/_worldmap_fit.png` 完全不贴轮廓。
2. **用真坐标点对反解**（`tools/_fit_mmap.py`）：`client_mini_map_name` 322 行给 `wid + pos="x1,y1;x2,y2;x3,y3;x4,y4;"`，取第 1 组 `+290` 当图内坐标，做最小二乘：

   | 模型 | 中位残差 | P90 | 最大 |
   |---|---|---|---|
   | 一般仿射 `u=a·x+b·y+c` | 85.9 px | 183 px | 338 px |
   | 等距 `u=a(x-y)+c, v=b(x+y)+d` | 84.8 px | 188 px | 344 px |

   图只有 554 px 宽，残差中位就吃掉 15% 宽度 → 不是线性映射。
3. **偏移穷举**（`tools/_probe_off.py`）：4 组坐标 × 偏移 {0,200,250,290,300} 打在图上测落陆率，最高 38.8%（第 4 组 off=290），说明 `pos` 也不是这张 554 图的像素坐标（很可能是各州小图的局部坐标）。
4. **图像分割切州**（`tools/_split_worldmap.py`）：州界只有 1px 浅色，腐蚀+4 邻接 BFS 只分出 1 整块 191075px 的大陆，切不出 10 个州块，无法用 bbox 配对求仿射。

→ 这张图不能当逐格地表用。放大到 1250 格会糊成一片，等于又编造一次地形。

## 三、主视角地表为什么只能这么铺

APK 里逐格地形资源只有 `terrain_base_tile_ids` 41 张 200×100 菱形砖（`tools/apk_tile_mask.py` 量出剖面：land 20 / coast 20 / water 1），
以及 `terrain_ground_colors` 63 张野地图、`terrain_wall` 142 件、`terrain_city_part*` 9 件、`terrain_hill` 3 件、`terrain_flags` 6 件。
571 个 `.jsc` 全量 ASCII 扫描，`terrain_*` 字符串 0 命中（拼砖逻辑不在客户端脚本里，或在服务端/原生层）。
所以原版的"地图"就是**程序按砖自动拼 + 表里的城/资源地/野怪点**，不存在一张画好的逐格地表。M5 的做法与之一致。

## 四、已接入的东西

`ui/hud/main_hud.gd`：

- `_open_world_map()`：全屏遮罩(黑 62%) + 居中卡片(深藏青 + 2px 金边 + 圆角 10)；
  卡片里是 `assets/ui/worldmap/world_map.jpg` 原图 554×546，外套 2px 金框；
  标题「世界地图」+ 右侧「297 座城寨 · 主城 达拉卡」；下方 10 州 chip（`1 · 57区` … `10 · 安提普斯`）；底部「回主城」「关闭」。
- 点州 chip → `_map.zoom = 0.9` + `_map.center_on(州锚点)` + 关面板 + toast；点遮罩关闭。
- 右上「地图」钮由原来的"回主城"改成打开这个面板（回主城在面板底部）。
- `ui/map/iso_map.gd` 新增 `regions()`（10 州的 id/名字/锚点格/归属）与 `city_cluster_count()`。
- 主城名兜底：`world_city.name` 对主城是空的，退回最近的 `world_junxian` 郡名 → 实测取到「达拉卡」。

截图：
- `docs/shots/hud/world13_map_panel.png`（面板全貌）
- `docs/shots/hud/world14_region_jump.png`（点「4 · 蒙斯特」后相机跳到 (557,733)，落到一座 5×5 城寨）

## 五、已验证

```
[demo] 世界地图面板 州数=10 城寨=297
[demo] 跳转前 相机=(627, 628) 目标州=蒙斯特 锚点=(557, 733)
[demo] 跳转后 相机=(557, 733) 州=蒙斯特
```

## 六、复现

```
& 'E:\ly\ly\godot_cn.exe' --path 'E:\f2\fanby\khd' --resolution 1920x1080 `
  res://scenes/dev/Shot.tscn -- --scene=res://ui/hud/MainHUD.tscn --demo=worldmap `
  --out=E:/f2/fanby/khd/docs/shots/hud/world13_map_panel.png
```

`--demo=regionjump` 跑州域跳转，`--demo=attack` 跑出征链路。
注意 `shot.gd::_grab` 是协程，调用处必须 `await grab.call(...)`，否则会抓到半清屏的纯色图。

## 七、地表改回 APK 素材（本轮）

原 M5 的地表是**一张 1 号沙地砖铺满**，所以整张图看上去是一片均匀土黄。现在改成：

- 底砖：`terrain_base_tile_ids/1`（200×100 菱形沙地）逐格平铺，亮度按 `_hash` 抖 ±1.8%，避免死板；
  试过混 2 号与 20..37（干裂/草斑变体），但它们在等距格上会拼出规律菱形暗斑，像棋盘，已撤回。
- 荒野点缀（只在无数据的格子上，纯装饰不参与玩法），密度从原来的 1% 提到 6.6%：

  | 素材 | 每千格 | 说明 |
  |---|---|---|
  | `terrain_hill/hill_{1,2,5}` | 10 | 沙丘压地阴影 |
  | `terrain_deco/mountain{1..5}` | 28 | 五座山体 |
  | `terrain_deco/part_{75,76,77,94,95,96,122,123,124}` | 18 | 遗迹/残岩 |
  | `terrain_deco/farming_center` | 8 | 农田 |
  | `terrain_deco/training_center` | 2 | 训练场 |

  缩放 0.85–1.15 随机、深度参与排序，所以不成行。

产出对比见 `docs/shots/hud/world15_mid.png`（zoom 0.5，中心主城）。

操作链回归：`--demo=attack` 仍是 领土 26→27、石产出 1000→1030/秒、战力 13200→13139。

## 七点五、海陆与海岸拼砖（APK 世界图当轮廓用）

地表的海不是编的，是用 APK 世界图的海陆形状做的：

1. `tools/_build_land.py`：
   - 种子 = 6215 个 `world_city` 格（必须站在陆上）
   - 轮廓 = `jp_0011.jpg`（无州界版）的陆地像素，62.5% 是陆
   - 合成规则：离种子 ≤9 格（chamfer 距离变换）一律算陆地，保证城不泡在海里；更远处按 APK 图的轮廓
   - 输出 `assets/map/world_land.png`，1250×1250 灰度（255=陆 0=海），陆地占比 82.8%
2. `iso_map.gd`：`_load_land()` 载入掩码，`is_land(c)` / `water_at(c)` 真查像素（原来 `water_at` 是 `return false` 的假接口）
3. 拼砖策略（全部 APK 砖，`tools/_tile_water.py` 量过每张的水向）：

   | 情形 | 砖 | 依据 |
   |---|---|---|
   | 陆·四邻无海 | 1 | 纯沙地 |
   | 陆·有海邻 | `COAST[四邻水位]` ∈ 10..19 | 按实测水向做最近匹配，`tools/_coast_table.json` |
   | 海·四邻全陆（孤立水坑） | 40/42/44/46 | 实测水占比 0.04–0.07，正是"沙里一角水" |
   | 海·三邻陆（岸线内侧） | 41/43/45/47 | 水占比 0.30–0.35 |
   | 其余海面 | 3 | 纯水 0.98 |

4. 点海格会得到「海域 / 不可占领」的地块卡，不会误触发出征。

截图：`docs/shots/hud/world19_coast_wide.png`（内陆湖 + 海岸过渡砖）、`world17_coast_close.png`（贴脸看海岸）。

## 八、仍然缺的

- 世界地图面板上叠城点：`client_mini_map_name` 的 4 组 `pos` 语义未解（见第二节第 3 条），不敢乱标，宁可不画。
- `ui_main_mini_map` 的 `city_main / city_state / pass_gate` 图标、`map_border` 九宫格边框还没用上（面板目前是自绘金框）。
- 州域高亮（点 chip 在图上框出该州）同样卡在没有"州 → 图内多边形"的映射。

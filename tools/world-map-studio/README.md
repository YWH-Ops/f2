# 星尘 · 世界地图生成器

面向 f2《星尘：燃烧之地》的独立 2D 地图配置与生成工具。浏览器本地运行，无 npm 依赖、无后端数据库；不上传地图或素材到外部服务，也不修改 Godot 客户端、Rust 服务端或其他工具。

## 启动

需要 Node.js 18+（开发验证使用 Node 22）。

```bash
cd tools/world-map-studio
node server.mjs
```

访问：**http://127.0.0.1:8765/**

- 端口被占用时会自动尝试后续端口，以终端打印的实际地址为准。
- 指定端口：`node server.mjs --port=9000`。
- 如要允许局域网访问：`HOST=0.0.0.0 node server.mjs --port=8765`。这会把本地工具暴露给局域网，请自行确认网络环境。
- 也可以用任意静态 HTTP 服务托管本目录；不要直接双击 `index.html`，ES 模块在 `file://` 下会受浏览器限制。
- 停止服务：终端按 `Ctrl+C`。

## 已实现

### 1. 3 / 4 层州与州级参数

- 默认三层：8 个外围出生州、4 个中间资源州、1 个中央核心州。
- 可切换四层：8 外围、4 中间、3 内层资源、1 核心；可修改每层州数量。
- 每层可设置默认州大小、关卡数、城池数、最低/最高城池等级。
- 默认州大小为外层 140%、中间资源层 110%、四层模式的内层资源 85%、核心 50%。
- 世界使用完整 `1250×1250` 方形域，等距投影后是铺满画面的菱形；四角与四边均归属外层州，不再有圆形外海或层间空白环。
- 各层为同心方形环，总面积按该层 `Σ 州大小权重` 分配；同层州按各自大小分配方形周长份额。因此参数会真实影响生成面积，而不只是显示值。
- 相邻层共享同一条自然内层边界，最外圈锁定世界四边并显式保留四个角；自然曲折主要用于径向州界和内层边界。
- 生成后左侧显示每层“州均格数”，右侧显示当前州实测面积；当前默认种子下，三层约为 12.95 万 / 11.09 万 / 8.28 万格每州，四层约为 10.81 万 / 9.46 万 / 8.41 万 / 6.70 万格每州（自然噪声下有小幅浮动）。
- 单州可手动改成独立大小，调整层默认值时不会覆盖；点击“大小恢复跟随层”即可重新使用层默认。
- 旧工程中未手动修改的统一 100% 默认值会迁移到上述递减布局；已标记独立或非 100% 的手动值会保留。

![完整菱形世界预览](examples/diamond-full-preview.jpg)

![默认三层州实际面积梯度](examples/state-area-gradient.jpg)

- 可单独启用/停用某个州、修改州名和参数；停用州保留配置，可随时恢复。
- 点击地图上的州或使用右侧下拉框选择州。
- 支持把当前州的三层地形与隔离带配置复制到同层或全部州。
- 相同随机种子与配置生成相同结果。

### 1.1 自然州界与山口/渡口

默认使用自然边界，不再用直线或规则扇区切分州域：

- 相同 `seed` 下，以周期 value noise、域扭曲和多尺度折线生成边界；首尾角度严格闭合。
- 同层相邻州共享同一条径向边界，相邻层复用同一条内环折线，避免缝隙和重叠；外边界始终贴合完整方形。
- 可调“边界曲折度”（默认 65%）；0% 接近平滑规则形态，越高越蜿蜒。
- 可调“山脊 / 河道贴合”（默认 70%）：边界在局部候选偏移中按地貌潜力做连续选线。
- 山脉隔离带优先沿低山脊阻力处设置山口；河流隔离带优先沿低水流阻力处设置渡口。
- 隔离带跟随同一条内侧边界折线，并在关口周围留口；关口导出包含 `boundaryT`、`passageKind` 与 `geomorphScore`。
- “规则几何（对比）”使用直线径向边和同心方形内外边界，方便同 seed 对照。

这里的山脊/河道是与生成边界一致的程序化地貌势场，不是从真实 DEM 或原版山体矢量提取。若后续接入真实山脉/河流数据，可替换 `geomorphPotential()` 为采样 DEM/水系距离场，现有 DP 选线与关口结构可继续使用。

修改前后对比：

![规则几何与自然边界对比](examples/boundary-comparison.jpg)

### 2. 三层地块素材与分类素材库

每个选中的州可独立配置：

1. **第一层**：单张基础地皮。
2. **第二层**：多张细节图随机混用，可调出现密度。
3. **第三层**：创建多种土地类型（木材/石料/铁矿/粮食），每种类型可添加多个等级，并为每个等级单独上传图片。

另有：

- 城池素材：1–10 级分别绑定图片和缩放。
- 河流素材、山体素材、道路素材。
- 多文件选择、拖入上传、缩略图预览、重命名、移动分类、删除。
- 上传图保存在当前浏览器的 IndexedDB；工程参数自动保存在 localStorage。
- 清除浏览器站点数据会删除本机素材与草稿，请用“导出 JSON”备份。
- 导出 JSON 时可选择内嵌上传图片 Data URL，之后在另一台电脑“导入工程”可恢复图片。

内置图仅为程序化占位示意，不是 APK 原版美术。要使用已恢复的原版素材，可从 `fanby/khd/assets/ui/atlas/terrain_*.png` 等实际图集裁切后上传；当前仓库未包含完整 `assets/`，工具不会声称已自动读取它们。

### 3. 城池、道路、关卡隔离带

- 每州第一座城为州城，其余城池按数量与等级区间生成。
- 支持 1 格、3×3、5×5 脚印；导出建议行时展开占格并写入 `belong_city`。
- 道路根据城池自动生成：州城连接本州城池、关卡，并通过关卡连接更深层州城。
- 可关闭自动道路、选择道路图和 1–3 格线宽。
- 关卡沿本州内侧自然边界生成；山脉模式命名为山口，河流模式命名为渡口。
- 隔离带可选河流、山脉或不生成，并跟随边界走向。
- 河流/山脉在关卡附近预留缺口；宽度会影响导出的水面/山体格。
- 可占领资源点按州域普通格的百分比抽样（默认 0.5%），避开道路、城池、水面和山体。

### 4. 预览与导出

- 等距菱形视图：沿用 `iso_map.gd` 的 `TW=200`、`TH=100` 投影关系。
- 平面坐标视图：便于核对州界与 `x/y`。
- 拖拽平移、滚轮缩放、适应全图；可开关州名、道路、隔离带、城池、地表。
- 悬停查看 `x/y/wid`、州和格子类型；点击州进行配置。
- 导出 2400×1600 PNG，或导出当前画布 PNG。
- 导出完整 JSON：工程、州多边形、城/关/路/资源点、建议表行、地形字符串、素材清单。
- “导入工程”可恢复 JSON 中的配置与内嵌素材。

## 项目坐标与数据格式

以现有代码为准：

- Godot 世界：`1250 × 1250`，本工具输出 `x,y = 0..1249`。
- `wid = x * 10000 + y`。
- 等距投影：`screenX=(x-y)*100*zoom`，`screenY=(x+y)*50*zoom`；与 `iso_map.gd` 的单元格一致。
- 服务端地形文件：`terrain_all.bin`、`terrain_deco.bin`、`terrain_resource.txt` 长度均为 `1,565,001`。
- 服务端索引：`(serverX-1)*1251 + (serverY-1)`，其中 `serverX=x+1`、`serverY=y+1`。因此导出串中 Godot `x,y` 的位置是 `x*1251+y`，最后一行/列保留默认字符。
- 资源等级码与字符映射来自 `fanby/server/src/game/land.rs`：例如 11/12、22/23/24/25、31–34、41–44 直到 91–94。
- 水面：仅实际河流隔离带在 `terrain_all` 写 `Z`（服务端映射为 TerrainAll 10，`isWater`）；完整方形世界的四角和边缘不再自动生成圆形外海。
- 山体：`terrain_deco` 写 `Z`（映射为 Deco 10，`isMountain`）。
- 特殊格与城池占格的资源串写 `G`，对应资源码 11；这不等于已生成可占领的 `world_city` 节点。

### JSON 主要字段

```text
schema                         stardust.world-map/v1
project                        可重新导入的完整配置
boundary                       自然/几何模式、曲折度、贴合度与算法说明
worldShape / worldBounds       square-iso-diamond 与完整 0..1249 世界边界
stats.stateCells               已归属州域格数；全部启用时为 1,562,500
stats.layerAreas               每层州域格数 total/count/average/min/max
states[]                       州多边形、共享边界、方形半边长、角度、素材与隔离带配置
cities[] / gates[]             城池/关卡中心、等级、脚印、素材、州归属
roads[]                        端点、逐格 points、道路素材与宽度
resourceNodes[]                资源点坐标、等级、resourceCode、landTypeId
barriers[]                     河流/山脉路径
suggestedRows.world_city       城池占格展开后的表风格建议行
suggestedRows.region           州建议行（新 region_id，不是原版 10 州 ID）
suggestedRows.world_anchor     州中心、兼容 radius、halfExtent 与外接角半径建议值
suggestedRows.world_junxian    3×3/5×5 州城的郡城建议行
suggestedRows.resource_nodes   资源点建议数据；param 暂为 null
terrain.resource               terrain_resource.txt 的完整 ASCII 内容
terrain.terrainAll             terrain_all.bin 的 ASCII 字节内容
terrain.terrainDeco            terrain_deco.bin 的 ASCII 字节内容
assets[]                       被引用素材；可选内嵌 dataUrl
conversion.ready               当前固定为 false
```

`examples/default-3-states.example.json` 是精简交换样例：包含默认布局和建议表行，但不包含完整地形串，资源点只保留前 100 个。

## 尚未闭环的服务端/客户端接入

**请勿直接覆盖现有区服数据或把建议行当成已验证的导入补丁。**

当前导出是“可转换的新地图中间格式”，原因：

1. 新布局是 13/16 个同心方形环州，不是原版 10 州边界；`region_id` 需要重新分配，语言表、州名、相邻关系和出生州配置需同步。
2. `world_anchor` 的 `radius/left_down_wid/right_up_wid` 语义来自原版表，当前只写建议值；其中 `radius` 保留为方形环半边长，另附 `halfExtent/outerCircumradius`，均尚未用服务端区域判定验证。
3. 城池 `param`、`facade`、`name/description`、耐久和守军仍需按原版/服务端规则转换。尤其：原版 5×5 城池中心是 `city_type=8` 郡城，`city_type=6` 王城在原表中是单格。
4. 资源点的 `param` 常见为 `71001/72002` 外观/预制组，并不直接等于土地等级；等级主要由 `terrain_resource` 推导。因此 `resourceNodes` 保留等级码，`suggestedRows.resource_nodes.param` 为 `null`，避免伪造映射。
5. 替换地形后还要处理 `land_overrides.txt`、`characters.txt` 中的领地、AI 建造/出生点、联盟/归属、运行期存档和战争相关数据。
6. 客户端 `world_city`/`region` 等表、语言表和地图资源需要重新导入；本工具没有修改或验证 Godot 加载流程。

建议转换顺序：备份 → 生成并人工检查 JSON/PNG → 写独立转换脚本 → 在隔离测试服导入新 region/anchor/city 与地形 → 验证寻路、关卡通路、资源等级、占领和存档 → 再考虑正式区服。

## 测试

```bash
cd tools/world-map-studio
node --test tests/core.test.mjs
```

覆盖：默认 3 层、4 层切换、州参数、停用州、确定性、四角/四边与全格覆盖、相邻层共享边界、面积梯度、自然边界共享边与闭合、seed/曲折度变化、城池脚印归属、山口/渡口与隔离带缺口、规则模式回归、道路、资源点、山地/河流、无圆形外海、地形串长度、城池表行展开、素材内嵌、导出结构和校验。

## 目录边界

```text
tools/world-map-studio/
  index.html
  style.css
  app.mjs          界面状态与素材交互
  core.mjs         纯生成算法、坐标、资源码、导出
  preview.mjs      Canvas 等距/平面预览与 PNG
  storage.mjs      IndexedDB / localStorage
  server.mjs       零依赖本地静态服务
  tests/
  examples/
```

本目录独立于 `fanby/khd/tools/` 与 `fanby/server/tools/`。未提交 Git。

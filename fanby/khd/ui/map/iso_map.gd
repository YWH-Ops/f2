extends Control
## 原版世界地图渲染 + 地图操作
##
## 地图数据全部来自 APK 导出的真表，不是程序生成的地形：
##   world_city       6215 个地块。wid = x*10000 + y，坐标 6~1246（世界 1250×1250）
##                    city_type 1=玩家中心 2=领地 3=分城 4=要塞 5=玩家墙
##                    6=码头(69) 7=NPC 城墙(2232) 8=NPC 城/关隘(228) 9=NPC 要塞资源地(3686)
##                    野外普通资源点不在该表，由 terrain_resource.txt 全图解码。
##   world_junxian    56 个郡城（center_wid 同口径）
##   region           10 个州，名字在语言表（57区 / 哈克 / 科普罗 / 蒙斯特 / 达拉斯 / 马萨拉 / 赞比加 / 雷阿诺 / 卡拉多纳 / 安提普斯）
##   res_output       区块产出（res_type = 类别*10 + 等级）
##
## 素材：terrain_* / ui_main_land_select 图集（APK 原图），尺寸与锚点见 data/map/tileset_apk.tbl
##
## 交互：左键拖拽 / 滚轮缩放 / 单击选中；HUD 调 attack(cell) 出征

signal tile_picked(cell: Vector2i)
signal tile_info_changed(cell: Vector2i)
signal assault_done(ok: bool, text: String)

const TW := 200.0
const TH := 100.0
const WORLD := 1250
const ATLAS := "res://assets/ui/atlas/"
const TB_PATH := "res://data/map/tileset_apk.tbl"

const OWNER_NONE := 0
const OWNER_ME := 1
const OWNER_RED := 2
const OWNER_BLUE := 3
const OWNER_PURPLE := 4

const OWNER_NAME := {
	OWNER_NONE: "中立",
	OWNER_ME: "我的领地",
	OWNER_RED: "赤鸦军团",
	OWNER_BLUE: "苍蓝同盟",
	OWNER_PURPLE: "紫曜教团",
}
const GLOW := {
	OWNER_ME: "terrain_ground_colors/green_1",
	OWNER_RED: "terrain_ground_colors/red_1",
	OWNER_BLUE: "terrain_ground_colors/blue_1",
	OWNER_PURPLE: "terrain_ground_colors/purple_1",
}
const GLOW_NEUTRAL := "terrain_ground_colors/expansion_of_tips_2"

# CommonData.landTypeDefine：6 码头、7 NPC 城墙、8 NPC 城市、9 NPC 要塞。
# 注意：9 同时是带 NPC 守军的可争夺资源格，不等同于普通野外无主资源点。
const TYPE_NAME := {6: "码头", 7: "NPC 城墙", 8: "NPC 城池", 9: "资源地（NPC 守军）"}
const RES_IDS := {1: "木", 2: "石", 3: "铁", 4: "粮"}
const MAIN_BUILDING_PARTS := [95, 119, 120, 121, 130]
const BETWEEN_BUILDING_PARTS := [94, 95, 96, 130]
const WALL_HIDE_PARTS := [104, 105, 106]
## BuildComponentType.getBuildingScaleTime() == 0.5。
const BUILDING_SCALE := 0.5
## 9×9 槽位中心为 row=4,col=4；原脚本以 5 为 1-based 中心。
const BUILDING_CENTER := 4

## 四邻水位（bit1=N 2=S 4=W 8=E）→ APK 海岸过渡砖 id
## 由 tools/_build_land.py 用实测水向（tools/_tile_water.json）在 10..19 里做最近匹配得出
const COAST := {
	1: 15, 2: 17, 3: 19, 4: 18, 5: 15, 6: 17, 7: 16,
	8: 11, 9: 13, 10: 11, 11: 12, 12: 18, 13: 14, 14: 10, 15: 12,
}

## 预览可生成明确标记的虚构势力；联网时必须为 false，只使用服务器状态。
var mock_ownership := true
var network_live := false
var zoom := 0.5
var selected := Vector2i(-1, -1)
var hovered := Vector2i(-1, -1)

var _cam := Vector2.ZERO
var _center_cell := Vector2i.ZERO
var _last_size := Vector2.ZERO
var _redraw_acc := 0.0
var _pulse := 0.0
var _want_fps := false
var _fps_acc := 0.0
var _drag := false
var _moved := 0.0

var _tb: Dictionary = {}
var _sprites: Dictionary = {}
var _tex: Dictionary = {}
var _bg := Color("#151310")

var _nodes: Dictionary = {}
var _rt_list: Array = []
var _res_out: Dictionary = {}
var _clusters: Array = []
var _cl_of: Dictionary = {}
var _jun: Dictionary = {}
var _region_name: Dictionary = {}
var _region_anchor: Dictionary = {}
var _capital := Vector2i.ZERO
var _capital_name := ""

var _stock := {"粮": 91000.0, "木": 80000.0, "石": 62000.0, "铁": 48000.0}
var _rate := {"粮": 0.0, "木": 0.0, "石": 0.0, "铁": 0.0}
var _owned := 0
var _armies: Array = []
var _marches: Array = []
var _power := 0
var _mountain_img: Image = null
var _tile_id_img: Image = null
var _deco_id_img: Image = null
var _wild_res_img: Image = null
var _resource_codes: Dictionary = {}
var _facades: Dictionary = {}
var _live_rows: Dictionary = {}
var _external_marches: Array = []
var _field_info: Dictionary = {}
var _view_timer := 0.0
var _last_view_cell := Vector2i(-1, -1)
var _last_army_states: Dictionary = {}
var _selected_detail: Dictionary = {}


func _ready() -> void:
	mouse_filter = Control.MOUSE_FILTER_STOP
	clip_contents = true
	_last_size = size
	_want_fps = OS.get_cmdline_user_args().has("--fps")
	for a in OS.get_cmdline_user_args():
		if String(a).begins_with("--zoom="):
			zoom = clampf(float(String(a).substr(7)), 0.05, 1.8)
		elif String(a).begins_with("--center="):
			var kv := String(a).substr(9).split(",")
			if kv.size() == 2:
				_center_cell = Vector2i(int(kv[0]), int(kv[1]))
	_load_tileset()
	_load_land()
	_load_resource_codes()
	_load_world()
	if Session.state == Session.State.IN_GAME:
		bind_live_state()
	if _center_cell == Vector2i.ZERO:
		_center_cell = _capital
	_center_on(_center_cell)
	set_process(true)
	if _want_fps:
		print("[WorldMap] nodes=", _nodes.size(), " jun=", _jun.size(), " capital=", _capital,
			" ", _capital_name, " owned=", _owned, " power=", _power,
			" clusters=", _clusters.size())


# ------------------------------------------------------------------ 数据
func _load_tileset() -> void:
	var txt := FileAccess.get_file_as_string(TB_PATH)
	if txt.is_empty():
		push_error("[WorldMap] 读不到 " + TB_PATH)
		return
	_tb = JSON.parse_string(txt)
	_sprites = _tb.get("sprites", {})
	_bg = Color(String(_tb.get("bg", "#151310")))


func _t(key: String) -> Texture2D:
	if _tex.has(key):
		return _tex[key]
	var path := ATLAS + key + ".png"
	if not ResourceLoader.exists(path):
		# 地图扩展素材尚未导入时静默跳过；海陆掩码等关键缺失由加载处单独报告。
		_tex[key] = null
		return null
	var tx: Texture2D = load(path)
	_tex[key] = tx
	return tx


func _load_world() -> void:
	for r in Tables.all("region"):
		_region_name[int(r["region_id"])] = Lang.t(String(r["show_name"]))

	# res_output：res_type = 资源等级*10 + 外观编号，值是 "资源id,每小时数量;"。
	# 与服务端 land.rs::res_output 保持一致，不再除以 60。
	_rt_list.clear()
	_res_out.clear()
	for r in Tables.all("res_output"):
		var rt := int(r["res_type"])
		var one := {}
		for seg in String(r["res_output"]).split(";", false):
			var kv := seg.split(",")
			if kv.size() == 2:
				one[int(kv[0])] = int(kv[1])
		if one.is_empty():
			continue
		_res_out[rt] = one
		_rt_list.append(rt)
	_rt_list.sort()

	# world_anchor：每州的中心点（州名拉远时当路标）
	_region_anchor.clear()
	for r in Tables.all("world_anchor"):
		var aw := int(r["anchor_wid"])
		if aw <= 1:
			continue
		_region_anchor[int(r["region_id"])] = Vector2i(aw / 10000, aw % 10000)

	for r in Tables.all("world_city"):
		var wid := int(r["wid"])
		var x := wid / 10000
		var y := wid % 10000
		if x < 1 or y < 1 or x >= WORLD or y >= WORLD:
			continue
		var lv := int(r["param"]) % 100
		if lv < 1:
			lv = 1
		var t := int(r["city_type"])
		var c := Vector2i(x, y)
		_facades[c] = String(r.get("facade", ""))
		if t == 9:
			# 资源等级码与服务端 terrain_resource.txt / land_overrides.txt 同源，
			# 不能用哈希随机决定林地、矿地或等级。
			var rt: int = int(_resource_codes.get(str(wid), 11))
			lv = clampi(rt / 10, 1, 9)
			var out: Dictionary = {}
			var best := ""
			var bestv := 0
			for k in (_res_out.get(rt, {}) as Dictionary):
				var v := float(_res_out[rt][k])
				out[String(RES_IDS[int(k)])] = v
				if int(_res_out[rt][k]) > bestv:
					bestv = int(_res_out[rt][k])
					best = String(RES_IDS[int(k)])
			if best.is_empty():
				best = "粮"
			_nodes[c] = {
				"wid": wid, "t": t, "static_t": t, "lv": lv, "reg": int(r["region"]),
				"nm": _res_land_name(best, rt), "own": OWNER_NONE,
				"pow": 0, "rt": rt, "out": out,
				"res": best, "rate": 0.0, "userid": 0, "union_id": 0,
				"dur_cur": 0, "dur_max": 0, "server_row": {},
			}
		else:
			_nodes[c] = {
				"wid": wid, "t": t, "static_t": t, "lv": lv, "reg": int(r["region"]),
				"nm": Lang.t(String(r["name"])), "own": OWNER_NONE,
				"pow": _garrison(t, lv), "rt": 0,
				"out": {"粮": float(lv) * 9.0, "木": float(lv) * 5.0,
					"石": float(lv) * 4.0, "铁": float(lv) * 3.0},
				"res": "粮", "rate": float(lv) * 21.0,
				"userid": 0, "union_id": 0, "dur_cur": 0, "dur_max": 0,
				"server_row": {},
			}

	for r in Tables.all("world_junxian"):
		var wid2 := int(r["center_wid"])
		var cx := wid2 / 10000
		var cy := wid2 % 10000
		if cx < 0 or cy < 0 or cx >= WORLD or cy >= WORLD:
			continue
		_jun[Vector2i(cx, cy)] = {"nm": Lang.t(String(r["name"])), "reg": int(r["junxian_id"]) / 100}

	_pick_capital()
	if mock_ownership:
		_seed_territory()
		_seed_armies()
	_recount()
	_build_clusters()


## 原版里一座城=一片连通的 3×3 / 5×5 区块（王城 5×5、郡城 3×3、小城 1 格），
## 表里是逐格铺的，所以先做连通块归并，一座城只画一栋楼。
func _build_clusters() -> void:
	_clusters.clear()
	_cl_of.clear()
	var seen := {}
	for c in _nodes:
		if seen.has(c):
			continue
		var t := int((_nodes[c] as Dictionary)["t"])
		if t < 6 or t > 8:
			continue
		var cells: Array = []
		var stack: Array = [c]
		seen[c] = true
		while not stack.is_empty():
			var p: Vector2i = stack.pop_back()
			cells.append(p)
			for d in [Vector2i(1, 0), Vector2i(-1, 0), Vector2i(0, 1), Vector2i(0, -1),
					Vector2i(1, 1), Vector2i(1, -1), Vector2i(-1, 1), Vector2i(-1, -1)]:
				var q: Vector2i = p + d
				if seen.has(q):
					continue
				var m: Dictionary = _nodes.get(q, {})
				if m.is_empty() or int(m["t"]) < 6 or int(m["t"]) > 8:
					continue
				seen[q] = true
				stack.append(q)
		var sum := Vector2i.ZERO
		for p2 in cells:
			sum += p2
		var cen := Vector2i(roundi(float(sum.x) / float(cells.size())), roundi(float(sum.y) / float(cells.size())))
		if not _nodes.has(cen):
			cen = c
		var idx := _clusters.size()
		for p3 in cells:
			_cl_of[p3] = idx
		_clusters.append({"cells": cells, "n": cells.size(), "cen": cen})



## 资源地按主产出物取名（野外没有城名）
func _res_land_name(main_res: String, rt: int) -> String:
	var lv := rt / 10
	var nm := ""
	match main_res:
		"木":
			nm = "林地"
		"石":
			nm = "石矿"
		"铁":
			nm = "铁矿"
		_:
			nm = "农田"
	return "%s%d级" % [nm, lv]


func _garrison(t: int, lv: int) -> int:
	match t:
		6:
			return lv * 400 + 5200
		7:
			return lv * 260 + 1500
		8:
			return lv * 300 + 2600
		_:
			return lv * 220


## 主城：1 号州里离州中心最近的一座城
func _pick_capital() -> void:
	var sum := Vector2.ZERO
	var cnt := 0
	for c in _nodes:
		var n: Dictionary = _nodes[c]
		if int(n["reg"]) != 1:
			continue
		sum += Vector2(c)
		cnt += 1
	var mid := sum / maxf(1.0, float(cnt))
	var best := 1e12
	for c in _nodes:
		var n2: Dictionary = _nodes[c]
		if int(n2["reg"]) != 1 or int(n2["t"]) != 7:
			continue
		var dd := Vector2(c).distance_squared_to(mid)
		if dd < best:
			best = dd
			_capital = c
	if _capital == Vector2i.ZERO:
		_capital = Vector2i(600, 600)
	if not _nodes.has(_capital):
		_nodes[_capital] = {"wid": 0, "t": 7, "lv": 5, "reg": 1, "nm": "无名城",
			"own": OWNER_ME, "pow": 0, "res": "粮", "rate": 60.0}
	_capital_name = String((_nodes[_capital] as Dictionary)["nm"])
	if _capital_name.strip_edges().is_empty():
		# world_city.name 对部分城是空的，退到最近的郡城/州城名
		var bn := 1e12
		for jc in _jun:
			var d2 := Vector2(_capital).distance_squared_to(Vector2(jc))
			if d2 < bn:
				bn = d2
				_capital_name = String((_jun[jc] as Dictionary)["nm"])
		if _capital_name.strip_edges().is_empty():
			_capital_name = "王城"
	_nodes[_capital]["own"] = OWNER_ME


## 主城周围归我；敌方州按势力色各占一部分，剩下中立待抢
func _seed_territory() -> void:
	for c in _nodes:
		var n: Dictionary = _nodes[c]
		var reg := int(n["reg"])
		if c == _capital:
			continue
		if reg == 1 and Vector2(c).distance_to(Vector2(_capital)) <= 11.0:
			n["own"] = OWNER_ME
			continue
		if reg == 0:
			continue
		var own := OWNER_NONE
		if reg == 2 or reg == 3 or reg == 4:
			own = OWNER_RED
		elif reg == 5 or reg == 6 or reg == 7:
			own = OWNER_BLUE
		elif reg == 8 or reg == 9 or reg == 10:
			own = OWNER_PURPLE
		if own != OWNER_NONE and _hash(c.x * 7, c.y * 13) % 100 < 55:
			n["own"] = own


func _seed_armies() -> void:
	for spec in [[6400, "第一军团"], [4200, "第二军团"], [2600, "第三军团"]]:
		_armies.append({"pow": int(spec[0]), "max": int(spec[0]), "nm": String(spec[1]), "at": _capital})


func _recount() -> void:
	_rate = {"粮": 0.0, "木": 0.0, "石": 0.0, "铁": 0.0}
	_owned = 0
	for c in _nodes:
		var n: Dictionary = _nodes[c]
		if int(n["own"]) != OWNER_ME:
			continue
		_owned += 1
		var o: Dictionary = n["out"]
		for k in o:
			_rate[String(k)] += float(o[k])
	var pw := 0
	for a in _armies:
		pw += int(a["pow"])
	_power = pw


func _hash(x: int, y: int) -> int:
	return absi((x * 73856093) ^ (y * 19349663)) % 100003


# ------------------------------------------------------------------ 对外接口
func capital() -> Vector2i:
	return _capital


func capital_name() -> String:
	return _capital_name


func region_of(c: Vector2i) -> String:
	var n: Dictionary = _nodes.get(c, {})
	if n.is_empty():
		return "荒野"
	return String(_region_name.get(int(n["reg"]), "未知州"))


## 10 个州：id / 名字 / 表里给的锚点格，供世界地图面板做跳转
func regions() -> Array:
	var out: Array = []
	var ids: Array = _region_name.keys()
	ids.sort()
	for rid in ids:
		var c: Vector2i = _region_anchor.get(int(rid), _capital)
		out.append({
			"id": int(rid),
			"name": String(_region_name[rid]),
			"cell": c,
			"owner": owner_of(c),
		})
	return out


func owner_of(c: Vector2i) -> int:
	var n: Dictionary = _nodes.get(c, {})
	return int(n.get("own", OWNER_NONE))


## 海陆掩码：assets/map/world_land.png（1250×1250 灰度，255=陆 0=海）
## 由 tools/_build_land.py 生成：6215 个有数据的格做种子保底成陆，
## 再与 APK 世界图 jp_0011 的海陆轮廓合成
var _land_img: Image = null


func _load_land() -> void:
	_land_img = _load_mask("res://assets/map/world_land.png")
	_mountain_img = _load_mask("res://assets/map/world_mountain.png")
	_tile_id_img = _load_mask("res://assets/map/world_tile_ids.png")
	_deco_id_img = _load_mask("res://assets/map/world_deco_ids.png")
	_wild_res_img = _load_mask("res://assets/map/world_resource_codes.png")
	if _land_img == null:
		Log.warn("[WorldMap] 海陆掩码未导入，仅显示已登记区块，不推断未知地块归属")
	else:
		Log.info("[WorldMap] 原版地形/地貌/资源掩码已加载 %dx%d" % [_land_img.get_width(), _land_img.get_height()])


func _load_resource_codes() -> void:
	var path := "res://data/map/world_resource_codes.json"
	if not FileAccess.file_exists(path):
		Log.warn("[WorldMap] 真实资源码表缺失，资源地回退到 11 级码")
		return
	var parsed: Variant = JSON.parse_string(FileAccess.get_file_as_string(path))
	if parsed is Dictionary:
		_resource_codes = parsed


func _load_mask(path: String) -> Image:
	if not ResourceLoader.exists(path):
		return null
	var tex := load(path) as Texture2D
	if tex == null:
		return null
	var img := tex.get_image()
	if img != null and img.is_compressed():
		img.decompress()
	return img


func _image_byte(img: Image, c: Vector2i) -> int:
	if img == null or c.x < 1 or c.y < 1 or c.x > WORLD or c.y > WORLD:
		return 0
	# 生成器按 (x-1,y-1) 写像素；这些掩码使用无损压缩，不把编号当颜色混合。
	return int(round(img.get_pixel(c.x - 1, c.y - 1).r * 255.0))


func terrain_id(c: Vector2i) -> int:
	var tid := _image_byte(_tile_id_img, c)
	return tid if tid > 0 else (1 if is_land(c) else 3)


func deco_id(c: Vector2i) -> int:
	return _image_byte(_deco_id_img, c)


func wilderness_resource(c: Vector2i) -> int:
	return _image_byte(_wild_res_img, c)


func is_mountain(c: Vector2i) -> bool:
	var d := deco_id(c)
	return d >= 10 and d < 20


func is_land(c: Vector2i) -> bool:
	if _land_img == null:
		# 没有可靠海陆数据时，不把整个世界绘成陆地。
		return _nodes.has(c) or _jun.has(c)
	if c.x < 1 or c.y < 1 or c.x > WORLD or c.y > WORLD:
		return false
	return _land_img.get_pixel(c.x - 1, c.y - 1).r > 0.5


func water_at(c: Vector2i) -> bool:
	return not is_land(c)


func info_of(c: Vector2i) -> Dictionary:
	var n: Dictionary = _nodes.get(c, {})
	if not is_land(c):
		return {
			"cell": c, "name": "海域", "kind": "水域", "level": 0, "region": "海域",
			"owner": OWNER_NONE, "owner_name": "—", "state": "不可占领",
			"force": 0, "durability": 0, "yield": {"粮": 0, "木": 0, "石": 0, "铁": 0},
			"desc": "水域，无法驻军或开采。", "is_node": false, "occupiable": false,
		}
	if is_mountain(c):
		return {
			"cell": c, "name": "山体", "kind": "特殊地形", "level": 0, "region": region_of(c),
			"owner": OWNER_NONE, "owner_name": "—", "state": "不可占领",
			"force": 0, "durability": 0, "yield": {"粮": 0, "木": 0, "石": 0, "铁": 0},
			"desc": "原版 DecoData 标记的山体，不能出征占领。", "is_node": false, "occupiable": false,
		}
	if n.is_empty():
		var wild_rt := wilderness_resource(c)
		if wild_rt > 0:
			var wild_out: Dictionary = _res_out.get(wild_rt, {})
			var wild_y := {"粮": 0, "木": 0, "石": 0, "铁": 0}
			for rid in wild_out:
				var res_name := String(RES_IDS.get(int(rid), ""))
				if not res_name.is_empty():
					wild_y[res_name] = int(wild_out[rid])
			var main_res := "粮"
			var best_rate := -1
			for rid in wild_out:
				if int(wild_out[rid]) > best_rate:
					best_rate = int(wild_out[rid])
					main_res = String(RES_IDS.get(int(rid), "粮"))
			var wild_wid := c.x * 10000 + c.y
			var wild_fi: Dictionary = _field_info.get(wild_wid, {})
			return {
				"cell": c, "wid": wild_wid, "name": _res_land_name(main_res, wild_rt),
				"kind": "野外资源地", "level": wild_rt / 10, "res_type": wild_rt,
				"region": region_of(c), "owner": OWNER_NONE, "owner_uid": 0,
				"owner_name": "中立守军", "state": "可攻打",
				"force": int(wild_fi.get("garrison_cur", 0)),
				"force_max": int(wild_fi.get("garrison_max", 0)),
				"durability": int(wild_fi.get("dur_cur", 0)),
				"durability_max": int(wild_fi.get("dur_max", 0)),
				"yield": wild_y, "is_node": true, "occupiable": true,
				"is_npc_city": false, "server_row": {},
			}
		return {
			"cell": c, "name": "荒野", "kind": "普通地形", "level": 0, "region": region_of(c),
			"owner": OWNER_NONE, "owner_name": "—", "state": "无可占领资源",
			"force": 0, "durability": 0, "yield": {"粮": 0, "木": 0, "石": 0, "铁": 0},
			"is_node": false, "occupiable": false,
		}
	var own := int(n["own"])
	var y := {"粮": 0, "木": 0, "石": 0, "铁": 0}
	var o2: Dictionary = n.get("out", {})
	for k in o2:
		y[String(k)] = int(round(float(o2[k])))
	var t := int(n["static_t"])
	var uid := int(n.get("userid", 0))
	var my_uid := int(GameState.user.get(33, GameState.user.get("userId", 0)))
	var owner_name := String(n.get("owner_name", ""))
	if uid > 0:
		owner_name = "我的领地" if uid == my_uid else (owner_name if not owner_name.is_empty() else "玩家 %d" % uid)
	else:
		owner_name = "无归属"
	var is_npc_city := t == 8
	var guild_id := int(GameState.user.get(18, GameState.user.get("guildId", 0)))
	var city_owner := int(n.get("union_id", 0))
	var can_attack_city := is_npc_city and guild_id > 0 and city_owner != guild_id
	var fi: Dictionary = _field_info.get(int(n["wid"]), {})
	var dur_cur := int(fi.get("dur_cur", n.get("dur_cur", 0)))
	var dur_max := int(fi.get("dur_max", n.get("dur_max", 0)))
	var force := int(fi.get("garrison_cur", n.get("pow", 0)))
	return {
		"cell": c,
		"wid": int(n["wid"]),
		"name": String(n["nm"]),
		"kind": "资源地" if t == 9 else String(TYPE_NAME.get(t, "城池")),
		"level": int(n["lv"]),
		"res_type": int(n.get("rt", 0)),
		"region": region_of(c),
		"owner": own,
		"owner_uid": uid,
		"owner_name": owner_name if not is_npc_city else ("公会 %d" % city_owner if city_owner > 0 else "NPC 守军"),
		"guild_id": city_owner,
		"state": ("己方公会城池" if city_owner == guild_id and city_owner > 0 else ("可攻城" if can_attack_city else "NPC 城池（需加入公会）")) if is_npc_city else ("己方领地" if own == OWNER_ME else ("其他玩家领地" if uid > 0 else "可攻打")),
		"force": force,
		"force_max": int(fi.get("garrison_max", 0)),
		"durability": dur_cur,
		"durability_max": dur_max,
		"yield": y,
		"is_node": true,
		"occupiable": (t == 9 and (uid == 0 or uid != my_uid)) or can_attack_city,
		"is_npc_city": is_npc_city,
		"server_row": n.get("server_row", {}),
	}


func state() -> Dictionary:
	return {
		"stock": _stock.duplicate(),
		"rate": _rate.duplicate(),
		"owned": _owned,
		"total": _nodes.size(),
		"power": _power,
		"armies": _armies.duplicate(),
	}


func armies() -> Array:
	return _armies


## 从某格出发，最近的可攻击目标（中立或敌方）
func nearest_target(from: Vector2i) -> Vector2i:
	var best := Vector2i(-1, -1)
	var bd := 1e18
	for c in _nodes:
		var n: Dictionary = _nodes[c]
		if int(n["own"]) == OWNER_ME:
			continue
		var d := Vector2(c).distance_squared_to(Vector2(from))
		if d < bd:
			bd = d
			best = c
	return best


## 还有部队在行军吗
func busy() -> bool:
	return not _marches.is_empty()


## 出征。返回空串=已出发，否则是拒绝原因
func attack(cell: Vector2i) -> String:
	var n: Dictionary = _nodes.get(cell, {})
	if n.is_empty():
		var wild := info_of(cell)
		if not bool(wild.get("occupiable", false)):
			return "这块地不能打"
	elif int(n["t"]) in [6, 7] or is_mountain(cell) or not is_land(cell):
		return "城墙、码头和特殊地形不能出征"
	if not n.is_empty() and int(n["own"]) == OWNER_ME:
		return "已经是你的地"
	for m in _marches:
		if m["to"] == cell:
			return "已经在打了"
	var a = _best_army()
	if a == null:
		return "没有可用的部队"
	var dist := float(Vector2(a["at"]).distance_to(Vector2(cell)))
	_marches.append({"army": a, "from": a["at"], "to": cell, "t": 0.0,
		"dur": clampf(dist * 0.12, 0.5, 6.0)})
	queue_redraw()
	return ""


func _best_army() -> Variant:
	if network_live:
		var team := GameState.available_team()
		if team <= 0:
			return null
		return {"army_id": int(GameState.user.get(5, 0)) * 10 + team,
			"team": team, "at": _wid_cell(int(GameState.user.get(5, 0)))}
	var best = null
	var bp := -1
	for a in _armies:
		var busy := false
		for m in _marches:
			if m["army"] == a:
				busy = true
				break
		if busy:
			continue
		if int(a["pow"]) > bp:
			bp = int(a["pow"])
			best = a
	return best


func _wid_cell(wid: int) -> Vector2i:
	return Vector2i(wid / 10000, wid % 10000) if wid > 0 else _capital


# ------------------------------------------------------------------ 联网状态
func bind_live_state() -> void:
	network_live = true
	mock_ownership = false
	_armies.clear()
	_marches.clear()
	if not GameState.table_rows_changed.is_connected(_on_table_rows_changed):
		GameState.table_rows_changed.connect(_on_table_rows_changed)
	if not GameState.armies_changed.is_connected(_on_armies_changed):
		GameState.armies_changed.connect(_on_armies_changed)
	if not Session.world_view_reply.is_connected(apply_world_view):
		Session.world_view_reply.connect(apply_world_view)
	_on_armies_changed()
	for row in GameState.tables.get("Tb_world_city", {}).values():
		_apply_live_row(row)
	request_view(camera_cell() if camera_cell().x > 0 else _capital)


func unbind_live_state() -> void:
	if GameState.table_rows_changed.is_connected(_on_table_rows_changed):
		GameState.table_rows_changed.disconnect(_on_table_rows_changed)
	if GameState.armies_changed.is_connected(_on_armies_changed):
		GameState.armies_changed.disconnect(_on_armies_changed)
	if Session.world_view_reply.is_connected(apply_world_view):
		Session.world_view_reply.disconnect(apply_world_view)
	network_live = false


func _on_table_rows_changed(table_name: String) -> void:
	if table_name != "Tb_world_city":
		return
	var active_wids: Dictionary = {}
	for row in GameState.tables.get("Tb_world_city", {}).values():
		var wid := int(row.get("wid", 0))
		if wid > 0:
			active_wids[wid] = true
		_apply_live_row(row)
	for wid in _live_rows.keys():
		if not active_wids.has(int(wid)):
			var c := _wid_cell(int(wid))
			var n: Dictionary = _nodes.get(c, {})
			if not n.is_empty():
				n["server_row"] = {}
				n["userid"] = 0
				n["union_id"] = 0
				n["own"] = OWNER_NONE
			_live_rows.erase(wid)
	_recount()
	queue_redraw()
	if selected.x >= 0:
		tile_info_changed.emit(selected)


func _apply_live_row(row: Dictionary) -> void:
	var wid := int(row.get("wid", 0))
	if wid <= 0:
		return
	var c := _wid_cell(wid)
	var n: Dictionary = _nodes.get(c, {})
	if n.is_empty():
		return
	n["server_row"] = row
	n["userid"] = int(row.get("userid", 0))
	n["union_id"] = int(row.get("union_id", 0))
	n["owner_name"] = str(row.get("name", ""))
	n["dur_cur"] = int(row.get("durability_cur", 0))
	n["dur_max"] = int(row.get("durability_max", 0))
	var my_uid := int(GameState.user.get(33, GameState.user.get("userId", 0)))
	if n["userid"] > 0 and n["userid"] == my_uid:
		n["own"] = OWNER_ME
	elif n["union_id"] > 0 and n["union_id"] == int(GameState.user.get(18, GameState.user.get("guildId", 0))):
		n["own"] = OWNER_BLUE
	elif n["userid"] > 0 or n["union_id"] > 0:
		n["own"] = OWNER_RED
	else:
		n["own"] = OWNER_NONE
	_live_rows[wid] = row


func _on_armies_changed() -> void:
	if not network_live:
		return
	_armies.clear()
	_marches.clear()
	var current_states: Dictionary = {}
	for a in GameState.army_rows():
		var state := int(a["state"])
		current_states[int(a["army_id"])] = state
		var uids: Array = a["hero_uids"]
		var soldiers := 0
		for uid in uids:
			if int(uid) > 0:
				soldiers += int(GameState.heroes.get(int(uid), {}).get(17, 0))
		var from: Vector2i = a["from"]
		if from.x <= 0:
			from = _wid_cell(int(GameState.user.get(5, 0)))
		var display: Dictionary = {
			"army_id": int(a["army_id"]), "pow": soldiers, "max": soldiers,
			"nm": "队伍 %d" % (int(a["army_id"]) % 10), "at": from,
		}
		_armies.append(display)
		if state == 1 or state == 4:
			var to: Vector2i = a["to"]
			if to.x <= 0:
				to = _capital
			_marches.append({
				"army": display, "army_id": int(a["army_id"]),
				"from": from, "to": to, "state": state,
				"t": 0.0, "dur": maxf(1.0, float(int(a["end"]) - int(a["begin"]))),
				"progress": float(a["progress"]), "remain": int(a["remain"]),
			})
		var previous := int(_last_army_states.get(int(a["army_id"]), -1))
		if previous == 1 and state == 4:
			assault_done.emit(true, "队伍 %d 已完成交战并返程；正在读取真实战报与归属" % (int(a["army_id"]) % 10))
			BattleReports.request_list()
			request_view(camera_cell())
		elif previous == 4 and state == 0:
			assault_done.emit(true, "队伍 %d 已返程归位" % (int(a["army_id"]) % 10))
	_last_army_states = current_states
	_recount()
	queue_redraw()


## 2008 data[2] 是 11 字段一条的扁平数组，不是行数组。
func apply_world_view(data: Variant) -> void:
	if not network_live or not data is Array or data.size() < 5:
		return
	# data[3] 是 [x,y,facade,...] 三元组，原版用于 changeIndexWithServer。
	var building_data: Variant = data[3] if data.size() > 3 else []
	if building_data is Array:
		var bi := 0
		while bi + 2 < building_data.size():
			var bx := int(building_data[bi])
			var by := int(building_data[bi + 1])
			var bc := Vector2i(bx, by)
			_facades[bc] = str(building_data[bi + 2])
			var bn: Dictionary = _nodes.get(bc, {})
			if not bn.is_empty():
				bn["facade"] = _facades[bc]
			bi += 3
	var fields: Variant = data[2]
	if fields is Array:
		var i := 0
		while i + 10 < fields.size():
			var x := int(fields[i])
			var y := int(fields[i + 1])
			var city_type := int(fields[i + 2])
			var uid := int(fields[i + 3])
			var wid := x * 10000 + y
			var c := Vector2i(x, y)
			var n: Dictionary = _nodes.get(c, {})
			if not n.is_empty() and wid > 0:
				n["userid"] = uid
				n["owner_name"] = str(fields[i + 4])
				n["view_city_type"] = city_type
				n["protect_end_time"] = int(fields[i + 6])
				_update_owner_color(n, uid, 0)
			i += 11
	var armies: Variant = data[4]
	_external_marches.clear()
	var my_uid := int(GameState.user.get(33, GameState.user.get("userId", 0)))
	if armies is Array:
		for row in armies:
			if not row is Array or row.size() < 12 or int(row[2]) == my_uid:
				continue
			var from_wid := int(row[5])
			var to_wid := int(row[6])
			var from := _wid_cell(from_wid)
			var to := _wid_cell(to_wid)
			var state := int(row[1])
			if state == 4:
				var swap := from
				from = to
				to = swap
			var begin := int(row[7])
			var end := int(row[8])
			var now := int(Time.get_unix_time_from_system())
			_external_marches.append({
				"army_id": int(row[0]), "state": state, "user": str(row[3]),
				"union": str(row[4]), "from": from, "to": to,
				"progress": clampf(float(now - begin) / maxf(1.0, float(end - begin)), 0.0, 1.0),
				"remain": maxi(0, end - now),
			})
	queue_redraw()


func _update_owner_color(n: Dictionary, uid: int, union_id: int) -> void:
	var my_uid := int(GameState.user.get(33, GameState.user.get("userId", 0)))
	if uid > 0 and uid == my_uid:
		n["own"] = OWNER_ME
	elif union_id > 0 and union_id == int(GameState.user.get(18, GameState.user.get("guildId", 0))):
		n["own"] = OWNER_BLUE
	elif uid > 0 or union_id > 0:
		n["own"] = OWNER_RED
	else:
		n["own"] = OWNER_NONE


func request_view(center: Vector2i) -> void:
	if not network_live or not Net.connected or Session.state != Session.State.IN_GAME:
		return
	var x0 := maxi(1, center.x - 20)
	var x1 := mini(WORLD, center.x + 20)
	var y0 := maxi(1, center.y - 20)
	var y1 := mini(WORLD, center.y + 20)
	if x1 <= x0:
		x1 = mini(WORLD, x0 + 1)
	if y1 <= y0:
		y1 = mini(WORLD, y0 + 1)
	Net.send_json(5, [x0, x1, y0, y1])


func request_field_info(cell: Vector2i) -> void:
	if not network_live or not Net.connected:
		return
	if _nodes.has(cell) or wilderness_resource(cell) > 0:
		Net.send_json(21, [cell.x, cell.y])


func apply_field_info(cell: Vector2i, data: Variant) -> void:
	if not data is Array or data.size() < 12:
		return
	var n: Dictionary = _nodes.get(cell, {})
	var wid := cell.x * 10000 + cell.y
	_field_info[wid] = {
		"owner_name": str(data[1]), "union_name": str(data[2]),
		"dur_cur": int(data[4]), "dur_max": int(data[5]),
		"garrison_cur": int(data[10]), "garrison_max": int(data[11]),
	}
	if not n.is_empty() and not str(data[1]).is_empty():
		n["owner_name"] = str(data[1])
	tile_info_changed.emit(cell)
	queue_redraw()


## 联网出征只发协议；不预先修改归属或军队位置。
func request_attack(cell: Vector2i) -> String:
	if not network_live:
		return attack(cell)
	var info := info_of(cell)
	if not bool(info.get("is_node", false)):
		return "该坐标没有可出征的地块"
	if not bool(info.get("occupiable", false)):
		if bool(info.get("is_npc_city", false)) and int(info.get("guild_id", 0)) <= 0:
			return "攻打 NPC 城池需要先加入公会"
		return "当前目标不可出征；己方领地、特殊地形和城墙码头不能攻打"
	var team := GameState.available_team()
	if team <= 0:
		return "没有空闲队伍；请等待行军返程或先编组英雄"
	var city_wid := int(GameState.user.get(5, 0))
	var army_id := city_wid * 10 + team
	var err := Net.send_json(6, [int(info["wid"]), army_id])
	if err != OK:
		return "出征请求发送失败：%d" % err
	selected = cell
	queue_redraw()
	return ""


func army_status_text() -> String:
	if not network_live:
		return "本地预览"
	var rows := GameState.army_rows()
	if rows.is_empty():
		return "暂无军队数据"
	var parts: PackedStringArray = []
	for a in rows:
		var state_name := "待命"
		if int(a["state"]) == 1:
			state_name = "出征"
		elif int(a["state"]) == 4:
			state_name = "返程"
		parts.append("队伍%d %s" % [int(a["army_id"]) % 10, state_name + ((" %ds" % int(a["remain"])) if a["remain"] > 0 else "")])
	return " · ".join(parts)


# ------------------------------------------------------------------ 帧循环
func _process(delta: float) -> void:
	if size != _last_size:
		_cam += (size - _last_size) * 0.5
		_last_size = size
	_pulse += delta

	if not network_live:
		for k in _stock.keys():
			_stock[k] = float(_stock[k]) + float(_rate[k]) * delta
		var done := []
		for m in _marches:
			m["t"] = float(m["t"]) + delta
			if float(m["t"]) >= float(m["dur"]):
				done.append(m)
		for m in done:
			_marches.erase(m)
			_resolve(m)
	else:
		_view_timer -= delta
		var center := camera_cell()
		if _view_timer <= 0.0 and center != _last_view_cell and center.x > 0 and center.y > 0:
			_last_view_cell = center
			_view_timer = 1.0
			request_view(center)

	_redraw_acc += delta
	if _redraw_acc >= 0.05:
		_redraw_acc = 0.0
		queue_redraw()

	if _want_fps:
		_fps_acc += delta
		if _fps_acc >= 2.0:
			_fps_acc = 0.0
			print("[WorldMap] fps=", Engine.get_frames_per_second(), " cam=", _cell_at(size * 0.5),
				" owned=", _owned, " power=", _power)


func _resolve(m: Dictionary) -> void:
	var a: Dictionary = m["army"]
	var cell: Vector2i = m["to"]
	a["at"] = cell
	var n: Dictionary = _nodes.get(cell, {})
	if n.is_empty():
		return
	var mine := int(a["pow"])
	var theirs := int(n["pow"])
	if mine >= theirs:
		n["own"] = OWNER_ME
		var lost := int(float(theirs) * 0.28)
		a["pow"] = maxi(120, mine - lost)
		_recount()
		assault_done.emit(true, "占领「%s」%s Lv.%d，损兵 %d" % [String(n["nm"]), String(TYPE_NAME[int(n["t"])]), int(n["lv"]), lost])
	else:
		var lost2 := int(float(mine) * 0.55)
		a["pow"] = maxi(120, mine - lost2)
		_recount()
		assault_done.emit(false, "「%s」守军 %d，进攻失败，损兵 %d" % [String(n["nm"]), theirs, lost2])
	queue_redraw()


# ------------------------------------------------------------------ 绘制
func _draw() -> void:
	draw_rect(Rect2(Vector2.ZERO, size), _bg)
	if size.x < 4.0 or size.y < 4.0:
		return
	var hw := TW * 0.5 * zoom
	var hh := TH * 0.5 * zoom
	var dw := TW * zoom
	var dh := TH * zoom
	var b := _visible_bounds()
	var sand := _t("terrain_base_tile_ids/1")
	var sea := _t("terrain_base_tile_ids/3")

	# 1) BaseTile：terrain_all 经 TerrainConfig.returnTerrain 映射后的真实编号。
	#    世界范围外补 3 号水砖；不再根据四邻哈希伪造海岸。
	for y in range(b.position.y, b.position.y + b.size.y):
		for x in range(b.position.x, b.position.x + b.size.x):
			var sx := float(x - y) * hw + _cam.x
			var sy := float(x + y) * hh + _cam.y
			if sx < -dw or sx > size.x + dw or sy < -dh or sy > size.y + dh * 2.0:
				continue
			var ctile := Vector2i(x, y)
			var inside := x >= 1 and y >= 1 and x <= WORLD and y <= WORLD
			var tid := terrain_id(ctile) if inside else 3
			var tile := _t("terrain_base_tile_ids/%d" % tid)
			if tile == null and tid != 1:
				tile = _t("terrain_base_tile_ids/1")
			if tile != null:
				draw_texture_rect(tile, Rect2(sx - hw - 0.8, sy - 0.8, dw + 1.6, dh + 1.6), false,
					Color.WHITE)

	# 2) 归属/选择色环只用于动态状态；NPC 城不铺虚构的彩色石地。
	for c in _nodes.keys():
		if c.x < b.position.x or c.x > b.position.x + b.size.x \
			or c.y < b.position.y or c.y > b.position.y + b.size.y:
			continue
		var n: Dictionary = _nodes[c]
		var own := int(n["own"])
		if own == OWNER_NONE and int(n["t"]) != 9:
			continue
		var al := 0.22
		if own == OWNER_ME:
			al = 0.72
		elif own != OWNER_NONE:
			al = 0.58
		var key := String(GLOW.get(own, GLOW_NEUTRAL)) if own != OWNER_NONE else GLOW_NEUTRAL
		var g := _t(key)
		if g != null:
			var gp := _ground_pos(Vector2(c), 0.0, 0.0)
			draw_texture_rect(g, Rect2(gp.x - hw, gp.y, dw, dh), false, Color(1, 1, 1, al))

	# 3) Deco → Res → CityPart/Wall → OtherCityPart → Residence。
	# 所有条目带精确世界坐标、层级和独立锚点，排序不再把大型建筑强行塞进单格。
	var items: Array = []
	for y in range(b.position.y, b.position.y + b.size.y):
		for x in range(b.position.x, b.position.x + b.size.x):
			var c2 := Vector2i(x, y)
			var node_here: Dictionary = _nodes.get(c2, {})
			if not is_land(c2) and (node_here.is_empty() or int(node_here["t"]) != 6):
				continue
			var dcode := deco_id(c2)
			if dcode == 1:
				# addHill：x%3==0 → hill_5，x%3==1 → hill_1，其余 hill_2。
				var hill_name := "hill_2"
				if x % 3 == 0:
					hill_name = "hill_5"
				elif x % 3 == 1:
					hill_name = "hill_1"
				items.append(_map_item("terrain_hill/" + hill_name, Vector2(c2), 0.5, 0, Vector2(0.5, 0.0)))
			elif dcode >= 10 and dcode < 20:
				var mountain_name := "mountain1"
				if dcode == 12:
					mountain_name = "mountain5" if x % 2 == 0 else "mountain2"
				elif dcode == 13:
					mountain_name = "mountain3" if x % 2 == 0 else "mountain4"
				items.append(_map_item("terrain_deco/" + mountain_name, Vector2(c2), 0.5, 0, Vector2(0.5, 0.0)))
			var n2: Dictionary = node_here
			if n2.is_empty():
				var rt := wilderness_resource(c2)
				if rt > 0:
					items.append(_map_item("terrain_ground_colors/res_%d" % rt, Vector2(c2), 0.5, 1,
						Vector2(0.5, 0.0), true, rt))
					items[-1]["screen_offset"] = Vector2(TW * 0.5, 0.0)
				continue
			var t2 := int(n2["t"])
			if t2 == 9:
				# addBuilding 对 npc_stronghold 强制使用 part_130，并跳过 addSmallPart 补墙。
				items.append(_building_item(130, Vector2(c2), 0, 0))
			elif t2 == 8 or t2 == 6:
				_add_facade_items(c2, String(_facades.get(c2, n2.get("facade", ""))), items)

	# 3b) 7 是 NPC 城墙附属格，不是独立主楼；只沿外轮廓放墙，主城 facade 已在 8 的中心绘制。
	for c3 in _nodes.keys():
		if int(_nodes[c3]["t"]) != 7:
			continue
		if c3.x < b.position.x - 5 or c3.x > b.position.x + b.size.x + 5 \
			or c3.y < b.position.y - 5 or c3.y > b.position.y + b.size.y + 5:
			continue
		_add_npc_wall(c3, items)

	for c4 in _jun.keys():
		if c4.x < b.position.x - 2 or c4.x > b.position.x + b.size.x + 2 \
			or c4.y < b.position.y - 2 or c4.y > b.position.y + b.size.y + 2:
			continue
		items.append(_building_item(120, Vector2(c4), 0, 0))
		items.append(_map_item("terrain_flags/flag_1", Vector2(c4 + Vector2i(1, 0)), 1.0, 8, Vector2(0.5, 0.0)))
	items.sort_custom(func(p, q):
		var a: Vector2 = p["world"]
		var c: Vector2 = q["world"]
		var da := (a.x + a.y) * 16.0 + float(p["z"])
		var db := (c.x + c.y) * 16.0 + float(q["z"])
		if is_equal_approx(da, db):
			return int(p["z"]) < int(q["z"])
		return da < db)
	for it in items:
		_draw_map_item(it)

	# 4) 其他玩家在当前视野中的行军（2008 data[4]），只展示，不可选为己方队伍。
	for m in _external_marches:
		if m["from"].x <= 0 or m["to"].x <= 0:
			continue
		_draw_route(m["from"], m["to"])
		var pos := Vector2(m["from"]).lerp(Vector2(m["to"]), float(m["progress"]))
		var cc := Vector2i(roundi(pos.x), roundi(pos.y))
		_draw_sprite("terrain_army_defend/defend_blue", cc, 0.72, 0.85, pos)
		_draw_power_tag(pos, "%s %ds" % [str(m["user"]), int(m["remain"])])
	# 自己的部队。联网时位置/方向/时间全部来自 AttrArmy。
	for a in _armies:
		var pos := Vector2(a["at"])
		for m in _marches:
			if m["army"] == a:
				var k := float(m["progress"]) if network_live else clampf(float(m["t"]) / float(m["dur"]), 0.0, 1.0)
				pos = Vector2(m["from"]).lerp(Vector2(m["to"]), k)
				_draw_route(m["from"], m["to"])
		var cc := Vector2i(roundi(pos.x), roundi(pos.y))
		_draw_sprite("terrain_army_select/army_sel_green", cc, 0.8, 1.0, pos)
		_draw_sprite("terrain_army_select/down_3", cc, 1.0, 0.9, pos)
		var label := str(int(a["pow"]))
		if network_live:
			for m in _marches:
				if m["army"] == a:
					label = ("去程 " if int(m["state"]) == 1 else "返程 ") + "%ds" % int(m["remain"])
		_draw_power_tag(pos, label)

	# 5) 选中 / 悬停
	if hovered.x >= 0 and hovered != selected and _nodes.has(hovered):
		_draw_sprite("ui_main_land_select/selectground", hovered, 0.14, 1.0)
	if selected.x >= 0:
		var sel_key := "ui_main_land_select/selectground"
		if owner_of(selected) != OWNER_ME:
			sel_key = "ui_main_land_select/selectground_marchable"
		_draw_sprite(sel_key, selected, 0.20 + 0.08 * absf(sin(_pulse * 2.4)), 1.0)
		var poly := _cell_poly(selected)
		poly.append(poly[0])
		draw_polyline(poly, Color(1, 0.82, 0.24, 0.95), 2.5, true)
		draw_polyline(poly, Color(1, 0.82, 0.24, 0.25), 7.0, true)

	# 6) 城名/资源点名（放大后才画，免得糊成一团）
	if zoom >= 0.55:
		var font := get_theme_default_font()
		for cname in _nodes.keys():
			var n4: Dictionary = _nodes[cname]
			var nt := int(n4["t"])
			if nt == 7:
				continue
			if nt == 9 and zoom < 0.8:
				continue
			if cname.x < b.position.x - 2 or cname.x > b.position.x + b.size.x + 2 \
				or cname.y < b.position.y - 2 or cname.y > b.position.y + b.size.y + 2:
				continue
			var sx4 := float(cname.x - cname.y) * hw + _cam.x
			var sy4 := float(cname.x + cname.y) * hh + _cam.y
			var big := nt == 8 and int(n4["lv"]) >= 7
			draw_string(font, Vector2(sx4 - 60, sy4 - (44.0 if big else 30.0)), String(n4["nm"]),
				HORIZONTAL_ALIGNMENT_CENTER, 120, 13 if big else 11,
				Color(1, 0.86, 0.4, 0.92) if nt != 9 else Color(0.92, 0.88, 0.72, 0.82))
		for jc2 in _jun.keys():
			var jj: Vector2i = jc2
			if jj.x < b.position.x or jj.x > b.position.x + b.size.x \
				or jj.y < b.position.y or jj.y > b.position.y + b.size.y:
				continue
			var jx := float(jj.x - jj.y) * hw + _cam.x
			var jy := float(jj.x + jj.y) * hh + _cam.y
			draw_string(font, Vector2(jx - 70, jy + 46), String((_jun[jj] as Dictionary)["nm"]),
				HORIZONTAL_ALIGNMENT_CENTER, 140, 12, Color(0.92, 0.86, 0.7, 0.9))

func _map_item(key: String, world: Vector2, sc: float, z: int, anchor: Vector2,
		resource_top := false, res_code := 0) -> Dictionary:
	return {"key": key, "world": world, "scale": sc, "z": z, "anchor": anchor,
		"resource_top": resource_top, "res_code": res_code}


func _building_item(part: int, center: Vector2, row: int, col: int) -> Dictionary:
	var drow := row - BUILDING_CENTER
	var dcol := col - BUILDING_CENTER
	# addBuilding 的屏幕偏移为 X=50*(dr+dc)、Y=25*(dc-dr)。
	# 代入本项目的 X=100*(wx-wy)、Y=50*(wx+wy)，得到 wx=dc/2、wy=-dr/2。
	var world := center + Vector2(float(dcol) * 0.5, -float(drow) * 0.5)
	var atlas := "terrain_city_part"
	if part == 56 or part == 57 or (part >= 119 and part <= 130):
		atlas = "terrain_city_part"  # 导入器将 OtherCityPart 合并到同一逻辑目录
	elif WALL_HIDE_PARTS.has(part):
		atlas = "terrain_city_part2"
	var anchor := Vector2(0.5, 1.0 / 3.0)
	if MAIN_BUILDING_PARTS.has(part):
		anchor = Vector2(0.5, 0.45)
	elif WALL_HIDE_PARTS.has(part):
		anchor = Vector2(0.5, 0.0)
	return _map_item("%s/part_%d" % [atlas, part], world, BUILDING_SCALE,
		5 if not WALL_HIDE_PARTS.has(part) else 4, anchor)


## 复刻 BuildComponentType.init 的 changeTable：服务器字符序列 -> 9×9 行列。
static func _facade_grid(facade: String) -> Array:
	var grid: Array = []
	grid.resize(81)
	for i in range(81):
		grid[i] = "~"
	if facade.is_empty():
		return grid
	grid[40] = facade.substr(0, 1) if facade.length() > 0 else "~"
	var order: Array[int] = []
	var n := 1
	while n <= 4:
		var top := BUILDING_CENTER - n
		var bottom := BUILDING_CENTER + n
		for col in range(top, bottom + 1):
			order.append(top * 9 + col)
		for row in range(top + 1, bottom + 1):
			order.append(row * 9 + bottom)
		for col in range(bottom - 1, top - 1, -1):
			order.append(bottom * 9 + col)
		for row in range(bottom - 1, top, -1):
			order.append(row * 9 + top)
		n += 1
	for i in range(mini(order.size(), maxi(0, facade.length() - 2))):
		var ch := facade.substr(i + 2, 1)
		grid[order[i]] = "~" if ch == "}" else ch
	return grid


func _add_facade_items(center: Vector2i, facade: String, items: Array) -> void:
	if facade.is_empty():
		return
	var grid := _facade_grid(facade)
	var wall_char := facade.substr(1, 1) if facade.length() > 1 else "~"
	for row in range(9):
		for col in range(9):
			var ch := String(grid[row * 9 + col])
			if ch == "~" or ch.is_empty():
				continue
			# 码头 facade 的 A/B/C/D 是岸边连接点，CityPart 中对应 1×1 空帧。
			var code := ch.unicode_at(0)
			if code == 0 or (code >= 64 and code <= 68):
				continue
			items.append(_building_item(code, Vector2(center), row, col))
	if wall_char != "~" and wall_char != "}":
		_add_facade_wall(center, wall_char, items)


## 主城墙型只决定墙体资源后缀；具体墙段沿 7 格占地轮廓生成。
func _add_facade_wall(center: Vector2i, wall_char: String, items: Array) -> void:
	if wall_char == "2":
		pass  # 玩家石墙
	elif wall_char == "4":
		pass  # 高墙
	elif wall_char == "3":
		pass  # NPC 墙，_add_npc_wall 使用 npc_* 帧
	else:
		return
	# 没有 7 附属格的孤立 8 城也至少显示主城自带的四面墙。
	if not _has_city_neighbor(center):
		for edge in ["up", "right", "down", "left"]:
			items.append(_wall_item(center, edge, "npc_", false))


func _has_city_neighbor(c: Vector2i) -> bool:
	for d in [Vector2i(1, 0), Vector2i(-1, 0), Vector2i(0, 1), Vector2i(0, -1)]:
		var n: Dictionary = _nodes.get(c + d, {})
		if not n.is_empty() and int(n["t"]) == 7:
			return true
	return false


func _add_npc_wall(c: Vector2i, items: Array) -> void:
	# 等距投影中的四条边：+x=down、+y=left、-x=up、-y=right。
	var checks := [
		[Vector2i(1, 0), "down"], [Vector2i(0, 1), "left"],
		[Vector2i(-1, 0), "up"], [Vector2i(0, -1), "right"]]
	for pair in checks:
		var d: Vector2i = pair[0]
		var edge: String = pair[1]
		var q := c + d
		var n: Dictionary = _nodes.get(q, {})
		var adjacent_city := not n.is_empty() and int(n["t"]) in [7, 8]
		if not adjacent_city:
			items.append(_wall_item(c, edge, "npc_", false))


func _wall_item(c: Vector2i, edge: String, prefix: String, door: bool) -> Dictionary:
	var key := "terrain_wall/%s%s" % [prefix, edge + "door" if door else edge]
	# 旧锚点表保留原版实测墙边位置；edge 偏移与旧版贴边规则一致。
	return {"key": key, "world": Vector2(c), "scale": 0.5, "z": 4,
		"anchor": Vector2(-1, -1), "edge": edge}


func _ground_pos(world: Vector2, dx: float, dy: float) -> Vector2:
	var hw := TW * 0.5 * zoom
	var hh := TH * 0.5 * zoom
	var px := world.x + dx
	var py := world.y + dy
	return Vector2((px - py) * hw + _cam.x, (px + py) * hh + _cam.y)


func _draw_map_item(it: Dictionary) -> void:
	var key := String(it["key"])
	var tex := _t(key)
	if tex == null:
		return
	var sc := float(it["scale"]) * zoom
	var w := float(tex.get_width()) * sc
	var h := float(tex.get_height()) * sc
	var world: Vector2 = it["world"]
	var edge := String(it.get("edge", ""))
	var dx := 0.0
	var dy := 0.0
	var pos := _ground_pos(world, dx, dy)
	if not edge.is_empty():
		var hw := TW * 0.5 * zoom
		var hh := TH * 0.5 * zoom
		pos += _edge_off(edge, hw, hh)
		pos.y -= TH * zoom  # 旧锚点以格子底边为基准，_ground_pos 是菱形中心。
	pos += Vector2(it.get("screen_offset", Vector2.ZERO)) * zoom
	var anchor: Vector2 = it["anchor"]
	if anchor.x < 0.0:
		var old: Dictionary = _sprites.get(key, {})
		if not old.is_empty():
			draw_texture_rect(tex, Rect2(pos.x - float(old["ax"]) * sc,
				pos.y + TH * zoom - float(old["ay"]) * sc, w, h), false, Color.WHITE)
		return
	# Cocos 锚点从左下角计算；Godot 从左上角绘制。
	var top := pos.y + TH * zoom * 0.5 - h * anchor.y
	# 建筑的定位点是 getTerrainSpritePos 返回的菱形中心，资源则是格子底边。
	if it.has("resource_top") or key.begins_with("terrain_hill/") or key.begins_with("terrain_deco/"):
		top = pos.y + TH * zoom - h * anchor.y
	var left := pos.x - w * anchor.x
	draw_texture_rect(tex, Rect2(left, top, w, h), false, Color.WHITE)


func _draw_route(from: Vector2i, to: Vector2i) -> void:
	var d := Vector2(to - from)
	var steps := int(clampf(d.length(), 1.0, 40.0))
	for i in range(2, steps, 3):
		var p := Vector2(from) + d * (float(i) / float(steps))
		_draw_sprite("terrain_army_route/March_route_icon_1", Vector2i(roundi(p.x), roundi(p.y)), 0.75, 0.7, p)


func _draw_power_tag(pos: Vector2, text: Variant) -> void:
	var hw := TW * 0.5 * zoom
	var hh := TH * 0.5 * zoom
	var sx := (pos.x - pos.y) * hw + _cam.x
	var sy := (pos.x + pos.y) * hh + _cam.y
	var font := get_theme_default_font()
	var txt := str(text)
	var w := font.get_string_size(txt, HORIZONTAL_ALIGNMENT_LEFT, -1, 11).x
	draw_rect(Rect2(sx - w * 0.5 - 4, sy - hh - 18, w + 8, 15), Color(0, 0, 0, 0.55))
	draw_string(font, Vector2(sx - w * 0.5, sy - hh - 6), txt, HORIZONTAL_ALIGNMENT_LEFT, -1, 11, Color(0.75, 0.95, 0.75))


## 一格菱形的 4 个屏幕顶点（左上、右上、右下、左下）


func _cell_poly(c: Vector2i) -> PackedVector2Array:
	var hw := TW * 0.5 * zoom
	var hh := TH * 0.5 * zoom
	var sx := float(c.x - c.y) * hw + _cam.x
	var sy := float(c.x + c.y) * hh + _cam.y
	return PackedVector2Array([
		Vector2(sx, sy), Vector2(sx + hw, sy + hh),
		Vector2(sx, sy + hh * 2.0), Vector2(sx - hw, sy + hh)])


func _draw_sprite(key: String, c: Vector2i, alpha: float, sc := 1.0, exact := Vector2.INF,
		off := Vector2.ZERO) -> void:
	var s = _sprites.get(key, null)
	if s == null:
		var tex0 := _t(key)
		if tex0 == null:
			return
		# 表里没登记锚点的图：按整幅贴到格子上（底边中点对齐格底）
		s = {"w": tex0.get_width(), "h": tex0.get_height(),
			"ax": tex0.get_width() * 0.5, "ay": tex0.get_height()}
	var tex := _t(key)
	if tex == null:
		return
	var hw := TW * 0.5 * zoom
	var hh := TH * 0.5 * zoom
	var wx := float(c.x) if exact == Vector2.INF else exact.x
	var wy := float(c.y) if exact == Vector2.INF else exact.y
	var sx := (wx - wy) * hw + _cam.x
	var sy := (wx + wy) * hh + _cam.y
	var k := zoom * sc
	var ax := float(s["ax"]) * k
	var ay := float(s["ay"]) * k
	var w := float(s["w"]) * k
	var h := float(s["h"]) * k
	var base_y := sy + TH * zoom
	draw_texture_rect(tex, Rect2(sx - ax + off.x, base_y - ay + off.y, w, h), false, Color(1, 1, 1, alpha))


## 城墙贴边：把墙的底边中点对到格子某条边的中点上
func _edge_off(edge: String, hw: float, hh: float) -> Vector2:
	match edge:
		"down":
			return Vector2(hw * 0.5, -hh * 0.5)
		"left":
			return Vector2(-hw * 0.5, -hh * 0.5)
		"up":
			return Vector2(-hw * 0.5, -hh * 1.5)
		"right":
			return Vector2(hw * 0.5, -hh * 1.5)
	return Vector2.ZERO


# ------------------------------------------------------------------ 相机
func zoom_step(factor: float) -> void:
	_zoom_at(size * 0.5, factor)


func center_on(cell: Vector2i) -> void:
	_center_cell = cell
	_center_on(cell)
	queue_redraw()


## 世界地图面板用：城寨连通块总数
func city_cluster_count() -> int:
	return _clusters.size()


func _center_on(cell: Vector2i) -> void:
	var hw := TW * 0.5 * zoom
	var hh := TH * 0.5 * zoom
	var iso := Vector2(float(cell.x - cell.y) * hw, float(cell.x + cell.y) * hh + hh)
	_cam = size * 0.5 - iso


func camera_cell() -> Vector2i:
	return _cell_at(size * 0.5)


func _visible_bounds() -> Rect2i:
	var corners: Array[Vector2] = [Vector2.ZERO, Vector2(size.x, 0.0), Vector2(0.0, size.y), size]
	var first := _cell_at(corners[0])
	var min_x: int = first.x
	var max_x: int = first.x
	var min_y: int = first.y
	var max_y: int = first.y
	for i in range(1, corners.size()):
		var c: Vector2i = _cell_at(corners[i])
		min_x = mini(min_x, c.x)
		max_x = maxi(max_x, c.x)
		min_y = mini(min_y, c.y)
		max_y = maxi(max_y, c.y)
	min_x = maxi(-4, min_x - 2)
	min_y = maxi(-4, min_y - 2)
	max_x = mini(WORLD + 4, max_x + 2)
	max_y = mini(WORLD + 4, max_y + 2)
	return Rect2i(Vector2i(min_x, min_y), Vector2i(maxi(1, max_x - min_x + 1), maxi(1, max_y - min_y + 1)))


func _cell_at(pos: Vector2) -> Vector2i:
	var d := (pos - _cam) / zoom
	var fx := (d.y / (TH * 0.5) + d.x / (TW * 0.5)) * 0.5
	var fy := (d.y / (TH * 0.5) - d.x / (TW * 0.5)) * 0.5
	return Vector2i(int(floor(fx)), int(floor(fy)))


# ------------------------------------------------------------------ 交互
func _gui_input(event: InputEvent) -> void:
	if event is InputEventMouseButton:
		var mb := event as InputEventMouseButton
		if mb.button_index == MOUSE_BUTTON_WHEEL_UP and mb.pressed:
			_zoom_at(mb.position, 1.12)
			accept_event()
		elif mb.button_index == MOUSE_BUTTON_WHEEL_DOWN and mb.pressed:
			_zoom_at(mb.position, 1.0 / 1.12)
			accept_event()
		elif mb.button_index == MOUSE_BUTTON_LEFT or mb.button_index == MOUSE_BUTTON_RIGHT:
			if mb.pressed:
				_drag = true
				_moved = 0.0
			else:
				_drag = false
				if _moved < 6.0 and mb.button_index == MOUSE_BUTTON_LEFT:
					var c := _cell_at(mb.position)
					selected = c
					tile_picked.emit(c)
					queue_redraw()
	elif event is InputEventMouseMotion:
		var mm := event as InputEventMouseMotion
		if _drag:
			_cam += mm.relative
			_moved += mm.relative.length()
			queue_redraw()
		else:
			var c2 := _cell_at(mm.position)
			if c2 != hovered:
				hovered = c2
				queue_redraw()


func _zoom_at(pos: Vector2, factor: float) -> void:
	var local := (pos - _cam) / zoom
	zoom = clampf(zoom * factor, 0.22, 1.8)
	_cam = pos - local * zoom
	queue_redraw()

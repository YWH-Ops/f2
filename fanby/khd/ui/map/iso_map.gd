extends Control
## 原版世界地图渲染 + 地图操作
##
## 地图数据全部来自 APK 导出的真表，不是程序生成的地形：
##   world_city       6215 个区块。wid = x*10000 + y，坐标 6~1246（世界 1250×1250）
##                    city_type 6=王城(69) 7=城(2232) 8=关隘(228) 9=区块(3686)，param%100 = 等级 1~10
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

const TYPE_NAME := {6: "王城", 7: "城", 8: "关隘", 9: "区块"}
const TYPE_ART := {
	6: "terrain_city_part/part_121",
	7: "terrain_city_part/part_119",
	8: "terrain_city_part/part_130",
}
const TYPE_SCALE := {6: 0.95, 7: 0.62, 8: 0.72}
const TYPE_SCALE_MID := {6: 1.5, 7: 1.45, 8: 1.5}
const TYPE_SCALE_BIG := {6: 2.2, 7: 2.2, 8: 2.2}

## 高等级区块挂一块野地图，低等级只有地面光环
const TIER_ART := {
	"粮": ["terrain_ground_colors/res_24", "terrain_ground_colors/res_34", "terrain_ground_colors/res_44"],
	"石": ["terrain_ground_colors/res_22", "terrain_ground_colors/res_32", "terrain_ground_colors/res_42"],
	"铁": ["terrain_ground_colors/res_23", "terrain_ground_colors/res_33", "terrain_ground_colors/res_43"],
	"木": ["terrain_ground_colors/res_31", "terrain_ground_colors/res_41", "terrain_ground_colors/res_51"],
}
const RES_IDS := {1: "木", 2: "石", 3: "铁", 4: "粮"}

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
var _resource_codes: Dictionary = {}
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
	if _land_img == null:
		Log.warn("[WorldMap] 海陆掩码未导入，仅显示已登记区块，不推断未知地块归属")
	else:
		Log.info("[WorldMap] 海陆/山体掩码已加载 %dx%d" % [_land_img.get_width(), _land_img.get_height()])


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


func is_mountain(c: Vector2i) -> bool:
	if _mountain_img == null or c.x < 0 or c.y < 0 or c.x >= WORLD or c.y >= WORLD:
		return false
	return _mountain_img.get_pixel(c.x, c.y).r > 0.5


func is_land(c: Vector2i) -> bool:
	if _land_img == null:
		# 没有可靠海陆数据时，不把整个世界绘成陆地。
		return _nodes.has(c) or _jun.has(c)
	if c.x < 0 or c.y < 0 or c.x >= WORLD or c.y >= WORLD:
		return false
	return _land_img.get_pixel(c.x, c.y).r > 0.5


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
		return {
			"cell": c, "name": "荒野", "kind": "未登记地块", "level": 0, "region": "荒野",
			"owner": OWNER_NONE, "owner_name": "中立", "state": "不可出征",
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
		return "这块地不能打"
	if int(n["own"]) == OWNER_ME:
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
	var n: Dictionary = _nodes.get(cell, {})
	if n.is_empty():
		return
	Net.send_json(21, [cell.x, cell.y])


func apply_field_info(cell: Vector2i, data: Variant) -> void:
	if not data is Array or data.size() < 12:
		return
	var n: Dictionary = _nodes.get(cell, {})
	if n.is_empty():
		return
	var wid := int(n["wid"])
	_field_info[wid] = {
		"owner_name": str(data[1]), "union_name": str(data[2]),
		"dur_cur": int(data[4]), "dur_max": int(data[5]),
		"garrison_cur": int(data[10]), "garrison_max": int(data[11]),
	}
	if not str(data[1]).is_empty():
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

	# 1) 荒野底砖：APK 的 41 张 terrain_base_tile_ids 混铺（1/2 = 纯沙，20..37 = 沙+干裂/草斑）
	#    世界外是 3 号水砖（海）
	for y in range(b.position.y, b.position.y + b.size.y):
		for x in range(b.position.x, b.position.x + b.size.x):
			var sx := float(x - y) * hw + _cam.x
			var sy := float(x + y) * hh + _cam.y
			if sx < -dw or sx > size.x + dw or sy < -dh or sy > size.y + dh * 2.0:
				continue
			var inside := x >= 0 and y >= 0 and x < WORLD and y < WORLD
			var land := inside and is_land(Vector2i(x, y))
			if not land:
				# 海：孤立/半孤立的水格改用 40..47（沙里的小水坑），大面积才铺 3 号整水砖
				var nb := 0
				if is_land(Vector2i(x, y - 1)):
					nb += 1
				if is_land(Vector2i(x, y + 1)):
					nb += 1
				if is_land(Vector2i(x - 1, y)):
					nb += 1
				if is_land(Vector2i(x + 1, y)):
					nb += 1
				var wtid := 3
				if nb == 4:
					wtid = [40, 42, 44, 46][_hash(x, y) % 4]
				elif nb == 3:
					wtid = [41, 43, 45, 47][_hash(x, y) % 4]
				var wt := _t("terrain_base_tile_ids/%d" % wtid)
				if wt != null:
					draw_texture_rect(wt, Rect2(sx - hw - 0.8, sy - 0.8, dw + 1.6, dh + 1.6), false,
						Color(1, 1, 1, 1))
				continue
			# 陆地：四邻有海就换 APK 的海岸过渡砖，否则铺沙地砖
			var m := 0
			if not is_land(Vector2i(x, y - 1)):
				m |= 1
			if not is_land(Vector2i(x, y + 1)):
				m |= 2
			if not is_land(Vector2i(x - 1, y)):
				m |= 4
			if not is_land(Vector2i(x + 1, y)):
				m |= 8
			var tid: int = int(COAST[m]) if m != 0 else 1
			var lt := _t("terrain_base_tile_ids/%d" % tid)
			if lt != null:
				var mv := 1.0 + float(_hash(x, y) % 7 - 3) * 0.006
				draw_texture_rect(lt, Rect2(sx - hw - 0.8, sy - 0.8, dw + 1.6, dh + 1.6), false,
					Color(mv, mv, mv, 1.0))

	# 2) 区块地面光环（原版的领地表达就是逐格色环）
	for y in range(b.position.y, b.position.y + b.size.y):
		for x in range(b.position.x, b.position.x + b.size.x):
			var c := Vector2i(x, y)
			var n: Dictionary = _nodes.get(c, {})
			if n.is_empty():
				continue
			var sx2 := float(x - y) * hw + _cam.x
			var sy2 := float(x + y) * hh + _cam.y
			var own := int(n["own"])
			var ci: int = int(_cl_of.get(c, -1))
			if ci >= 0 and int((_clusters[ci] as Dictionary)["n"]) > 1:
				continue  # 连片城寨的归属改用城内地面颜色表达
			var al := 0.0
			if own == OWNER_ME:
				al = 0.85
			elif own != OWNER_NONE:
				al = 0.7
			else:
				al = 0.14 + 0.006 * float(int(n["lv"]))
			var key := String(GLOW.get(own, GLOW_NEUTRAL)) if own != OWNER_NONE else GLOW_NEUTRAL
			var g := _t(key)
			if g != null:
				draw_texture_rect(g, Rect2(sx2 - hw, sy2, dw, dh), false, Color(1, 1, 1, al))

	# 3) 立体物件：按 (x+y)*8+z 深度排序
	var items: Array = []
	for y in range(b.position.y, b.position.y + b.size.y):
		for x in range(b.position.x, b.position.x + b.size.x):
			var c2 := Vector2i(x, y)
			var n2: Dictionary = _nodes.get(c2, {})
			if n2.is_empty():
				# 荒野点缀：APK 的沙丘 / 山 / 遗迹 / 农田 / 训练场（纯装饰，不参与玩法）
				if not is_land(c2):
					continue
				var hv := _hash(x * 3 + 7, y * 5 + 11) % 1000
				if hv < 10:
					items.append({"c": c2, "k": "terrain_hill/hill_%d" % [1, 2, 5][_hash(x, y) % 3],
						"s": 0.85 + float(_hash(x * 11, y) % 30) * 0.01, "z": 0})
				elif hv < 38:
					items.append({"c": c2, "k": "terrain_deco/mountain%d" % (1 + _hash(x * 5, y) % 5),
						"s": 0.85 + float(_hash(x, y * 13) % 30) * 0.01, "z": 0})
				elif hv < 56:
					var ruins := ["part_75", "part_76", "part_77", "part_94", "part_95", "part_96",
						"part_122", "part_123", "part_124"]
					items.append({"c": c2, "k": "terrain_deco/" + String(ruins[_hash(x, y) % ruins.size()]),
						"s": 0.8 + float(_hash(x * 7, y * 3) % 25) * 0.01, "z": 0})
				elif hv < 64:
					items.append({"c": c2, "k": "terrain_deco/farming_center", "s": 0.95, "z": 0})
				elif hv < 66:
					items.append({"c": c2, "k": "terrain_deco/training_center", "s": 0.95, "z": 0})
				continue
			var t2 := int(n2["t"])
			if TYPE_ART.has(t2):
				var ci: int = int(_cl_of.get(c2, -1))
				if ci >= 0 and int((_clusters[ci] as Dictionary)["n"]) > 1:
					continue  # 连片的城交给 _city_compound 统一画成一整座
				items.append({"c": c2, "k": String(TYPE_ART[t2]), "s": float(TYPE_SCALE[t2]), "z": 3})
				continue
			var terrain_hash := _hash(c2.x, c2.y)
			if is_mountain(c2) and terrain_hash % 3 == 0:
				var hill: String = ["terrain_hill/hill_1", "terrain_hill/hill_2", "terrain_hill/hill_5"][terrain_hash % 3]
				if ResourceLoader.exists(ATLAS + hill + ".png"):
					items.append({"c": c2, "k": hill, "s": 0.8, "z": 2})
			if t2 == 9:
				# 区块就是一张野地图；资源码决定真实外观，缺图时不猜测替代资源。
				var rt2 := int(n2["rt"])
				if ResourceLoader.exists(ATLAS + "terrain_ground_colors/res_%d.png" % rt2):
					items.append({"c": c2, "k": "terrain_ground_colors/res_%d" % rt2,
						"s": 0.5 if int(n2["lv"]) <= 1 else (0.62 if int(n2["lv"]) <= 3 else 0.78), "z": 1})
	# 3b) 3×3 / 5×5 城寨：城内石地 + 一圈城墙 + 中央城体
	for cl2 in _clusters:
		if int(cl2["n"]) < 5:
			continue
		var cen3: Vector2i = cl2["cen"]
		if cen3.x < b.position.x - 10 or cen3.x > b.position.x + b.size.x + 10 \
			or cen3.y < b.position.y - 10 or cen3.y > b.position.y + b.size.y + 10:
			continue
		var n3: Dictionary = _nodes.get(cen3, {})
		if n3.is_empty():
			continue
		_city_compound(cl2, n3, items)
	for c3 in _jun.keys():
		var jc: Vector2i = c3
		if jc.x < b.position.x - 2 or jc.x > b.position.x + b.size.x + 2 \
			or jc.y < b.position.y - 2 or jc.y > b.position.y + b.size.y + 2:
			continue
		if not _cl_of.has(jc):
			items.append({"c": jc, "k": "terrain_city_part/part_120", "s": 1.12, "z": 3})
		items.append({"c": jc + Vector2i(1, 0), "k": "terrain_flags/flag_1", "s": 1.0, "z": 4})
	items.sort_custom(func(p, q):
		var cp: Vector2i = p["c"]
		var cq: Vector2i = q["c"]
		var d1: int = (cp.x + cp.y) * 8 + int(p["z"])
		var d2: int = (cq.x + cq.y) * 8 + int(q["z"])
		return d1 < d2)
	for it in items:
		var off := Vector2.ZERO
		if it.has("e"):
			off = _edge_off(String(it["e"]), hw, hh)
		_draw_sprite(String(it["k"]), it["c"], 1.0, float(it["s"]), Vector2.INF, off)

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

	# 6) 城名（放大后才画，免得糊成一团）
	if zoom >= 0.55:
		var font := get_theme_default_font()
		for cl2 in _clusters:
			var cen2: Vector2i = cl2["cen"]
			if cen2.x < b.position.x - 2 or cen2.x > b.position.x + b.size.x + 2 \
				or cen2.y < b.position.y - 2 or cen2.y > b.position.y + b.size.y + 2:
				continue
			var n4: Dictionary = _nodes.get(cen2, {})
			if n4.is_empty():
				continue
			var sx4 := float(cen2.x - cen2.y) * hw + _cam.x
			var sy4 := float(cen2.x + cen2.y) * hh + _cam.y
			var big := int(cl2["n"]) >= 5
			draw_string(font, Vector2(sx4 - 60, sy4 - (34.0 if big else 20.0)), String(n4["nm"]),
				HORIZONTAL_ALIGNMENT_CENTER, 120, 13 if big else 11, Color(1, 0.86, 0.4, 0.92))
		for jc2 in _jun.keys():
			var jj: Vector2i = jc2
			if jj.x < b.position.x or jj.x > b.position.x + b.size.x \
				or jj.y < b.position.y or jj.y > b.position.y + b.size.y:
				continue
			var jx := float(jj.x - jj.y) * hw + _cam.x
			var jy := float(jj.x + jj.y) * hh + _cam.y
			draw_string(font, Vector2(jx - 70, jy + 46), String((_jun[jj] as Dictionary)["nm"]),
				HORIZONTAL_ALIGNMENT_CENTER, 140, 12, Color(0.92, 0.86, 0.7, 0.9))

## 一座城寨：城内石地（多边形填充）+ 四周城墙 + 中央城体 + 城门
func _city_compound(cl: Dictionary, node: Dictionary, items: Array) -> void:
	var cells: Array = cl["cells"]
	var cen: Vector2i = cl["cen"]
	var big := int(cl["n"]) >= 21
	var t := int(node["t"])
	var hw := TW * 0.5 * zoom
	var hh := TH * 0.5 * zoom
	# 城内石地：逐格填菱形（互相压边，看不出接缝）
	for p in cells:
		var pc: Vector2i = p
		var sx := float(pc.x - pc.y) * hw + _cam.x
		var sy := float(pc.x + pc.y) * hh + _cam.y
		var pts := PackedVector2Array([
			Vector2(sx, sy + 0.6), Vector2(sx + hw + 0.6, sy + hh),
			Vector2(sx, sy + hh * 2.0 - 0.6), Vector2(sx - hw - 0.6, sy + hh)])
		var mv := 1.0 + float(_hash(pc.x, pc.y) % 7 - 3) * 0.012
		var base := Color(0.40 * mv, 0.365 * mv, 0.325 * mv, 1.0)
		match int(node["own"]):
			OWNER_ME:
				base = Color(0.34 * mv, 0.42 * mv, 0.30 * mv, 1.0)
			OWNER_RED:
				base = Color(0.44 * mv, 0.29 * mv, 0.27 * mv, 1.0)
			OWNER_BLUE:
				base = Color(0.28 * mv, 0.35 * mv, 0.45 * mv, 1.0)
			OWNER_PURPLE:
				base = Color(0.34 * mv, 0.28 * mv, 0.43 * mv, 1.0)
		draw_colored_polygon(pts, base)
	# 城墙：外露的每一条边贴一段墙，最南角开门
	var south := Vector2i(-1, -1)
	var smax := -100000
	for p in cells:
		var pc0: Vector2i = p
		if pc0.x + pc0.y > smax:
			smax = pc0.x + pc0.y
			south = pc0
	var walls: Array = []
	for p in cells:
		var pc3: Vector2i = p
		var is_south := pc3 == south
		if not _is_city(pc3 + Vector2i(1, 0)):
			walls.append({"c": pc3, "e": "down", "k": "terrain_wall/" + ("downdoor" if is_south else "down")})
		if not _is_city(pc3 + Vector2i(0, 1)):
			walls.append({"c": pc3, "e": "left", "k": "terrain_wall/" + ("leftdoor" if is_south else "left")})
		if not _is_city(pc3 + Vector2i(-1, 0)):
			walls.append({"c": pc3, "e": "up", "k": "terrain_wall/up"})
		if not _is_city(pc3 + Vector2i(0, -1)):
			walls.append({"c": pc3, "e": "right", "k": "terrain_wall/right"})
	for w in walls:
		items.append({"c": w["c"], "k": String(w["k"]), "s": 1.0, "z": 1, "e": String(w["e"])})
	# 中央城体
	items.append({"c": cen, "k": String(TYPE_ART[t]), "s": 2.35 if big else 1.62, "z": 2})
	# 四角军旗（州城/王城才插）
	if big:
		for d in [Vector2i(-1, -1), Vector2i(1, -1), Vector2i(-1, 1), Vector2i(1, 1)]:
			items.append({"c": cen + d * 2, "k": "terrain_flags/flag_3", "s": 0.9, "z": 3})


func _is_city(c: Vector2i) -> bool:
	var n: Dictionary = _nodes.get(c, {})
	if n.is_empty():
		return false
	var t := int(n["t"])
	return t >= 6 and t <= 8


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

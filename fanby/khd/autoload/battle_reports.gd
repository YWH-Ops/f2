extends Node
## 真实战报缓存：cmd10 列表 PB、cmd11 详情 PB。
## 不根据武将或兵力推算胜负；result/report 均来自服务端战斗快照。

signal reports_changed
signal detail_changed(battle_id: int)

var reports: Array[Dictionary] = []
var details: Dictionary = {}
var loading := false
var detail_loading := false
var last_error := ""
var _list_timeout := 0.0
var _detail_timeout := 0.0


func _process(delta: float) -> void:
	if loading:
		_list_timeout -= delta
		if _list_timeout <= 0.0:
			loading = false
			last_error = "战报列表读取超时，请确认服务端支持 cmd10 后重试"
			reports_changed.emit()
	if detail_loading:
		_detail_timeout -= delta
		if _detail_timeout <= 0.0:
			detail_loading = false
			last_error = "战报详情读取超时，请重试"
			detail_changed.emit(0)


func _ready() -> void:
	Net.json_command.connect(func(cmd_id: int, _data: Variant, pb: PackedByteArray):
		handle_command(cmd_id, pb))
	Net.connection_state_changed.connect(func(_state: int, _message: String):
		if not Net.connected:
			clear())


func request_list() -> Error:
	if Session.state != Session.State.IN_GAME:
		return ERR_UNCONFIGURED
	loading = true
	last_error = ""
	_list_timeout = 8.0
	# cmd10 的 json 必须是非空对象；PB 回包才是列表。
	var err := Net.send_json(10, {})
	if err != OK:
		loading = false
		last_error = "战报列表请求失败：%d" % err
	return err


func request_detail(battle_id: int) -> Error:
	if battle_id <= 0:
		return ERR_INVALID_PARAMETER
	detail_loading = true
	_detail_timeout = 8.0
	var err := Net.send_json(11, [battle_id])
	if err != OK:
		detail_loading = false
		last_error = "战报详情请求失败：%d" % err
	return err


func clear() -> void:
	reports.clear()
	details.clear()
	loading = false
	detail_loading = false
	last_error = ""


func handle_command(cmd_id: int, pb: PackedByteArray) -> void:
	if cmd_id == 10:
		loading = false
		reports = parse_list(pb)
		reports_changed.emit()
	elif cmd_id == 11:
		detail_loading = false
		var detail := parse_detail(pb)
		var battle_id := int(detail.get("battle_id", 0))
		if battle_id > 0:
			details[battle_id] = detail
			detail_changed.emit(battle_id)


static func parse_list(pb: PackedByteArray) -> Array[Dictionary]:
	var out: Array[Dictionary] = []
	var r := PbReader.new(pb)
	while not r.eof():
		var tag := r.read_tag()
		if tag[0] == 0:
			break
		if tag[0] == 1 and tag[1] == 2:
			var raw := r.read_bytes()
			var report := parse_info(raw)
			if int(report["battle_id"]) > 0:
				out.append(report)
		else:
			r.skip(tag[1])
	out.reverse()
	return out


static func parse_info(raw: PackedByteArray) -> Dictionary:
	var d := {
		"battle_id": 0, "result": 0, "won": false, "time": 0, "wid": 0,
		"place": "", "attacker": "", "defender": "",
		"attack_hp": 0, "defend_hp": 0, "attack_hero": 0, "defend_hero": 0,
		"attack_level": 1, "defend_level": 1, "npc": 0, "bandit": 0,
	}
	var r := PbReader.new(raw)
	while not r.eof():
		var tag := r.read_tag()
		if tag[0] == 0:
			break
		var f: int = tag[0]
		if tag[1] == 0:
			var v := r.read_varint()
			match f:
				4: d["attack_hero"] = v
				5: d["attack_level"] = v
				7: d["attack_hp"] = v
				12: d["battle_id"] = v
				15: d["defend_hero"] = v
				16: d["defend_level"] = v
				18: d["defend_hp"] = v
				23: d["npc"] = v
				25:
					d["result"] = v
					d["won"] = v == 2
				26: d["time"] = v
				27: d["wid"] = v
				29: d["bandit"] = v
		elif tag[1] == 2:
			var s := r.read_string()
			match f:
				8: d["attacker"] = s
				19: d["defender"] = s
				28: d["place"] = s
		else:
			r.skip(tag[1])
	return d


static func parse_detail(pb: PackedByteArray) -> Dictionary:
	var d := {"battle_id": 0, "report": "", "slots": []}
	var r := PbReader.new(pb)
	while not r.eof():
		var tag := r.read_tag()
		if tag[0] == 0:
			break
		if tag[1] == 0 and tag[0] == 1:
			d["battle_id"] = r.read_varint()
		elif tag[1] == 2 and tag[0] == 2:
			d["report"] = r.read_string()
		else:
			r.skip(tag[1])
	d["slots"] = parse_atoms(str(d["report"]))
	return d


## 原子以 # 分隔；攻城的两场战斗直接拼接，因此同槽位可能出现多组数据。
## 这里保留每次出现的顺序，详情按攻方 1..3、守方 1..3 展示最后一组快照。
static func parse_atoms(report: String) -> Array[Dictionary]:
	var before: Dictionary = {}
	var after: Dictionary = {}
	var wounded: Dictionary = {}
	var heroes: Dictionary = {}
	for atom in report.split("#", false):
		var p := atom.split(",", false)
		if p.size() < 2:
			continue
		# 武将原子是 "0e<slot>,<heroId>"，槽位紧贴两位动作码。
		if String(p[0]).begins_with("0e") and String(p[0]).length() > 2 and p.size() >= 2:
			heroes[int(String(p[0]).substr(2))] = int(p[1])
			continue
		match p[0]:
			"5p":
				if p.size() >= 4:
					before[int(p[1])] = {"level": int(p[2]), "hp": int(p[3])}
			"68":
				if p.size() >= 4:
					after[int(p[1])] = {"hp": int(p[2]), "lost": int(p[3])}
			"6p":
				if p.size() >= 3:
					wounded[int(p[1])] = int(p[2])
	var slots: Array[Dictionary] = []
	for slot in range(1, 7):
		if not before.has(slot) and not after.has(slot):
			continue
		var b: Dictionary = before.get(slot, {})
		var a: Dictionary = after.get(slot, {})
		slots.append({
			"slot": slot, "side": "攻方" if slot <= 3 else "守方",
			"hero_id": int(heroes.get(slot, 0)),
			"level": int(b.get("level", 0)),
			"before": int(b.get("hp", 0)),
			"after": int(a.get("hp", 0)),
			"lost": int(a.get("lost", 0)),
			"wounded": int(wounded.get(slot, 0)),
		})
	return slots


static func format_time(unix_time: int) -> String:
	if unix_time <= 0:
		return ""
	# 服务端 Unix 秒按 UTC 存储；原版中文服显示 UTC+8。
	var dt := Time.get_datetime_dict_from_unix_time(unix_time + 8 * 3600)
	return "%02d-%02d %02d:%02d" % [int(dt["month"]), int(dt["day"]), int(dt["hour"]), int(dt["minute"])]


static func hero_name(hero_id: int) -> String:
	if hero_id <= 0:
		return "未出战"
	var row := Tables.row("hero", hero_id)
	return Lang.hero_name(hero_id, str(row.get("name", "武将 %d" % hero_id)))

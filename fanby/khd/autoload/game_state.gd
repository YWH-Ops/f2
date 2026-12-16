extends Node
## 玩家/任务/英雄状态。90005 是唯一权威更新入口，UI 不自行增加资源。

const PbReader = preload("res://autoload/pb_reader.gd")

var user: Dictionary = {}
var resources: Dictionary = {
	"wood": {"cur": 0, "max": 0, "add": 0},
	"iron": {"cur": 0, "max": 0, "add": 0},
	"stone": {"cur": 0, "max": 0, "add": 0},
	"food": {"cur": 0, "max": 0, "add": 0},
}
var heroes: Dictionary = {}
## armyId -> AttrArmy 解码字段；1=出征，4=返程，0=回城待命。
var armies: Dictionary = {}
var tasks: Dictionary = {}
var tables: Dictionary = {}
var last_error: String = ""

signal user_changed
signal resources_changed
signal heroes_changed
signal armies_changed
signal tasks_changed
signal table_rows_changed(table_name: String)
signal toast(message: String)

func reset() -> void:
	user.clear()
	for key in resources:
		resources[key] = {"cur": 0, "max": 0, "add": 0}
	heroes.clear()
	armies.clear()
	tasks.clear()
	tables.clear()
	emit_signals()

func emit_signals() -> void:
	user_changed.emit()
	resources_changed.emit()
	heroes_changed.emit()
	armies_changed.emit()
	tasks_changed.emit()

## GCJsonCmd(90005) 的 pb 段是 AttrUpdateList，json 段是表行数组。
func apply_90005(json_data: Variant, pb: PackedByteArray) -> void:
	var changed := {"user": false, "res": false, "hero": false, "army": false, "task": false}
	if pb.size() > 0:
		_apply_attr_pb(pb, changed)
	if json_data is Array:
		# 单条表行也可能直接是 [op, table, row]；JSON 数字解析为 float。
		if json_data.size() == 3 and (json_data[0] is int or json_data[0] is float) and json_data[1] is String:
			_apply_table_entry(json_data, changed)
		else:
			for entry in json_data:
				_apply_table_entry(entry, changed)
	_emit_changed(changed)

## Msg.Login：field 3 = PlayerAttr，field 4 = regionState。
func apply_login(pb: PackedByteArray) -> bool:
	var r := PbReader.new(pb)
	var has_character := false
	var found_state := false
	var changed := {"user": false, "res": false, "hero": false, "army": false, "task": false}
	while not r.eof():
		var tag := r.read_tag()
		match tag[0]:
			0:
				break
			3:
				if tag[1] == 2:
					_apply_player_attr(r.read_bytes(), changed)
				else:
					r.skip(tag[1])
			4:
				has_character = r.read_varint() != 0
				found_state = true
			_:
				r.skip(tag[1])
	_emit_changed(changed)
	return has_character if found_state else not user.is_empty()

## Msg.Create：field 1 = result，field 2 = PlayerAttr。
func apply_create(pb: PackedByteArray) -> bool:
	var r := PbReader.new(pb)
	var result := false
	var changed := {"user": false, "res": false, "hero": false, "army": false, "task": false}
	while not r.eof():
		var tag := r.read_tag()
		match tag[0]:
			0:
				break
			1:
				result = r.read_varint() != 0
			2:
				if tag[1] == 2:
					_apply_player_attr(r.read_bytes(), changed)
				else:
					r.skip(tag[1])
			_:
				r.skip(tag[1])
	_emit_changed(changed)
	return result

func _apply_player_attr(raw: PackedByteArray, changed: Dictionary) -> void:
	var r := PbReader.new(raw)
	while not r.eof():
		var tag := r.read_tag()
		if tag[0] == 0:
			break
		if tag[1] != 2:
			r.skip(tag[1])
			continue
		var list := r.read_bytes()
		match tag[0]:
			1:
				# PlayerAttr.attrArmyList -> AttrArmyList，field 1 为军队行。
				_apply_repeated_rows(list, "_apply_army_list_item", changed)
			2:
				# PlayerAttr.attrHeroList 本身就是 AttrHeroList，field 1 为英雄行。
				_apply_repeated_rows(list, "_apply_hero_list_item", changed)
			3:
				_apply_repeated_nested(list, "_apply_user_list_item", changed)
			4:
				_apply_repeated_nested(list, "_apply_res_list_item", changed)
			_:
				pass

func _apply_repeated_rows(raw: PackedByteArray, method: String, changed: Dictionary) -> void:
	var r := PbReader.new(raw)
	while not r.eof():
		var tag := r.read_tag()
		if tag[0] == 0:
			break
		if tag[0] == 1 and tag[1] == 2:
			call(method, r.read_bytes(), changed)
		else:
			r.skip(tag[1])

func _apply_repeated_nested(raw: PackedByteArray, method: String, changed: Dictionary) -> void:
	var r := PbReader.new(raw)
	while not r.eof():
		var tag := r.read_tag()
		if tag[0] == 0:
			break
		if tag[0] == 1 and tag[1] == 2:
			call(method, r.read_bytes(), changed)
		else:
			r.skip(tag[1])

func _apply_hero_list_item(raw: PackedByteArray, changed: Dictionary) -> void:
	var row := _decode_fields(raw)
	var uid := int(row.get(1, 0))
	if uid > 0:
		var current: Dictionary = heroes.get(uid, {})
		for key in row:
			current[key] = row[key]
		heroes[uid] = current
		changed.hero = true

func _apply_army_list_item(raw: PackedByteArray, changed: Dictionary) -> void:
	_apply_army(raw, 2, 0, changed)

func _apply_user_list_item(raw: PackedByteArray, changed: Dictionary) -> void:
	_apply_user(raw, changed)

func _apply_res_list_item(raw: PackedByteArray, changed: Dictionary) -> void:
	_apply_res(raw, changed)

func _emit_changed(changed: Dictionary) -> void:
	if changed.user:
		user_changed.emit()
	if changed.res:
		resources_changed.emit()
	if changed.hero:
		heroes_changed.emit()
	if changed.army:
		armies_changed.emit()
	if changed.task:
		tasks_changed.emit()

func _apply_attr_pb(pb: PackedByteArray, changed: Dictionary) -> void:
	var root := PbReader.new(pb)
	while not root.eof():
		var tag := root.read_tag()
		if tag[0] == 0:
			break
		if tag[0] == 1 and tag[1] == 2:
			_apply_attr_update(root.read_bytes(), changed)
		else:
			root.skip(tag[1])

func _apply_attr_update(raw: PackedByteArray, changed: Dictionary) -> void:
	var r := PbReader.new(raw)
	var attr_name := ""
	var update_type := 2
	var attr_id := 0
	while not r.eof():
		var tag := r.read_tag()
		match tag[0]:
			0:
				break
			1:
				attr_name = r.read_string() if tag[1] == 2 else ""
			2:
				update_type = r.read_varint()
			3:
				attr_id = r.read_varint()
			4:
				_apply_army(r.read_bytes(), update_type, attr_id, changed)
			5:
				_apply_hero(r.read_bytes(), update_type, attr_id, changed)
			6:
				_apply_user(r.read_bytes(), changed)
			7:
				_apply_res(r.read_bytes(), changed)
			_:
				r.skip(tag[1])

func _apply_hero(raw: PackedByteArray, update_type: int, attr_id: int, changed: Dictionary) -> void:
	if update_type == 3 or update_type == 4:
		heroes.erase(attr_id)
		changed.hero = true
		return
	var row := _decode_fields(raw)
	var uid := int(row.get(1, attr_id))
	if uid <= 0:
		uid = attr_id
	if uid <= 0:
		return
	var current: Dictionary = heroes.get(uid, {})
	# 嵌套消息通常携带完整行；缺失字段保留旧值，避免部分更新把等级清零。
	for key in row:
		current[key] = row[key]
	heroes[uid] = current
	changed.hero = true

func _apply_army(raw: PackedByteArray, update_type: int, attr_id: int, changed: Dictionary) -> void:
	if update_type == 3 or update_type == 4:
		armies.erase(attr_id)
		changed.army = true
		return
	var row := _decode_fields(raw)
	var army_id := int(row.get(4, attr_id))
	if army_id <= 0:
		army_id = attr_id
	if army_id <= 0:
		return
	var current: Dictionary = armies.get(army_id, {})
	for key in row:
		current[key] = row[key]
	# 服务端归位推送可能省略 targetWid/begin/end；明确清空行程字段，
	# 避免地图把 state=0 的队伍继续画在旧目标上。
	if int(current.get(18, 0)) == 0:
		current[8] = 0
		current[10] = 0
		current[20] = 0
	armies[army_id] = current
	changed.army = true

func army_rows() -> Array:
	var out: Array = []
	for army_id_key in armies:
		var raw: Dictionary = armies[army_id_key]
		var army_id := int(raw.get(4, army_id_key))
		var state := int(raw.get(18, 0))
		var begin := int(raw.get(8, 0))
		var end := int(raw.get(10, 0))
		var now := int(Time.get_unix_time_from_system())
		var from_wid := int(raw.get(16, 0))
		var target_wid := int(raw.get(20, 0))
		var progress := 1.0
		if state == 1 or state == 4:
			if end > begin:
				progress = clampf(float(now - begin) / float(end - begin), 0.0, 1.0)
			if state == 4 and target_wid > 0:
				var swap := from_wid
				from_wid = target_wid
				target_wid = swap
		var from_cell := _wid_cell(from_wid)
		var to_cell := _wid_cell(target_wid)
		out.append({
			"army_id": army_id,
			"state": state,
			"begin": begin,
			"end": end,
			"remain": maxi(0, end - now) if state == 1 or state == 4 else 0,
			"progress": progress,
			"from_wid": from_wid,
			"target_wid": target_wid,
			"from": from_cell,
			"to": to_cell,
			"hero_uids": [int(raw.get(5, 0)), int(raw.get(6, 0)), int(raw.get(7, 0))],
			"raw": raw,
		})
	out.sort_custom(func(a, b): return a["army_id"] < b["army_id"])
	return out

func army_for_team(team: int) -> Dictionary:
	var city_wid := int(user.get(5, 0))
	var army_id := city_wid * 10 + team
	return armies.get(army_id, {})

func available_team() -> int:
	# army_max 由主城建筑效果决定；遍历 armyId 末位槽位，未解锁/空队伍
	# 因没有英雄会被跳过，不能用固定 5 截断后期队伍。
	for team in range(1, 10):
		var army: Dictionary = army_for_team(team)
		if int(army.get(18, 0)) != 0:
			continue
		var has_hero := false
		for field in [5, 6, 7]:
			if int(army.get(field, 0)) > 0:
				has_hero = true
				break
		if has_hero:
			return team
	return 0

func _wid_cell(wid: int) -> Vector2i:
	if wid <= 0:
		return Vector2i(-1, -1)
	return Vector2i(wid / 10000, wid % 10000)

func _apply_user(raw: PackedByteArray, changed: Dictionary) -> void:
	var row := _decode_fields(raw)
	for key in row:
		user[key] = row[key]
	changed.user = true

func _apply_res(raw: PackedByteArray, changed: Dictionary) -> void:
	var row := _decode_fields(raw)
	var mapping := {
		"food": [5, 7, 2],
		"iron": [14, 16, 11],
		"stone": [30, 32, 27],
		"wood": [39, 41, 36],
	}
	for key: String in mapping:
		var ids: Array = mapping[key]
		var current: Dictionary = resources[key]
		if ids[0] in row:
			current["cur"] = row[ids[0]]
		if ids[1] in row:
			current["max"] = row[ids[1]]
		if ids[2] in row:
			current["add"] = row[ids[2]]
		resources[key] = current
	if 25 in row:
		user["money"] = row[25]
	if 26 in row:
		user["skill_value"] = row[26]
	changed.res = true
	if 25 in row or 26 in row:
		changed.user = true

## 通用字段解码：varint 保留 int，length-delimited 尝试 UTF-8，
## 无法解码为文本时保留 PackedByteArray。嵌套消息由调用方二次解析。
func _decode_fields(raw: PackedByteArray) -> Dictionary:
	var r := PbReader.new(raw)
	var out: Dictionary = {}
	while not r.eof():
		var tag := r.read_tag()
		if tag[0] == 0:
			break
		var field: int = tag[0]
		match tag[1]:
			0:
				out[field] = r.as_int32(r.read_varint())
			2:
				var bytes := r.read_bytes()
				var text := bytes.get_string_from_utf8()
				if not text.contains("\u0000"):
					out[field] = text
				else:
					out[field] = bytes
			1:
				r.pos += 8
			5:
				r.pos += 4
			_:
				r.skip(tag[1])
	return out

func _apply_table_entry(entry: Variant, changed: Dictionary) -> void:
	if not entry is Array or entry.size() < 3:
		return
	var op: int = int(entry[0])
	var table_name: String = str(entry[1])
	var row: Variant = entry[2]
	if op == 3 or op == 4:
		if not tables.has(table_name):
			return
		var remove_key := str(row) if not row is Dictionary else _row_key(table_name, row)
		tables[table_name].erase(remove_key)
		if table_name == "Tb_task":
			tasks.erase(remove_key)
			changed.task = true
		else:
			table_rows_changed.emit(table_name)
		return
	if not row is Dictionary:
		return
	if not tables.has(table_name):
		tables[table_name] = {}
	var store: Dictionary = tables[table_name]
	var key := _row_key(table_name, row)
	var current: Dictionary = store.get(key, {})
	for k in row:
		current[k] = row[k]
	store[key] = current
	match table_name:
		"Tb_task":
			tasks[key] = store[key]
			changed.task = true
		_:
			table_rows_changed.emit(table_name)

func _row_key(table_name: String, row: Dictionary) -> String:
	var candidates: Array = []
	match table_name:
		"Tb_task":
			candidates = ["task_id_u", "task_id"]
		"Tb_hero":
			candidates = ["heroid_u", "hero_uid", "heroId", "id"]
		"Tb_user_res":
			candidates = ["user_id", "userId"]
		"Tb_world_city", "Tb_sys_world_res":
			candidates = ["wid"]
		"Tb_game_log":
			candidates = ["log_id"]
		_:
			candidates = ["id", table_name.trim_prefix("Tb_") + "_id_u", table_name.trim_prefix("Tb_") + "_id"]
	for key: String in candidates:
		if row.has(key):
			return str(row[key])
	# 表行没有主键时不能可靠增量合并；保留一条带内容哈希的记录。
	return str(row.hash())

# ---------- UI 查询模型 ----------

func player_name() -> String:
	return str(user.get(34, user.get("name", "指挥官")))

func player_level() -> int:
	return int(user.get(4, user.get("mainCityLevel", 1)))

func player_power() -> int:
	return int(user.get(13, user.get("power", 0)))

func renown() -> Array:
	return [int(user.get(15, user.get("renownCur", 0))), int(user.get(16, user.get("renownMax", 0)))]

func diamond() -> int:
	return int(user.get(10, user.get("diamond", 0)))

func money() -> int:
	return int(user.get(25, user.get("money", 0)))

func hero_rows() -> Array:
	var out: Array = []
	for uid_key in heroes:
		var raw: Dictionary = heroes[uid_key]
		var hero_id: int = int(raw.get(2, raw.get("heroId", 0)))
		var static_row: Dictionary = Tables.row("hero", hero_id)
		out.append({
			"uid": int(raw.get(1, uid_key)),
			"hero_id": hero_id,
			"level": int(raw.get(22, raw.get("level", 1))),
			"exp": int(raw.get(13, raw.get("exp", 0))),
			"power": int(raw.get("power", 0)),
			"soldiers": int(raw.get(17, raw.get("heroHp", 0))),
			"wounded": int(raw.get(31, raw.get("woundedSoldier", 0))),
			"energy": int(raw.get(10, raw.get("energy", 0))),
			"advance": int(raw.get(3, raw.get("advanceNum", 0))),
			"army_id": int(raw.get(4, raw.get("armyId", 0))),
			"state": int(raw.get(29, raw.get("state", 0))),
			"raw": raw,
			"static": static_row,
			"name": Lang.hero_name(hero_id, str(static_row.get("name", "Hero_%d" % hero_id))),
			"quality": int(static_row.get("quality", 1)),
		})
	out.sort_custom(func(a, b): return a["level"] > b["level"] if a["level"] != b["level"] else a["uid"] < b["uid"])
	return out

func task_rows() -> Array:
	var out: Array = []
	for key in tasks:
		var raw: Dictionary = tasks[key]
		var task_id: int = int(raw.get("task_id", 0))
		var static_row: Dictionary = Tables.row("task", task_id)
		if static_row.is_empty():
			continue
		var completed: bool = int(raw.get("is_completed", 0)) != 0
		var awarded: bool = int(raw.get("got_award", 0)) != 0
		if awarded:
			continue
		var amounts: PackedStringArray = str(raw.get("complete_amounts", "")).split(";", false)
		var targets: PackedStringArray = str(raw.get("amounts", "")).split(";", false)
		var progress_rows: PackedStringArray = PackedStringArray()
		for i in range(amounts.size()):
			var target := targets[i] if i < targets.size() else "?"
			progress_rows.append("%s/%s" % [amounts[i], target])
		out.append({
			"task_id": task_id,
			"uid": str(raw.get("task_id_u", key)),
			"raw": raw,
			"static": static_row,
			"name": Lang.text(str(static_row.get("task_name", "")), "任务 %d" % task_id),
			"desc": Lang.text(str(static_row.get("description", "")), ""),
			"target": Lang.text(str(static_row.get("condition_name", "")), ""),
			"completed": completed,
			"awarded": awarded,
			"amounts": amounts,
			"target_amounts": targets,
			"progress_rows": progress_rows,
			"rewards": str(static_row.get("rewards", "")),
			"follow": str(static_row.get("follow_tasks", "")),
		})
	out.sort_custom(func(a, b):
		if a["completed"] != b["completed"]:
			return a["completed"]
		var type_a := int(a["raw"].get("task_type", a["static"].get("task_type", 0)))
		var type_b := int(b["raw"].get("task_type", b["static"].get("task_type", 0)))
		if type_a != type_b:
			return type_a < type_b
		return a["task_id"] < b["task_id"]
	)
	return out

func task_by_id(task_id: int) -> Dictionary:
	for row in task_rows():
		if row["task_id"] == task_id:
			return row
	return {}

func first_current_task() -> Dictionary:
	var rows := task_rows()
	for row in rows:
		if not row["completed"]:
			return row
	return rows[0] if not rows.is_empty() else {}

## 仅用于离线 UI 预览；与网络状态严格区分。
func load_preview_snapshot() -> void:
	reset()
	user = {4: 8, 13: 12680, 15: 8600, 16: 15000, 34: "离线预览", 10: 430, 25: 50000}
	resources = {
		"wood": {"cur": 8000, "max": 15000, "add": 150},
		"iron": {"cur": 6200, "max": 15000, "add": 120},
		"stone": {"cur": 4800, "max": 15000, "add": 90},
		"food": {"cur": 9100, "max": 15000, "add": 180},
	}
	var hero_table := Tables.all("hero")
	var added := 0
	for row in hero_table:
		if int(row.get("heroid", 0)) >= 100001 and int(row.get("quality", 0)) >= 4:
			var hero_id := int(row["heroid"])
			heroes[hero_id] = {1: hero_id, 2: hero_id, 22: 20 + added * 3, 13: 0, 17: 3000 + added * 250, 31: 0, 10: 100, 3: added % 5}
			added += 1
			if added >= 8:
				break
	for task_id in [10101, 10102, 10103]:
		tasks[str(task_id)] = {"task_id_u": 600000 + task_id, "task_id": task_id, "got_award": 0, "is_completed": 1 if task_id == 10101 else 0, "complete_amounts": "3;0;0" if task_id == 10101 else "0;0;0"}
	emit_signals()


func apply_task_reply(reply: Variant) -> void:
	# 成功回包是 [task_id]，失败是 [0]；资源仍等待 90005 权威刷新。
	if reply is Array and not reply.is_empty():
		var task_id := int(reply[0])
		if task_id > 0:
			for key in tasks.keys():
				if int(tasks[key].get("task_id", 0)) == task_id:
					tasks.erase(key)
					tables.get("Tb_task", {}).erase(key)
					tasks_changed.emit()
					toast.emit("任务奖励已领取")
					return
	last_error = "任务未完成或奖励已领取"
	toast.emit(last_error)

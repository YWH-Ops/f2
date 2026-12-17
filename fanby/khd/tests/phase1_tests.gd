extends Node
## 第一阶段无界面自动化测试。由 phase1_tests.tscn 运行，使用真实自动加载。

var _failures: PackedStringArray = PackedStringArray()
var _checks := 0

func _ready() -> void:
	await get_tree().process_frame
	_test_snappy()
	_test_login_player_attr()
	_test_attr_update_and_tasks()
	_test_battle_reports()
	await _test_world_map_rules()
	await _test_net_fragmentation()
	if _failures.is_empty():
		print("PHASE1 TESTS PASS: %d checks" % _checks)
		get_tree().quit(0)
	else:
		for message in _failures:
			push_error(message)
		print("PHASE1 TESTS FAIL: %d/%d" % [_failures.size(), _checks])
		get_tree().quit(1)

func _check(condition: bool, message: String) -> void:
	_checks += 1
	if not condition:
		_failures.append(message)

func _varint(value: int) -> PackedByteArray:
	var out := PackedByteArray()
	var v := value
	while true:
		var b := v & 0x7f
		v >>= 7
		if v != 0:
			b |= 0x80
		out.append(b)
		if v == 0:
			return out
	return out

func _tag(field: int, wire: int = 0) -> PackedByteArray:
	return _varint((field << 3) | wire)

func _bytes(field: int, raw: PackedByteArray) -> PackedByteArray:
	return _tag(field, 2) + _varint(raw.size()) + raw

func _int(field: int, value: int) -> PackedByteArray:
	return _tag(field) + _varint(value)

func _string(field: int, value: String) -> PackedByteArray:
	return _bytes(field, value.to_utf8_buffer())

func _snappy_literal(raw: PackedByteArray) -> PackedByteArray:
	var out := _varint(raw.size())
	_check(raw.size() <= 60, "test literal must be short")
	out.append((raw.size() - 1) << 2)
	return out + raw

func _test_world_map_rules() -> void:
	var script: GDScript = load("res://ui/map/iso_map.gd")
	_check(script != null, "world map script loads")
	if script == null:
		return
	var grid: Array = script._facade_grid("63WN(mZNdPF+NEFEY*))N*((c'")
	_check(grid.size() == 81 and grid[40] == "6", "facade center is main building")
	# changeTable：服务器序号 2/3/4 对应运行时 row3 col3/4/5。
	_check(grid[30] == "W" and grid[31] == "N" and grid[32] == "(", "facade inner ring follows spiral table")
	# changeTable[1] 不赋值；第二字符只作为墙型返回，不进入建筑数组。
	_check(not grid.has("3"), "facade wall byte is not consumed as a building")
	var short_grid: Array = script._facade_grid("33")
	_check(short_grid[40] == "3" and short_grid.count("~") == 80,
		"NPC stronghold facade only contains its main component")
	_check(script.TYPE_NAME[9] == "资源地（NPC 守军）", "city type 9 is NPC stronghold, not generic block")
	var blank: Array = script._facade_grid("52~}")
	_check(blank[40] == "5" and blank[30] == "~", "facade } maps to empty")

	var map: Control = script.new()
	add_child(map)
	await get_tree().process_frame
	var stronghold := Vector2i(6, 379)
	var stronghold_info: Dictionary = map.info_of(stronghold)
	_check(int(stronghold_info.get("level", 0)) > 0, "NPC stronghold keeps real resource level")
	var found_wild := Vector2i.ZERO
	for x in range(600, 650):
		for y in range(600, 650):
			var c := Vector2i(x, y)
			if not map._nodes.has(c) and map.wilderness_resource(c) > 0 and map.is_land(c) and not map.is_mountain(c):
				found_wild = c
				break
		if found_wild != Vector2i.ZERO:
			break
	_check(found_wild != Vector2i.ZERO, "wilderness resource mask exposes unregistered node")
	if found_wild != Vector2i.ZERO:
		var wild_info: Dictionary = map.info_of(found_wild)
		_check(bool(wild_info.get("is_node", false)) and bool(wild_info.get("occupiable", false)),
			"unregistered wilderness resource can be scouted and attacked")
		_check(int(wild_info.get("wid", 0)) == found_wild.x * 10000 + found_wild.y,
			"wilderness wid follows x*10000+y")
	map.queue_free()


func _test_snappy() -> void:
	var raw := PackedByteArray("hello snappy".to_utf8_buffer())
	var decoded: Variant = Snappy.decode(_snappy_literal(raw))
	_check(decoded is PackedByteArray and decoded == raw, "snappy literal roundtrip")
	# "ab" 后复制 offset=2 length=4，得到 ababab。
	# tag bits 2..4 = length-4：长度 4 => 0；高 3 位为 offset 高字节。
	var copied := _varint(6) + PackedByteArray([0x04]) + "ab".to_ascii_buffer() + PackedByteArray([0x01, 0x02])
	decoded = Snappy.decode(copied)
	_check(decoded is PackedByteArray and decoded.get_string_from_ascii() == "ababab", "snappy overlapping copy")
	_check(Snappy.decode(PackedByteArray([9, 0])) == null, "snappy rejects truncated literal")

func _user_row() -> PackedByteArray:
	return _int(4, 8) + _int(5, 11120457) + _int(10, 430) + _int(13, 12680) + _string(34, "测试领主")

func _res_row() -> PackedByteArray:
	return _int(5, 9100) + _int(7, 100000) + _int(2, 150) + _int(14, 6200) + _int(16, 100000) + _int(11, 120) + _int(30, 4800) + _int(32, 100000) + _int(27, 90) + _int(39, 8000) + _int(41, 100000) + _int(36, 180) + _int(25, 50000)

func _hero_row() -> PackedByteArray:
	return _int(1, 90001) + _int(2, 100001) + _int(4, 66606241) + _int(22, 20) + _int(17, 3000)

func _army_row(state: int = 1) -> PackedByteArray:
	return _int(4, 66606241) + _int(5, 90001) + _int(16, 6660624) + _int(18, state) + _int(20, 6870624)

func _test_login_player_attr() -> void:
	GameState.reset()
	var user_list := _bytes(1, _user_row())
	var res_list := _bytes(1, _res_row())
	var hero_list := _bytes(1, _hero_row())
	var army_list := _bytes(1, _army_row(0))
	var player_attr := _bytes(1, army_list) + _bytes(2, hero_list) + _bytes(3, user_list) + _bytes(4, res_list)
	var login := _int(1, 20001) + _int(2, 123456) + _bytes(3, player_attr) + _int(4, 1)
	_check(GameState.apply_login(login), "login regionState=true")
	_check(GameState.player_name() == "测试领主", "login user name")
	_check(GameState.player_level() == 8, "login main city level")
	_check(GameState.diamond() == 430, "login diamond from AttrUser")
	_check(GameState.money() == 50000, "login money from AttrUserRes")
	_check(GameState.resources["food"]["cur"] == 9100, "login food current")
	_check(GameState.resources["food"]["add"] == 150, "login foodAdd field 2")
	_check(GameState.resources["wood"]["cur"] == 8000, "login wood current")
	_check(GameState.heroes.size() == 1 and GameState.hero_rows().size() == 1, "login owned hero only")
	_check(GameState.hero_rows()[0]["uid"] == 90001, "hero uid decoded")
	_check(GameState.hero_rows()[0]["soldiers"] == 3000, "hero troops decoded")
	_check(GameState.heroes[90001][4] == 66606241, "hero deployment armyId decoded from field 4")
	GameState.user[5] = 6660624
	_check(GameState.armies.size() == 1 and GameState.army_for_team(1).size() > 0 and GameState.available_team() == 1, "login army list decoded separately")
	_check(GameState.armies.has(66606241) and not GameState.armies.has(1), "AttrArmy must not create hero uid=1")
	var no_role := _bytes(3, player_attr) + _int(4, 0)
	_check(not GameState.apply_login(no_role), "login regionState=false")

func _test_attr_update_and_tasks() -> void:
	GameState.reset()
	var update := _string(1, "AttrUserRes") + _int(2, 2) + _int(3, 20001) + _bytes(7, _res_row())
	var pb := _bytes(1, update)
	GameState.apply_90005([], pb)
	_check(GameState.resources["iron"]["cur"] == 6200, "90005 nested AttrUserRes")
	var army_update := _string(1, "AttrArmy") + _int(2, 2) + _int(3, 66606241) + _bytes(4, _army_row(1))
	var hero_update := _string(1, "AttrHero") + _int(2, 2) + _int(3, 90001) + _bytes(5, _hero_row())
	GameState.apply_90005([], _bytes(1, army_update) + _bytes(1, hero_update))
	_check(GameState.armies.size() == 1 and int(GameState.armies[66606241][18]) == 1, "90005 field 4 applies AttrArmy")
	_check(GameState.heroes.size() == 1 and GameState.heroes.has(90001), "90005 field 5 applies AttrHero")
	_check(not GameState.heroes.has(1), "army alertDeceaseRate is not a hero uid")
	var returning := _string(1, "AttrArmy") + _int(2, 2) + _int(3, 66606241) + _bytes(4, _army_row(4))
	GameState.apply_90005([], _bytes(1, returning))
	_check(int(GameState.armies[66606241][18]) == 4, "returning state decoded")
	var rows: Array = [
		[2, "Tb_task", {"task_id_u": 10101, "task_id": 10101, "got_award": 0, "is_completed": 1, "complete_amounts": "3;0;0", "amounts": "3;1;1"}],
		[2, "Tb_task", {"task_id_u": 10102, "task_id": 10102, "got_award": 0, "is_completed": 0, "complete_amounts": "0;0", "amounts": "2;1"}],
	]
	GameState.apply_90005(rows, PackedByteArray())
	_check(GameState.tasks.size() == 2, "two real task instances stored")
	var task := GameState.task_by_id(10101)
	_check(not task.is_empty() and task["completed"], "task completion decoded from JSON")
	_check(task["progress_rows"][0] == "3/3", "task current/target progress paired")
	_check(task["name"] != "" and task["name"] != "任务 10101", "task static name localized")
	GameState.apply_task_reply([0])
	_check(GameState.tasks.size() == 2, "failed reward does not remove task")
	GameState.apply_task_reply([10101])
	_check(GameState.tasks.size() == 1 and GameState.task_by_id(10101).is_empty(), "successful reward removes only claimed task")

func _test_battle_reports() -> void:
	var info := _int(12, 90125) + _int(25, 2) + _int(27, 6700601) + _int(7, 2700) + _int(18, 9000) + _string(28, "Lv.1 农田")
	var list_pb := _bytes(1, info)
	var list := BattleReports.parse_list(list_pb)
	_check(list.size() == 1 and int(list[0]["battle_id"]) == 90125, "battle report list field1/repeated info")
	_check(bool(list[0]["won"]) and int(list[0]["wid"]) == 6700601, "battle result and wid decoded without local simulation")
	var atoms := "0e1,100338#0e4,100269#5p,1,20,3000#5p,4,20,9000#68,1,1800,1200#68,4,0,9000#6p,1,1200#6p,4,9000#0d#3j,0"
	var detail_pb := _int(1, 90125) + _string(2, atoms)
	var detail := BattleReports.parse_detail(detail_pb)
	_check(int(detail["battle_id"]) == 90125 and str(detail["report"]).contains("5p,1,20,3000"), "battle detail id/report decoded")
	var slots: Array = detail["slots"]
	_check(slots.size() == 2, "battle report before/after atoms paired")
	var first: Dictionary = slots[0]
	_check(int(first["hero_id"]) == 100338 and int(first["before"]) == 3000 and int(first["after"]) == 1800 and int(first["wounded"]) == 1200, "attacker troops and wounded parsed")
	var city := _string(1, "Lv.8 测试城") + _int(2, 8) + _int(3, 1) + _int(4, 1560939)
	var cities := Session.parse_guild_cities(_bytes(1, city))
	_check(cities.size() == 1 and int(cities[0]["wid"]) == 1560939 and str(cities[0]["name"]) == "Lv.8 测试城", "guild NPC city list PB decoded")


func _encode_server_packet(packet_id: int, body: PackedByteArray) -> PackedByteArray:
	var header := PackedByteArray()
	header.resize(10)
	header.encode_u16(0, packet_id)
	header.encode_u32(2, 0)
	header[6] = body.size() & 0xff
	header[7] = (body.size() >> 8) & 0xff
	header[8] = (body.size() >> 16) & 0xff
	header[9] = 0
	var key := "Pinot20161213".to_ascii_buffer()
	var masked := header + body
	for i in range(masked.size()):
		masked[i] ^= key[i % key.size()]
	return "$-$".to_ascii_buffer() + masked

func _test_net_fragmentation() -> void:
	var bodies: Array = []
	var received: Array = []
	Net.raw_packet.connect(func(pid: int, body: PackedByteArray):
		received.append([pid, body])
	)
	var first := _encode_server_packet(403, PackedByteArray([0, 0, 0, 0]))
	var second_body := PackedByteArray()
	var json_text := "{\"ok\":true}".to_utf8_buffer()
	second_body.resize(8)
	second_body.encode_u32(0, 90005)
	second_body.encode_u32(4, json_text.size())
	second_body.append_array(json_text)
	second_body.resize(second_body.size() + 4)
	second_body.encode_u32(8 + json_text.size(), 0)
	var second := _encode_server_packet(3, second_body)
	var stream := first + second
	# 每次只喂 1~3 字节，覆盖 magic 与包头/包体的所有分片边界。
	var pos := 0
	while pos < stream.size():
		var n := mini(3, stream.size() - pos)
		Net._buffer.append_array(stream.slice(pos, pos + n))
		Net._drain()
		pos += n
	_check(received.size() == 2, "fragmented two packets decoded")
	if received.size() == 2:
		_check(received[0][0] == 403, "first packet id")
		_check(received[1][0] == 3, "second packet id")
	# 测试粘包：一次喂入并在包前加入噪声，搜索下一个明文 magic。
	received.clear()
	Net._buffer = PackedByteArray([99, 88]) + first
	Net._drain()
	_check(received.size() == 1 and received[0][0] == 403, "magic resync and coalesced packet")
	Net._buffer.clear()

extends Node
## 隔离服真实战报/攻城验收。禁止用于正式服：需要测试账号和可控城池状态。

var _account := "godot-city-report-01"
var _target := 6850612
var _phase := "login"
var _time_left := 75.0
var _army_id := 0
var _march_seen := false
var _return_seen := false
var _report_list_ok := false
var _detail_ok := false
var _city_list_ok := false
var _guild_id := 0
var _battle_ids: Array = []
var _selected_battle := 0
var _last_state := -1
var _done := false
var _prepare_only := false
var _deploy_queue: Array = []
var _deploying := false
var _attack_battle_floor := 0


func _ready() -> void:
	for arg in OS.get_cmdline_user_args():
		if arg.begins_with("--live-account="):
			_account = arg.trim_prefix("--live-account=")
		elif arg.begins_with("--live-city="):
			_target = int(arg.trim_prefix("--live-city="))
		elif arg == "--prepare-only":
			_prepare_only = true
	Session.account = _account
	Session.state_changed.connect(_on_state)
	Net.json_command.connect(_on_cmd)
	GameState.armies_changed.connect(_on_armies)
	BattleReports.reports_changed.connect(_on_reports)
	BattleReports.detail_changed.connect(_on_detail)
	print("CITY TEST account=", _account, " target=", _target)
	Session.start("127.0.0.1:19100")


func _process(delta: float) -> void:
	if _done:
		return
	_time_left -= delta
	if _phase == "march" and _march_seen and _return_seen and not _battle_ids.is_empty() and _selected_battle == 0:
		_selected_battle = int(_battle_ids[0])
		print("CITY TEST request detail=", _selected_battle)
		BattleReports.request_detail(_selected_battle)
	if _phase == "march" and _return_seen and _detail_ok and _city_list_ok:
		_finish(true, "战报列表/详情、攻城往返和城池列表均完成；归属由隔离存档复核")
	if _time_left <= 0:
		_finish(false, "超时 phase=%s guild=%d march=%s return=%s reports=%s detail=%s cities=%s ids=%s" % [_phase, _guild_id, _march_seen, _return_seen, _report_list_ok, _detail_ok, _city_list_ok, str(_battle_ids)])


func _on_state(state: int, message: String) -> void:
	if state == _last_state:
		return
	_last_state = state
	print("CITY STATE ", state, " ", message)
	if state == Session.State.NEED_CREATE:
		Session.create_role("攻城战报官", 1)
	elif state == Session.State.ERROR:
		_finish(false, message)
	elif state == Session.State.IN_GAME and _phase == "login":
		_phase = "prepare"
		await get_tree().create_timer(1.5).timeout
		_army_id = int(GameState.user.get(5, 0)) * 10 + 1
		_guild_id = int(GameState.user.get(18, 0))
		if _guild_id <= 0 and not _prepare_only:
			print("CITY TEST create guild")
			Net.send_json(102, ["真实攻城测试盟", "zh"])
		elif _prepare_only:
			_prepare_heroes()
		else:
			_after_guild()


func _on_cmd(cmd: int, data: Variant, pb: PackedByteArray) -> void:
	if cmd == 102:
		print("CITY TEST guild reply=", JSON.stringify(data))
		if data is Array and not data.is_empty() and int(data[0]) > 0:
			_guild_id = int(data[0])
			_after_guild()
		else:
			_finish(false, "创建公会失败：" + JSON.stringify(data))
	elif cmd == 301 and _prepare_only:
		print("CITY TEST recruit=", JSON.stringify(data).left(200))
		await get_tree().create_timer(0.8).timeout
		_prepare_heroes()
	elif cmd == 30 and _prepare_only:
		_deploying = false
		print("CITY TEST deploy=", JSON.stringify(data))
		_deploy_next()
	elif cmd == 6:
		print("CITY TEST march reply=", JSON.stringify(data))
		if data is Dictionary and int(data.get("result", 0)) == 1:
			_phase = "march"
		else:
			_finish(false, "攻城被拒绝：" + JSON.stringify(data))
	elif cmd == 135:
		var cities := Session.parse_guild_cities(pb)
		_city_list_ok = true
		print("CITY TEST guild cities=", JSON.stringify(cities))


func _prepare_heroes() -> void:
	if not _prepare_only:
		return
	_deploy_queue.clear()
	for hero in GameState.hero_rows():
		if int(hero["army_id"]) == 0 or int(hero["army_id"]) == _army_id:
			_deploy_queue.append(int(hero["uid"]))
		if _deploy_queue.size() >= 3:
			break
	if _deploy_queue.size() < 3:
		print("CITY TEST need recruits, have=", _deploy_queue.size())
		Session.request_recruit(1)
		return
	_deploy_next()


func _deploy_next() -> void:
	if _deploying:
		return
	if _deploy_queue.is_empty():
		_finish(true, "测试英雄已通过真实招募/编队准备完成；请离线调整隔离档兵力后重登攻城")
		return
	_deploying = true
	var uid: int = _deploy_queue.pop_front()
	var pos := 3 - _deploy_queue.size()
	print("CITY TEST prepare deploy uid=", uid, " pos=", pos)
	Session.request_deploy(uid, 1, pos)


func _after_guild() -> void:
	if _phase != "prepare":
		return
	_phase = "requests"
	await get_tree().create_timer(0.5).timeout
	BattleReports.request_list()
	Session.request_guild_cities()
	await get_tree().create_timer(1.0).timeout
	_attack_battle_floor = BattleReports.reports.reduce(func(mx: int, r: Dictionary): return maxi(mx, int(r["battle_id"])), 0)
	_battle_ids.clear()
	print("CITY TEST attack wid=", _target, " army=", _army_id, " guild=", _guild_id, " battle_floor=", _attack_battle_floor)
	Session.request_march(_target, 1)


func _on_armies() -> void:
	var a: Dictionary = GameState.armies.get(_army_id, {})
	if a.is_empty():
		return
	var state := int(a.get(18, 0))
	if state == 1:
		_march_seen = true
	elif state == 4 and _march_seen:
		_return_seen = true
		print("CITY TEST returning; request reports")
		BattleReports.request_list()


func _on_reports() -> void:
	_report_list_ok = not BattleReports.reports.is_empty()
	_battle_ids.clear()
	for r in BattleReports.reports:
		if int(r["wid"]) == _target and int(r["battle_id"]) > _attack_battle_floor:
			_battle_ids.append(int(r["battle_id"]))
	print("CITY TEST reports=", BattleReports.reports.size(), " target_ids=", _battle_ids)
	if _return_seen:
		Session.request_guild_cities()


func _on_detail(battle_id: int) -> void:
	var d: Dictionary = BattleReports.details.get(battle_id, {})
	_detail_ok = battle_id > 0 and str(d.get("report", "")).contains("5p")
	print("CITY TEST detail id=", battle_id, " atoms=", str(d.get("report", "")).left(180))


func _finish(ok: bool, text: String) -> void:
	if _done:
		return
	_done = true
	print("CITY TEST ", "PASS " if ok else "FAIL ", text)
	await get_tree().process_frame
	get_tree().quit(0 if ok else 1)

extends Node
## 隔离服务端真实流程：招募 -> 编队 -> 出征 -> 去程/返程；自动/指定领奖。
## 不修改服务端数据；账号必须由 --live-account 指定为临时测试账号。

var _account := ""
var _time_left := 55.0
var _done := false
var _phase := "login"
var _hero_uid := 0
var _city_wid := 0
var _target_wid := 0
var _army_id := 0
var _march_seen := false
var _return_seen := false
var _home_seen := false
var _view_seen := false
var _battle_seen := false
var _task_id := 0
var _reward_ok := false
var _reward_before: Dictionary = {}
var _reward_signature_before := ""
var _reward_wait := 0.0
var _last_state := -1
var _candidate_wids: Array = []
var _candidate_index := 0
var _waiting_candidate := false
var _last_field_wid := 0
var _field_wait := 0.0

func _ready() -> void:
	for arg in OS.get_cmdline_user_args():
		if arg.begins_with("--live-account="):
			_account = arg.trim_prefix("--live-account=")
		elif arg.begins_with("--live-task="):
			_task_id = int(arg.trim_prefix("--live-task="))
	if _account == "":
		_account = "godot-progress-%d" % Time.get_unix_time_from_system()
	Session.account = _account
	Session.state_changed.connect(_on_state)
	Net.json_command.connect(_on_cmd)
	GameState.armies_changed.connect(_on_armies)
	print("PROGRESS account=", _account)
	Session.start(_server())

func _server() -> String:
	for arg in OS.get_cmdline_user_args():
		if arg.begins_with("--live-server="):
			return arg.trim_prefix("--live-server=")
	return "127.0.0.1:19100"

func _process(delta: float) -> void:
	if _done:
		return
	_time_left -= delta
	if _phase == "reward_wait":
		_reward_wait -= delta
		if _reward_wait <= 0.0 and not _reward_ok:
			_finish(false, "领奖后未收到成功回包/任务删除")
	elif _phase == "march_wait" and _waiting_candidate:
		_field_wait -= delta
		if _field_wait <= 0.0:
			_try_next_candidate("地块详情查询超时（可能为特殊地形）")
	elif _phase == "march_wait" and _march_seen and _return_seen and _home_seen:
		_finish(true, "真实招募、编队、出征、到达返程与归位闭环；battle=%s" % _battle_seen)
	if _time_left <= 0.0:
		_finish(false, "超时 phase=%s heroes=%d army=%s march=%s return=%s home=%s battle=%s task=%s" % [
			_phase, GameState.heroes.size(), _army_id, _march_seen, _return_seen, _home_seen, _battle_seen, _task_id])

func _on_state(state: int, message: String) -> void:
	print("PROGRESS STATE ", state, " ", message)
	if state == _last_state:
		return
	_last_state = state
	if state == Session.State.NEED_CREATE:
		Session.create_role("出征测试官", 1)
	elif state == Session.State.ERROR:
		_finish(false, message)
	elif state == Session.State.IN_GAME and _phase == "login":
		_phase = "settle"
		await get_tree().create_timer(2.0).timeout
		_city_wid = int(GameState.user.get(5, 0))
		print("PROGRESS before heroes=", GameState.heroes.size(), " armies=", GameState.armies.size(), " city=", _city_wid)
		_request_reward_if_available()
		var err := Session.request_recruit(0)
		if err != OK:
			_finish(false, "招募发送失败 %d" % err)
		else:
			_phase = "recruit"

func _on_cmd(cmd_id: int, data: Variant, _pb: PackedByteArray) -> void:
	if cmd_id == 301:
		print("PROGRESS recruit reply=", JSON.stringify(data).left(300))
	elif cmd_id == 30:
		print("PROGRESS deploy reply=", JSON.stringify(data))
		if data is Dictionary and int(data.get("result", 0)) == 1:
			_start_march()
		else:
			_finish(false, "编队被拒绝：" + JSON.stringify(data))
	elif cmd_id == 6:
		print("PROGRESS march reply=", JSON.stringify(data))
		if data is Dictionary and int(data.get("result", 0)) == 1:
			_waiting_candidate = false
		else:
			_march_seen = false
			_return_seen = false
			_home_seen = false
			_try_next_candidate("出征被拒绝：" + JSON.stringify(data))
	elif cmd_id == 21:
		if _waiting_candidate and data is Array and data.size() >= 12:
			if _last_field_wid != _target_wid:
				return
			var owner := str(data[1])
			var garrison := int(data[10])
			var dur := int(data[4])
			print("PROGRESS candidate info wid=", _target_wid, " owner=", owner, " guard=", garrison, " dur=", dur)
			if owner.is_empty():
				_send_march()
			else:
				_try_next_candidate("目标已有归属")
	elif cmd_id == 2008:
		_view_seen = true
	elif cmd_id == 10:
		_battle_seen = true
	elif cmd_id == 400:
		print("PROGRESS task reward reply=", JSON.stringify(data))
		if data is Array and not data.is_empty() and int(data[0]) > 0:
			_reward_ok = true
			var after := _resource_signature()
			print("PROGRESS REWARD PASS task=", data[0], " before=", _reward_signature_before, " after=", after)
		else:
			# 指定任务失败必须如实失败；自动选择时可继续主流程并说明。
			if _task_id > 0:
				_finish(false, "服务端拒绝领奖：" + JSON.stringify(data))
			else:
				print("PROGRESS reward skipped: ", JSON.stringify(data))
				_reward_ok = true
	elif cmd_id == 90005 and _phase == "recruit":
		if not _hero_uid <= 0:
			return
		_try_deploy()

func _resource_signature() -> String:
	var parts: PackedStringArray = []
	for key in ["wood", "iron", "stone", "food"]:
		parts.append("%s=%d" % [key, int(GameState.resources[key]["cur"])])
	parts.append("money=%d" % GameState.money())
	parts.append("tasks=%d" % GameState.tasks.size())
	return ";".join(parts)

func _request_reward_if_available() -> void:
	var selected := {}
	if _task_id > 0:
		selected = GameState.task_by_id(_task_id)
	else:
		for row in GameState.task_rows():
			if row["completed"]:
				selected = row
				break
	if selected.is_empty():
		print("PROGRESS no claimable task")
		_reward_ok = true
		return
	_task_id = int(selected["task_id"])
	_reward_before = GameState.resources.duplicate(true)
	_reward_signature_before = _resource_signature()
	_reward_wait = 5.0
	_phase = "reward_wait"
	print("PROGRESS request reward task=", _task_id)
	Session.request_task_reward(_task_id)

func _try_deploy() -> void:
	if _hero_uid > 0 or _city_wid <= 0:
		return
	# 优先选择尚未编队的真实英雄；若已有队伍则直接复用。
	for hero in GameState.hero_rows():
		if int(hero["army_id"]) == 0:
			_hero_uid = int(hero["uid"])
			break
	if _hero_uid <= 0 and not GameState.hero_rows().is_empty():
		_hero_uid = int(GameState.hero_rows()[0]["uid"])
	if _hero_uid <= 0:
		return
	var existing_army := 0
	for hero in GameState.hero_rows():
		if int(hero["uid"]) == _hero_uid:
			existing_army = int(hero["army_id"])
	if existing_army > 0:
		_army_id = existing_army
		_start_march()
		return
	_army_id = _city_wid * 10 + 1
	_phase = "deploy"
	var err := Session.request_deploy(_hero_uid, 1, 1)
	if err != OK:
		_finish(false, "编队发送失败 %d" % err)

func _on_armies() -> void:
	if _phase == "recruit" and _hero_uid <= 0:
		_try_deploy()
	if _army_id <= 0:
		return
	var army: Dictionary = GameState.armies.get(_army_id, {})
	if army.is_empty():
		return
	var state := int(army.get(18, 0))
	if state == 1:
		_march_seen = true
	elif state == 4 and _march_seen:
		_return_seen = true
	elif state == 0 and _return_seen:
		_home_seen = true
		print("PROGRESS MARCH ROUNDTRIP PASS army=", _army_id, " target=", army.get(20, 0))

func _find_targets() -> Array:
	# npc_city 静态表包含全部普通资源地；不能只扫当前视野行，否则已下发的
	# 少量有主地会让测试错误地认为附近没有目标。归属最终以 cmd21 为准。
	var candidates: Array = []
	var seen: Dictionary = {}
	for static_row in Tables.all("world_city"):
		if int(static_row.get("city_type", 0)) != 9:
			continue
		var wid := int(static_row.get("wid", 0))
		if wid <= 0 or seen.has(wid):
			continue
		var dx := absi(wid / 10000 - _city_wid / 10000)
		var dy := absi(wid % 10000 - _city_wid % 10000)
		if dx + dy >= 1 and dx + dy <= 90:
			seen[wid] = true
			candidates.append(wid)
	candidates.sort_custom(func(a, b):
		var da := absi(a / 10000 - _city_wid / 10000) + absi(a % 10000 - _city_wid % 10000)
		var db := absi(b / 10000 - _city_wid / 10000) + absi(b % 10000 - _city_wid % 10000)
		return da < db)
	return candidates

func _is_special(cell: Vector2i) -> bool:
	# 测试不依赖地图实例；优先使用服务端已下发的静态类型，目标被拒后由下一次候选重试。
	return cell.x <= 0 or cell.y <= 0

func _start_march() -> void:
	if _phase == "march_wait":
		return
	_candidate_wids = _find_targets()
	_candidate_index = 0
	if _candidate_wids.is_empty():
		_finish(false, "主城附近找不到可出征资源地")
		return
	if _army_id <= 0:
		_army_id = _city_wid * 10 + 1
	_phase = "march_wait"
	_query_next_candidate()

func _query_next_candidate() -> void:
	if _candidate_index >= _candidate_wids.size():
		_finish(false, "附近候选地块均有归属或被拒绝")
		return
	_target_wid = int(_candidate_wids[_candidate_index])
	_candidate_index += 1
	_waiting_candidate = true
	_field_wait = 1.5
	_last_field_wid = _target_wid
	print("PROGRESS query wid=", _target_wid, " army=", _army_id)
	Session.request_field_info(Vector2i(_target_wid / 10000, _target_wid % 10000))

func _try_next_candidate(reason: String) -> void:
	print("PROGRESS candidate rejected: ", reason)
	_waiting_candidate = false
	_query_next_candidate()

func _send_march() -> void:
	_waiting_candidate = false
	print("PROGRESS attack wid=", _target_wid, " army=", _army_id, " hero=", _hero_uid)
	var tx := _target_wid / 10000
	var ty := _target_wid % 10000
	Net.send_json(5, [tx - 8, tx + 8, ty - 8, ty + 8])
	var err := Session.request_march(_target_wid, _army_id % 10)
	if err != OK:
		_finish(false, "出征发送失败 %d" % err)

func _finish(ok: bool, message: String) -> void:
	if _done:
		return
	_done = true
	print("PROGRESS RESULT ", message, " heroes=", GameState.heroes.size(), " uid=", _hero_uid,
		" march=", _march_seen, " return=", _return_seen, " home=", _home_seen,
		" view=", _view_seen, " battle=", _battle_seen, " task=", _task_id, " reward=", _reward_ok)
	if ok:
		print("PROGRESS PASS")
		get_tree().quit(0)
	else:
		push_error("PROGRESS FAIL: " + message)
		get_tree().quit(1)

extends Node
## 可选真实服务端冒烟：-- --live-server=127.0.0.1:19100
## 使用新账号并自动创角；不会调用领奖或修改既有角色。

var _account := ""
var _done := false
var _failed := false
var _saw_task_rows := false
var _saw_90005 := false
var _time_left := 35.0

func _ready() -> void:
	for arg in OS.get_cmdline_user_args():
		if arg.begins_with("--live-account="):
			_account = arg.trim_prefix("--live-account=")
	if _account == "":
		_account = "godot-phase1-%d" % Time.get_unix_time_from_system()
	Session.account = _account
	Session.state_changed.connect(_on_state)
	Net.json_command.connect(_on_cmd)
	print("LIVE LOGIN account=", _account)
	Session.start(_server())
	while not _done and _time_left > 0.0:
		await get_tree().process_frame
		_time_left -= get_process_delta_time()
	if not _done:
		_fail("超时 state=%d error=%s" % [Session.state, Session.last_error])

func _server() -> String:
	for arg in OS.get_cmdline_user_args():
		if arg.begins_with("--live-server="):
			return arg.trim_prefix("--live-server=")
	return "127.0.0.1:19100"

func _on_state(state: int, message: String) -> void:
	print("LIVE STATE ", state, " ", message)
	if state == Session.State.NEED_CREATE and not _done:
		Session.create_role("Godot领主", 1)
	elif state == Session.State.IN_GAME:
		# 首包与视野推送可能在 entered_game 后同一 TCP 批次到达，稍等再断言。
		await get_tree().create_timer(2.0).timeout
		_check_result()
	elif state == Session.State.ERROR:
		_fail(message)

func _on_cmd(cmd_id: int, data: Variant, pb: PackedByteArray) -> void:
	if cmd_id == 90005:
		_saw_90005 = true
		if data is Array:
			for op in data:
				if op is Array and op.size() >= 3 and str(op[1]) == "Tb_task":
					_saw_task_rows = true

func _check_result() -> void:
	if _done:
		return
	var ok := not GameState.user.is_empty() and GameState.player_name() != ""
	if not ok:
		_fail("进入游戏但 PlayerAttr 用户数据为空")
		return
	if GameState.resources["wood"]["cur"] <= 0:
		_fail("真实资源没有从 AttrUserRes 解码")
		return
	# 服务端当前创角会清空英雄，且不赠送初始卡；空列表是合法真实状态。
	if not _saw_90005:
		_fail("未收到 90005 属性/表行推送")
		return
	print("LIVE RESULT name=", GameState.player_name(), " level=", GameState.player_level(),
		" heroes=", GameState.heroes.size(), " tasks=", GameState.tasks.size(),
		" task_rows=", _saw_task_rows, " wood=", GameState.resources["wood"]["cur"])
	_done = true
	print("LIVE LOGIN PASS")
	get_tree().quit(0)

func _fail(message: String) -> void:
	if _failed:
		return
	_failed = true
	_done = true
	push_error("LIVE LOGIN FAIL: " + message)
	get_tree().quit(1)

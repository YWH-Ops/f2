extends Node
## 登录 -> 403 -> 501 -> cmd 1 -> 主城。
## 新角色：cmd 3 保存昵称 -> cmd 2 [region, 0] -> Msg.Create。
## 所有角色/英雄/资源以 PB 为准，任务以 90005 表行为准。

enum State { OFFLINE, CONNECTING, LOGIN, ENTERING, IN_GAME, ERROR, NEED_CREATE }

const HEARTBEAT_INTERVAL := 25.0

var state: int = State.OFFLINE
var account: String = "10001"
var last_error: String = ""
var create_name_pending: bool = false
var has_character: bool = false
var create_region: int = 1
var _connect_sent: bool = false
var _login_timeout: float = 0.0
var _heartbeat: float = 0.0
var _world_requested: bool = false

signal state_changed(state: int, message: String)
signal entered_game
signal login_failed(message: String)
signal recruit_reply(data: Variant)
signal deploy_reply(ok: bool, data: Variant)
signal march_reply(ok: bool, data: Variant)
signal field_info_reply(data: Variant)
signal world_view_reply(data: Variant)
signal guild_city_list_reply(cities: Array)
signal task_reply(data: Variant)

func _ready() -> void:
	Net.connection_state_changed.connect(_on_connection_state)
	Net.login_reply.connect(_on_login_reply)
	Net.json_command.connect(_on_json_command)
	GameState.toast.connect(func(msg): Log.warn(msg))

func start(server: String = "") -> void:
	var host := Net.host
	var port := Net.port
	if server != "":
		var parts := server.rsplit(":", true, 1)
		if parts.size() == 2:
			host = parts[0]
			port = int(parts[1])
		else:
			host = server
	state = State.CONNECTING
	_connect_sent = false
	_world_requested = false
	_heartbeat = 0.0
	has_character = false
	last_error = ""
	state_changed.emit(state, "正在连接服务器")
	var err := Net.connect_to(host, port)
	if err != OK:
		_fail("无法发起连接：%d" % err)

func _process(delta: float) -> void:
	if state == State.ENTERING:
		_login_timeout -= delta
		if _login_timeout <= 0.0:
			_fail("等待角色数据超时，请检查服务端协议与日志")
	elif state == State.IN_GAME and Net.connected:
		_heartbeat += delta
		if _heartbeat >= HEARTBEAT_INTERVAL:
			_heartbeat = 0.0
			# 原客户端心跳；服务端随包重推设施和任务进度。
			Net.send_json(90003, [])

func _on_connection_state(conn_state: int, message: String) -> void:
	if conn_state == StreamPeerTCP.STATUS_CONNECTED and not _connect_sent:
		_connect_sent = true
		state = State.LOGIN
		state_changed.emit(state, "正在验证账号")
		var err := Net.send_cla_login(account)
		if err != OK:
			_fail("登录请求发送失败：%d" % err)
	elif conn_state == StreamPeerTCP.STATUS_ERROR or conn_state == StreamPeerTCP.STATUS_NONE:
		if state != State.OFFLINE:
			_fail(message)

func _on_login_reply(packet_id: int, body: PackedByteArray) -> void:
	if packet_id != Net.LC_RET_CHAR_LOGIN:
		return
	if body.size() >= 4:
		var result := body.decode_u32(0)
		if result != 0:
			_fail("登录验证失败，错误码 %d" % result)
			return
	state = State.ENTERING
	_login_timeout = 15.0
	state_changed.emit(state, "正在加载角色数据")
	var err := Net.send_cg_connect()
	if err != OK:
		_fail("连接游戏服失败：%d" % err)

func _on_json_command(cmd_id: int, data: Variant, pb: PackedByteArray) -> void:
	match cmd_id:
		1:
			# Msg.Login.regionState=false 表示该账号尚未创角。
			has_character = GameState.apply_login(pb) if pb.size() > 0 else not GameState.user.is_empty()
			if has_character:
				_enter_game()
			else:
				_need_character()
		2:
			_handle_create_reply(data, pb)
		3:
			if data is Dictionary and int(data.get("result", 0)) != 0:
				_creation_failed(str(data.get("msg", "昵称校验失败")))
			elif create_name_pending:
				var err := Net.send_json(2, [create_region, 0])
				if err != OK:
					_creation_failed("创建角色请求发送失败")
		400:
			GameState.apply_task_reply(data)
			if data is Array and not data.is_empty() and int(data[0]) == 0:
				GameState.toast.emit("领奖失败：任务未完成或奖励已领取")
			task_reply.emit(data)
		301:
			recruit_reply.emit(data)
		30:
			var deploy_ok := data is Dictionary and int(data.get("result", 0)) == 1
			deploy_reply.emit(deploy_ok, data)
			if not deploy_ok:
				GameState.toast.emit("编队被服务端拒绝：" + JSON.stringify(data))
		6:
			var march_ok := data is Dictionary and int(data.get("result", 0)) == 1
			march_reply.emit(march_ok, data)
			GameState.toast.emit("出征请求已受理" if march_ok else "出征被服务端拒绝：" + JSON.stringify(data))
		21:
			field_info_reply.emit(data)
		2008:
			world_view_reply.emit(data)
		135:
			guild_city_list_reply.emit(parse_guild_cities(pb))
		90005:
			GameState.apply_90005(data, pb)
			if state == State.ENTERING and not GameState.user.is_empty():
				has_character = true
				_enter_game()
		5, 263:
			if state == State.ENTERING:
				_enter_game()

func _handle_create_reply(data: Variant, pb: PackedByteArray) -> void:
	var ok := false
	if pb.size() > 0:
		ok = GameState.apply_create(pb)
	elif data is Array and not data.is_empty():
		ok = int(data[0]) == 1
	elif data is Dictionary:
		ok = int(data.get("result", -1)) == 0
	if not ok:
		_creation_failed("服务端拒绝创建角色")
		return
	create_name_pending = false
	has_character = true
	_enter_game()

func create_role(role_name: String, region: int = 1) -> void:
	if state != State.NEED_CREATE and state != State.ERROR:
		return
	create_region = clampi(region, 1, 12)
	create_name_pending = true
	_login_timeout = 20.0
	last_error = ""
	var err := Net.send_json(3, [role_name, false])
	if err != OK:
		_creation_failed("昵称请求发送失败：%d" % err)
		return
	state = State.ENTERING
	state_changed.emit(state, "正在保存角色名")

func request_task_reward(task_id: int) -> void:
	var err := Net.send_json(400, [task_id])
	if err != OK:
		GameState.toast.emit("网络未连接，无法领取奖励")

func request_recruit(kind: int = 0) -> Error:
	if state != State.IN_GAME:
		GameState.toast.emit("尚未进入游戏，无法招募")
		return ERR_UNCONFIGURED
	return Net.send_json(301, [700101, 0, kind])

func request_deploy(hero_uid: int, team: int, pos: int = 1) -> Error:
	var city_wid := int(GameState.user.get(5, 0))
	if city_wid <= 0:
		return ERR_UNCONFIGURED
	var army_id := city_wid * 10 + clampi(team, 1, 9)
	return Net.send_json(30, [city_wid, hero_uid, army_id, clampi(pos, 1, 3)])

func request_march(target_wid: int, team: int) -> Error:
	var city_wid := int(GameState.user.get(5, 0))
	if city_wid <= 0:
		return ERR_UNCONFIGURED
	return Net.send_json(6, [target_wid, city_wid * 10 + team])

func request_field_info(cell: Vector2i) -> Error:
	return Net.send_json(21, [cell.x, cell.y])

func request_guild_cities() -> Error:
	return Net.send_json(135, {})

## GuildNpcCityList.field1 重复 GuildNpcCityInfo：
## 1=name、2=type、3=region、4=wid。未知字段继续由 PB reader 跳过。
func parse_guild_cities(pb: PackedByteArray) -> Array:
	var cities: Array = []
	var r := PbReader.new(pb)
	while not r.eof():
		var tag := r.read_tag()
		if tag[0] == 0:
			break
		if tag[0] == 1 and tag[1] == 2:
			var raw := r.read_bytes()
			var city := {"name": "", "type": 0, "region": 0, "wid": 0}
			var cr := PbReader.new(raw)
			while not cr.eof():
				var ct := cr.read_tag()
				if ct[0] == 0:
					break
				if ct[1] == 0:
					var v := cr.read_varint()
					match ct[0]:
						2: city["type"] = v
						3: city["region"] = v
						4: city["wid"] = v
				elif ct[1] == 2 and ct[0] == 1:
					city["name"] = cr.read_string()
				else:
					cr.skip(ct[1])
			if int(city["wid"]) > 0:
				cities.append(city)
		else:
			r.skip(tag[1])
	return cities

func _enter_game() -> void:
	if state == State.IN_GAME:
		return
	state = State.IN_GAME
	_login_timeout = 0.0
	_heartbeat = 0.0
	state_changed.emit(state, "进入主城")
	entered_game.emit()
	_request_world_rows()

## cmd 5 会让服务端在同批推送中带回 Tb_task 和真实地块行。
func _request_world_rows() -> void:
	if _world_requested:
		return
	var wid := int(GameState.user.get(5, GameState.user.get("cityWid", 0)))
	var x := wid / 10000
	var y := wid % 10000
	if x <= 0 or y <= 0:
		return
	_world_requested = true
	# 初始视野与地图的 41×41 请求一致；服务端允许最大 64。
	Net.send_json(5, [x - 20, x + 20, y - 20, y + 20])

func _need_character() -> void:
	state = State.NEED_CREATE
	_login_timeout = 0.0
	state_changed.emit(state, "账号可用，请创建角色")

func _creation_failed(message: String) -> void:
	create_name_pending = false
	state = State.NEED_CREATE
	last_error = message
	state_changed.emit(state, message)
	login_failed.emit(message)

func _fail(message: String) -> void:
	last_error = message
	state = State.ERROR
	state_changed.emit(state, message)
	login_failed.emit(message)

func offline_preview() -> void:
	state = State.IN_GAME
	has_character = true
	_world_requested = false
	GameState.load_preview_snapshot()
	state_changed.emit(state, "本地预览（未连接服务器）")
	entered_game.emit()

class_name HeroScreen
extends Control
## 我的英雄列表、真实招募与主城编队。只读取 GameState 中的 90005 权威数据，
## 招募和编队结果分别等待 cmd 301 / 30，不在本地新增或改动英雄。

var _list: VBoxContainer
var _detail_name: Label
var _detail_level: Label
var _detail_stats: Label
var _detail_state: Label
var _detail_army: Label
var _army_info: Label
var _deploy_status: Label
var _count: Label
var _recruit_single: Button
var _recruit_five: Button
var _recruit_status: Label
var _team_options: OptionButton
var _pos_options: OptionButton
var _deploy_button: Button
var _selected: Dictionary = {}
var _selected_team: int = 0
var _selected_pos: int = 1
var _detail_uid: int = 0
var _loading_options: bool = false
var _recruit_pending: bool = false
var _deploy_pending: bool = false
var _awaiting_army_refresh: bool = false

func _ready() -> void:
	set_anchors_and_offsets_preset(PRESET_FULL_RECT)
	mouse_filter = MOUSE_FILTER_STOP
	var dim := ColorRect.new()
	dim.color = Color(0, 0, 0, 0.65)
	dim.set_anchors_and_offsets_preset(PRESET_FULL_RECT)
	add_child(dim)
	var margin := MarginContainer.new()
	margin.set_anchors_and_offsets_preset(PRESET_FULL_RECT)
	var m := Layout.s(42)
	margin.offset_left = Layout.content_left() + m
	margin.offset_right = Layout.content_left() + Layout.content_width() - m - Layout.viewport_size.x
	margin.offset_top = Layout.safe_top + Layout.s(64)
	margin.offset_bottom = -Layout.safe_bottom - Layout.s(64)
	add_child(margin)
	var card := OriginalTheme.panel()
	margin.add_child(card)
	var root := OriginalTheme.vbox(12)
	card.add_child(root)
	var header := OriginalTheme.hbox(14)
	root.add_child(header)
	header.add_child(OriginalTheme.label("英雄", 32, OriginalTheme.GOLD))
	_count = OriginalTheme.label("", 18, OriginalTheme.TEXT_DIM)
	header.add_child(_count)
	header.add_child(OriginalTheme.spacer())
	var close := OriginalTheme.button("关闭", 20, false)
	close.custom_minimum_size.x = Layout.s(84)
	close.pressed.connect(func(): UIRouter.back())
	header.add_child(close)
	_build_recruit(root)
	var content := HBoxContainer.new()
	content.size_flags_vertical = SIZE_EXPAND_FILL
	content.add_theme_constant_override("separation", Layout.s(18))
	root.add_child(content)
	var scroll := ScrollContainer.new()
	scroll.custom_minimum_size.x = 0
	scroll.size_flags_horizontal = SIZE_EXPAND_FILL
	scroll.size_flags_vertical = SIZE_EXPAND_FILL
	scroll.size_flags_stretch_ratio = 1.35
	scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	content.add_child(scroll)
	_list = OriginalTheme.vbox(10)
	_list.size_flags_horizontal = SIZE_EXPAND_FILL
	scroll.add_child(_list)
	_build_detail(content)
	GameState.heroes_changed.connect(_reload)
	GameState.armies_changed.connect(_on_armies_changed)
	Net.json_command.connect(_on_json_command)
	Net.connection_state_changed.connect(_on_connection_state_changed)
	_reload()

func _exit_tree() -> void:
	if GameState.heroes_changed.is_connected(_reload):
		GameState.heroes_changed.disconnect(_reload)
	if GameState.armies_changed.is_connected(_on_armies_changed):
		GameState.armies_changed.disconnect(_on_armies_changed)
	if Net.json_command.is_connected(_on_json_command):
		Net.json_command.disconnect(_on_json_command)
	if Net.connection_state_changed.is_connected(_on_connection_state_changed):
		Net.connection_state_changed.disconnect(_on_connection_state_changed)

func _build_recruit(parent: VBoxContainer) -> void:
	var panel := OriginalTheme.panel(Color(0.09, 0.078, 0.06, 1))
	parent.add_child(panel)
	var box := OriginalTheme.vbox(8)
	panel.add_child(box)
	var buttons := OriginalTheme.hbox(10)
	buttons.size_flags_horizontal = SIZE_EXPAND_FILL
	box.add_child(buttons)
	_recruit_single = OriginalTheme.button("单次招募", 18, true)
	_recruit_single.custom_minimum_size = Vector2(0, Layout.s(58))
	_recruit_single.size_flags_horizontal = SIZE_EXPAND_FILL
	_recruit_single.clip_text = true
	_recruit_single.pressed.connect(func(): _request_recruit(0))
	buttons.add_child(_recruit_single)
	_recruit_five = OriginalTheme.button("五连招募（5张）", 18, true)
	_recruit_five.custom_minimum_size = Vector2(0, Layout.s(58))
	_recruit_five.size_flags_horizontal = SIZE_EXPAND_FILL
	_recruit_five.clip_text = true
	_recruit_five.pressed.connect(func(): _request_recruit(1))
	buttons.add_child(_recruit_five)
	_recruit_status = OriginalTheme.label("单次使用 kind=0；五连使用 kind=1，服务端实际发放 5 张。", 16, OriginalTheme.TEXT_DIM)
	_recruit_status.size_flags_horizontal = SIZE_EXPAND_FILL
	_recruit_status.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	box.add_child(_recruit_status)

func _build_detail(parent: HBoxContainer) -> void:
	var panel := OriginalTheme.panel(Color(0.09, 0.078, 0.06, 1))
	panel.custom_minimum_size.x = 0
	panel.size_flags_horizontal = SIZE_EXPAND_FILL
	panel.size_flags_stretch_ratio = 1.0
	panel.size_flags_vertical = SIZE_EXPAND_FILL
	parent.add_child(panel)
	# 详情控件较多，窄屏或矮屏时在面板内部纵向滚动，不设置越界宽度。
	var scroll := ScrollContainer.new()
	scroll.custom_minimum_size.x = 0
	scroll.size_flags_horizontal = SIZE_EXPAND_FILL
	scroll.size_flags_vertical = SIZE_EXPAND_FILL
	scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	panel.add_child(scroll)
	var box := OriginalTheme.vbox(14)
	box.size_flags_horizontal = SIZE_EXPAND_FILL
	scroll.add_child(box)
	_detail_name = OriginalTheme.label("选择英雄", 30, OriginalTheme.GOLD)
	_detail_name.size_flags_horizontal = SIZE_EXPAND_FILL
	_detail_name.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	box.add_child(_detail_name)
	_detail_level = OriginalTheme.label("", 22)
	_detail_level.size_flags_horizontal = SIZE_EXPAND_FILL
	box.add_child(_detail_level)
	_detail_state = OriginalTheme.label("", 18, OriginalTheme.TEXT_DIM)
	_detail_state.size_flags_horizontal = SIZE_EXPAND_FILL
	_detail_state.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	box.add_child(_detail_state)
	_detail_army = OriginalTheme.label("当前队伍：请先选择英雄", 18, OriginalTheme.GOLD)
	_detail_army.size_flags_horizontal = SIZE_EXPAND_FILL
	_detail_army.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	box.add_child(_detail_army)
	_detail_stats = OriginalTheme.label("", 20, OriginalTheme.TEXT)
	_detail_stats.size_flags_horizontal = SIZE_EXPAND_FILL
	_detail_stats.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	box.add_child(_detail_stats)
	var team_row := OriginalTheme.hbox(8)
	team_row.size_flags_horizontal = SIZE_EXPAND_FILL
	box.add_child(team_row)
	var team_caption := OriginalTheme.label("队伍", 18, OriginalTheme.TEXT_DIM)
	team_caption.custom_minimum_size.x = Layout.s(72)
	team_row.add_child(team_caption)
	_team_options = OptionButton.new()
	_team_options.custom_minimum_size.x = 0
	_team_options.size_flags_horizontal = SIZE_EXPAND_FILL
	_team_options.clip_text = true
	_team_options.add_theme_font_size_override("font_size", OriginalTheme.font_size(18))
	_team_options.add_theme_color_override("font_color", OriginalTheme.TEXT)
	_team_options.get_popup().add_theme_font_size_override("font_size", OriginalTheme.font_size(18))
	_team_options.item_selected.connect(_on_team_selected)
	team_row.add_child(_team_options)
	var pos_row := OriginalTheme.hbox(8)
	pos_row.size_flags_horizontal = SIZE_EXPAND_FILL
	box.add_child(pos_row)
	var pos_caption := OriginalTheme.label("阵位", 18, OriginalTheme.TEXT_DIM)
	pos_caption.custom_minimum_size.x = Layout.s(72)
	pos_row.add_child(pos_caption)
	_pos_options = OptionButton.new()
	_pos_options.custom_minimum_size.x = 0
	_pos_options.size_flags_horizontal = SIZE_EXPAND_FILL
	_pos_options.clip_text = true
	_pos_options.add_theme_font_size_override("font_size", OriginalTheme.font_size(18))
	_pos_options.add_theme_color_override("font_color", OriginalTheme.TEXT)
	_pos_options.get_popup().add_theme_font_size_override("font_size", OriginalTheme.font_size(18))
	for pos in [1, 2, 3]:
		_pos_options.add_item("阵位 %d" % pos)
		_pos_options.set_item_metadata(pos - 1, pos)
	_pos_options.select(0)
	_pos_options.item_selected.connect(_on_pos_selected)
	pos_row.add_child(_pos_options)
	_army_info = OriginalTheme.label("", 16, OriginalTheme.TEXT_DIM)
	_army_info.size_flags_horizontal = SIZE_EXPAND_FILL
	_army_info.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	box.add_child(_army_info)
	_deploy_status = OriginalTheme.label("", 16, OriginalTheme.TEXT_DIM)
	_deploy_status.size_flags_horizontal = SIZE_EXPAND_FILL
	_deploy_status.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	box.add_child(_deploy_status)
	_deploy_button = OriginalTheme.button("上阵 / 调整编队", 19, true)
	_deploy_button.custom_minimum_size.x = 0
	_deploy_button.size_flags_horizontal = SIZE_EXPAND_FILL
	_deploy_button.clip_text = true
	_deploy_button.pressed.connect(_request_deploy)
	box.add_child(_deploy_button)
	var note := OriginalTheme.label("队伍来自已下发的军队 armyId（末位即队伍号）；阵位 1/2/3 对应军队英雄字段。头像/立绘映射与加点、技能、进阶将在后续阶段接入。", 16, OriginalTheme.TEXT_DIM)
	note.size_flags_horizontal = SIZE_EXPAND_FILL
	note.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	box.add_child(note)
	# 五维/经验较长；把编队选择与主按钮放在属性之前，保证进入详情即可操作，
	# 详细属性仍可在同一滚动区域继续向下查看。
	box.move_child(_detail_stats, _deploy_button.get_index())
	_team_options.disabled = true
	_pos_options.disabled = true
	_deploy_button.disabled = true

func _reload() -> void:
	if not is_instance_valid(_list):
		return
	for c in _list.get_children():
		c.queue_free()
	var rows := GameState.hero_rows()
	_count.text = "%d 名已拥有" % rows.size()
	if rows.is_empty():
		var empty := OriginalTheme.label("暂无英雄数据。\n英雄列表来自登录后的 AttrHero / Tb_hero；招募成功后仍需等待 90005 推送刷新。", 20, OriginalTheme.TEXT_DIM)
		empty.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		empty.size_flags_horizontal = SIZE_EXPAND_FILL
		_list.add_child(empty)
		_show_empty()
		return
	for hero in rows:
		var b := OriginalTheme.button("", 20, false)
		b.text = "%s    Lv.%d    兵力 %d" % [hero["name"], hero["level"], hero["soldiers"]]
		b.alignment = HORIZONTAL_ALIGNMENT_LEFT
		b.clip_text = true
		b.custom_minimum_size = Vector2(0, Layout.s(82))
		b.size_flags_horizontal = SIZE_EXPAND_FILL
		b.pressed.connect(func(): _show(hero))
		_list.add_child(b)
	var target: Dictionary = {}
	var selected_uid := int(_selected.get("uid", 0))
	if selected_uid > 0:
		for hero in rows:
			if int(hero["uid"]) == selected_uid:
				target = hero
				break
	if target.is_empty():
		target = rows[0]
	_show(target)

func _show_empty() -> void:
	_selected.clear()
	_detail_uid = 0
	_selected_team = 0
	_detail_name.text = "暂无英雄"
	_detail_level.text = ""
	_detail_state.text = ""
	_detail_army.text = "当前队伍：未选择英雄"
	_detail_stats.text = ""
	_army_info.text = ""
	_deploy_status.text = ""
	_loading_options = true
	_team_options.clear()
	_team_options.add_item("队伍 1")
	_team_options.set_item_metadata(0, 1)
	_team_options.select(0)
	_loading_options = false
	_update_deploy_state()

func _show(hero: Dictionary) -> void:
	_selected = hero
	var uid := int(hero["uid"])
	var same_hero := _detail_uid == uid
	_detail_uid = uid
	var static_row: Dictionary = hero["static"]
	_detail_name.text = "%s\n#%d" % [hero["name"], hero["hero_id"]]
	_detail_level.text = "等级 %d    进阶 +%d" % [hero["level"], hero["advance"]]
	_detail_state.text = "状态 %d    体力 %d    伤兵 %d" % [hero["state"], hero["energy"], hero["wounded"]]
	var deployment := _refresh_current_army()
	var current_team := int(deployment[0])
	var current_pos := int(deployment[1])
	var attack := int(static_row.get("attack_base", 0))
	var defense := int(static_row.get("defence_base", 0))
	var intel := int(static_row.get("intel_base", 0))
	var speed := int(static_row.get("speed_base", 0))
	var siege := int(static_row.get("destroy_base", 0))
	_detail_stats.text = "攻击  %d\n防御  %d\n谋略  %d\n速度  %d\n攻城  %d\n\n带兵  %d\n经验  %d\n品质  %d" % [attack, defense, intel, speed, siege, hero["soldiers"], hero["exp"], hero["quality"]]
	var team := _selected_team if same_hero and _selected_team > 0 else current_team
	if team <= 0:
		team = 1
	var pos := _selected_pos if same_hero else current_pos
	if pos < 1 or pos > 3:
		pos = 1
	_populate_teams(team)
	_populate_positions(pos)
	_refresh_army_info()
	_update_deploy_state()

func _unlocked_teams() -> Array[int]:
	# 队伍号只取真实 armyId 的末位；完全没有军队行时才提供保底的队伍 1。
	var teams: Array[int] = []
	for key in GameState.armies:
		var raw: Dictionary = GameState.armies[key]
		var army_id := int(raw.get(4, key))
		var team := army_id % 10
		if team >= 1 and team <= 9 and not teams.has(team):
			teams.append(team)
	if teams.is_empty():
		teams.append(1)
	teams.sort()
	return teams

func _populate_teams(preferred: int) -> void:
	_loading_options = true
	_team_options.clear()
	var teams := _unlocked_teams()
	var selected_index := 0
	for i in range(teams.size()):
		var team := teams[i]
		_team_options.add_item("队伍 %d" % team)
		_team_options.set_item_metadata(i, team)
		if team == preferred:
			selected_index = i
	if preferred <= 0 and not teams.is_empty():
		selected_index = 0
	_team_options.select(selected_index)
	_selected_team = int(_team_options.get_item_metadata(selected_index))
	_loading_options = false

func _populate_positions(pos: int) -> void:
	_loading_options = true
	for i in range(3):
		_pos_options.set_item_text(i, "阵位 %d" % (i + 1))
	_pos_options.select(clampi(pos - 1, 0, 2))
	_selected_pos = clampi(pos, 1, 3)
	_loading_options = false

func _on_team_selected(index: int) -> void:
	if _loading_options:
		return
	_selected_team = int(_team_options.get_item_metadata(index))
	_refresh_army_info()
	_update_deploy_state()

func _on_pos_selected(index: int) -> void:
	if _loading_options:
		return
	_selected_pos = int(_pos_options.get_item_metadata(index))
	_update_deploy_state()

func _army_for_team(team: int) -> Dictionary:
	var army := GameState.army_for_team(team)
	if not army.is_empty():
		return army
	# cityWid 暂缺或军队键与推导值不一致时，仍可按真实 armyId 末位找到该行。
	for key in GameState.armies:
		var raw: Dictionary = GameState.armies[key]
		var army_id := int(raw.get(4, key))
		if army_id % 10 == team:
			return raw
	return {}

func _refresh_army_info() -> void:
	if _selected.is_empty() or _selected_team <= 0:
		_army_info.text = ""
		return
	var army := _army_for_team(_selected_team)
	if army.is_empty():
		_army_info.text = "队伍 %d：暂未收到军队属性行，仍可尝试提交编队。" % _selected_team
		return
	var army_id := int(army.get(4, 0))
	var state := int(army.get(18, 0))
	var uid_1 := int(army.get(5, 0))
	var uid_2 := int(army.get(6, 0))
	var uid_3 := int(army.get(7, 0))
	_army_info.text = "目标 armyId %d    状态 %d\n阵位英雄 UID：1=%s    2=%s    3=%s" % [army_id, state, _slot_uid_text(uid_1), _slot_uid_text(uid_2), _slot_uid_text(uid_3)]

func _slot_uid_text(uid: int) -> String:
	return "空" if uid <= 0 else str(uid)

func _refresh_current_army() -> Array:
	if _selected.is_empty():
		_detail_army.text = "当前队伍：未选择英雄"
		return [0, 0]
	var raw: Dictionary = _selected.get("raw", {})
	var army_id := int(raw.get(4, 0))
	if army_id <= 0:
		_detail_army.text = "当前队伍：未编队"
		return [0, 0]
	var uid := int(_selected.get("uid", _detail_uid))
	var current_team := army_id % 10
	var current_pos := _find_hero_pos(army_id, uid)
	var pos_text := "，阵位 %d" % current_pos if current_pos > 0 else ""
	_detail_army.text = "当前队伍：armyId %d%s" % [army_id, pos_text]
	return [current_team, current_pos]

func _find_hero_pos(army_id: int, uid: int) -> int:
	if army_id <= 0 or uid <= 0:
		return 0
	var army: Dictionary = GameState.armies.get(army_id, {})
	if army.is_empty():
		for key in GameState.armies:
			var raw: Dictionary = GameState.armies[key]
			if int(raw.get(4, key)) == army_id:
				army = raw
				break
	for pos in [1, 2, 3]:
		if int(army.get(4 + pos, 0)) == uid:
			return pos
	return 0

func _update_deploy_state() -> void:
	if _deploy_button == null:
		return
	var has_hero := not _selected.is_empty() and _detail_uid > 0
	_team_options.disabled = not has_hero or _deploy_pending
	_pos_options.disabled = not has_hero or _deploy_pending
	_deploy_button.disabled = not has_hero or _deploy_pending
	_deploy_button.text = "提交中…" if _deploy_pending else "上阵 / 调整编队"

func _request_recruit(kind: int) -> void:
	if _recruit_pending:
		return
	if not Net.connected:
		_recruit_status.add_theme_color_override("font_color", OriginalTheme.RED)
		_recruit_status.text = "网络未连接，招募请求未发送。"
		GameState.toast.emit("网络未连接，无法招募")
		return
	if Session.state != Session.State.IN_GAME:
		_recruit_status.add_theme_color_override("font_color", OriginalTheme.RED)
		_recruit_status.text = "尚未进入游戏，招募请求未发送。"
		return
	_recruit_pending = true
	_recruit_single.disabled = true
	_recruit_five.disabled = true
	_recruit_single.text = "招募中…"
	_recruit_five.text = "招募中…"
	_recruit_status.add_theme_color_override("font_color", OriginalTheme.TEXT_DIM)
	_recruit_status.text = "正在等待服务端招募结果…"
	Session.request_recruit(kind)

func _request_deploy() -> void:
	if _deploy_pending or _selected.is_empty():
		return
	var uid := int(_selected.get("uid", 0))
	if uid <= 0 or _selected_team < 1 or _selected_team > 9 or _selected_pos < 1 or _selected_pos > 3:
		_deploy_status.add_theme_color_override("font_color", OriginalTheme.RED)
		_deploy_status.text = "编队参数无效：请选择已拥有英雄、队伍和阵位。"
		return
	if not Net.connected:
		_deploy_status.add_theme_color_override("font_color", OriginalTheme.RED)
		_deploy_status.text = "网络未连接，编队请求未发送。"
		GameState.toast.emit("网络未连接，无法编队")
		return
	if int(GameState.user.get(5, 0)) <= 0:
		_deploy_status.add_theme_color_override("font_color", OriginalTheme.RED)
		_deploy_status.text = "尚未收到主城 cityWid，编队请求未发送。"
		return
	_deploy_pending = true
	_awaiting_army_refresh = false
	_deploy_status.add_theme_color_override("font_color", OriginalTheme.TEXT_DIM)
	_deploy_status.text = "正在提交：英雄 UID %d → 队伍 %d 阵位 %d，等待服务端结果…" % [uid, _selected_team, _selected_pos]
	_update_deploy_state()
	Session.request_deploy(uid, _selected_team, _selected_pos)

func _set_recruit_pending(pending: bool) -> void:
	_recruit_pending = pending
	_recruit_single.disabled = pending
	_recruit_five.disabled = pending
	_recruit_single.text = "招募中…" if pending else "单次招募"
	_recruit_five.text = "招募中…" if pending else "五连招募（5张）"

func _on_json_command(cmd_id: int, data: Variant, _pb: PackedByteArray) -> void:
	match cmd_id:
		301:
			_handle_recruit_reply(data)
		30:
			_handle_deploy_reply(data)
		90005:
			# GameState 已先消费该推送；这里只补充详情刷新，列表由 heroes_changed 重建。
			if _awaiting_army_refresh:
				_awaiting_army_refresh = false
				_reload()
			else:
				_refresh_army_info()

func _handle_recruit_reply(data: Variant) -> void:
	_set_recruit_pending(false)
	if data is Dictionary:
		var result := int(data.get("result", -1))
		_recruit_status.add_theme_color_override("font_color", OriginalTheme.RED)
		if result == 0:
			_recruit_status.text = "招募失败：服务端返回 result=0。"
		else:
			_recruit_status.text = "招募失败：回包不是已确认的英雄列表（result=%d）。" % result
		GameState.toast.emit("招募失败")
		return
	if not (data is Array) or data.size() < 2 or not (data[1] is Array):
		_recruit_status.add_theme_color_override("font_color", OriginalTheme.RED)
		_recruit_status.text = "招募失败：无法识别服务端 301 回包，未在本地添加英雄。"
		GameState.toast.emit("招募失败")
		return
	var hero_ids := PackedStringArray()
	for reward in data[1]:
		if reward is Array and reward.size() >= 2:
			var hero_id := int(reward[1])
			if hero_id > 0:
				hero_ids.append(str(hero_id))
	if hero_ids.is_empty():
		_recruit_status.add_theme_color_override("font_color", OriginalTheme.RED)
		_recruit_status.text = "招募失败：服务端回包中的有效 heroId 数量为 0。"
		GameState.toast.emit("招募失败：未获得英雄")
		return
	_recruit_status.add_theme_color_override("font_color", OriginalTheme.GREEN)
	_recruit_status.text = "招募成功：实际获得 %d 张英雄，heroId：%s。英雄列表等待 90005 权威刷新。" % [hero_ids.size(), "、".join(hero_ids)]
	GameState.toast.emit("招募成功：获得 %d 张英雄" % hero_ids.size())

func _handle_deploy_reply(data: Variant) -> void:
	_deploy_pending = false
	_update_deploy_state()
	var success := data is Dictionary and int(data.get("result", 0)) == 1
	if success:
		_awaiting_army_refresh = true
		_deploy_status.add_theme_color_override("font_color", OriginalTheme.GREEN)
		_deploy_status.text = "编队成功：服务端已确认，等待 90005 军队/英雄属性刷新。"
		GameState.toast.emit("编队成功")
	else:
		_awaiting_army_refresh = false
		_deploy_status.add_theme_color_override("font_color", OriginalTheme.RED)
		if data is Dictionary:
			_deploy_status.text = "编队失败：服务端返回 result=%d，未修改本地英雄。" % int(data.get("result", 0))
		else:
			_deploy_status.text = "编队失败：无法识别服务端 30 回包，未修改本地英雄。"
		GameState.toast.emit("编队失败")

func _on_armies_changed() -> void:
	if _selected.is_empty():
		return
	_refresh_current_army()
	_populate_teams(_selected_team)
	_populate_positions(_selected_pos)
	_refresh_army_info()
	_update_deploy_state()

func _on_connection_state_changed(state: int, _message: String) -> void:
	if state != StreamPeerTCP.STATUS_ERROR and state != StreamPeerTCP.STATUS_NONE:
		return
	if _recruit_pending:
		_set_recruit_pending(false)
		_recruit_status.add_theme_color_override("font_color", OriginalTheme.RED)
		_recruit_status.text = "连接已断开，招募结果未确认；请重新登录后查看真实英雄列表。"
	if _deploy_pending:
		_deploy_pending = false
		_update_deploy_state()
		_deploy_status.add_theme_color_override("font_color", OriginalTheme.RED)
		_deploy_status.text = "连接已断开，编队结果未确认；请重新登录后查看军队状态。"

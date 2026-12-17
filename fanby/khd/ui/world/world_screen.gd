class_name WorldScreen
extends Control
## 世界地图导航 + 真实地块详情/出征。静态地形来自 APK 同源数据，
## 归属、耐久、守军和军队只来自服务器回包与 90005。

var _map: Control
var _coord_x: LineEdit
var _coord_y: LineEdit
var _info: Label
var _army_status: Label
var _attack: Button
var _deploy: Button
var _reports: Button
var _guild_cities: Button
var _guild_city_rows: Array = []
var _regions: VBoxContainer
var _top_bar: MarginContainer
var _side: PanelContainer
var _bottom_card: PanelContainer
var _selected_cell := Vector2i(-1, -1)
var _pending_attack := false
var _field_reply_cell := Vector2i(-1, -1)
var _queued_field_cell := Vector2i(-1, -1)
var _field_timeout := 0.0

func _ready() -> void:
	set_anchors_and_offsets_preset(PRESET_FULL_RECT)
	mouse_filter = MOUSE_FILTER_STOP
	var bg := ColorRect.new()
	bg.color = Color("#111513")
	bg.set_anchors_and_offsets_preset(PRESET_FULL_RECT)
	bg.mouse_filter = MOUSE_FILTER_IGNORE
	add_child(bg)
	_map = Control.new()
	_map.set_script(load("res://ui/map/iso_map.gd"))
	_map.set_anchors_and_offsets_preset(PRESET_FULL_RECT)
	_map.set("mock_ownership", false)
	_map.tile_picked.connect(_on_picked)
	_map.tile_info_changed.connect(_on_tile_info_changed)
	_map.assault_done.connect(_on_army_event)
	add_child(_map)
	if Session.state == Session.State.IN_GAME:
		_map.call("bind_live_state")
	_build_top_bar()
	_build_regions()
	_build_bottom_card()
	Session.field_info_reply.connect(_on_field_info_reply)
	Session.march_reply.connect(_on_march_reply)
	Session.guild_city_list_reply.connect(_on_guild_city_list)
	GameState.armies_changed.connect(_refresh_army_status)
	_refresh_army_status()

func _build_top_bar() -> void:
	_top_bar = MarginContainer.new()
	_top_bar.set_anchors_and_offsets_preset(PRESET_TOP_WIDE)
	_top_bar.offset_left = Layout.content_left()
	_top_bar.offset_right = Layout.content_left() + Layout.content_width() - Layout.viewport_size.x
	_top_bar.offset_top = Layout.safe_top + Layout.s(16)
	_top_bar.offset_bottom = Layout.safe_top + Layout.s(104)
	_top_bar.add_theme_constant_override("margin_left", Layout.s(20))
	_top_bar.add_theme_constant_override("margin_right", Layout.s(20))
	add_child(_top_bar)
	var bar := OriginalTheme.panel(Color(0.045, 0.043, 0.035, 0.95))
	_top_bar.add_child(bar)
	var top := OriginalTheme.hbox(10)
	bar.add_child(top)
	top.add_child(OriginalTheme.label("世界地图", 28, OriginalTheme.GOLD))
	top.add_child(OriginalTheme.spacer())
	_coord_x = _line("X")
	_coord_y = _line("Y")
	top.add_child(_coord_x)
	top.add_child(_coord_y)
	var go := OriginalTheme.button("定位", 19)
	go.custom_minimum_size.x = Layout.s(84)
	go.pressed.connect(_goto_coord)
	top.add_child(go)
	var close := OriginalTheme.button("返回", 19, false)
	close.custom_minimum_size.x = Layout.s(84)
	close.pressed.connect(func(): UIRouter.back())
	top.add_child(close)

func _build_regions() -> void:
	_side = OriginalTheme.panel(Color(0.05, 0.05, 0.04, 0.94))
	_side.anchor_left = 0.0
	_side.anchor_right = 0.0
	_side.anchor_top = 0.0
	_side.anchor_bottom = 1.0
	_side.offset_left = Layout.content_left() + Layout.content_width() - Layout.s(300) - Layout.s(24)
	_side.offset_right = Layout.content_left() + Layout.content_width() - Layout.s(24)
	_side.offset_top = Layout.safe_top + Layout.s(132)
	_side.offset_bottom = -Layout.safe_bottom - Layout.s(250)
	add_child(_side)
	var box := OriginalTheme.vbox(10)
	_side.add_child(box)
	box.add_child(OriginalTheme.label("州域", 23, OriginalTheme.GOLD))
	var scroll := ScrollContainer.new()
	scroll.size_flags_vertical = SIZE_EXPAND_FILL
	scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	box.add_child(scroll)
	_regions = OriginalTheme.vbox(8)
	_regions.size_flags_horizontal = SIZE_EXPAND_FILL
	scroll.add_child(_regions)
	for region in _map.regions():
		var b := OriginalTheme.button(str(region["name"]), 18, false)
		b.custom_minimum_size.x = 0
		b.pressed.connect(func(): _center(region["cell"]))
		_regions.add_child(b)

func _build_bottom_card() -> void:
	_bottom_card = OriginalTheme.panel(Color(0.045, 0.043, 0.035, 0.97))
	_bottom_card.anchor_left = 0.0
	_bottom_card.anchor_right = 1.0
	_bottom_card.anchor_top = 1.0
	_bottom_card.anchor_bottom = 1.0
	_bottom_card.offset_left = Layout.content_left() + Layout.s(24)
	_bottom_card.offset_right = Layout.content_left() + Layout.content_width() - Layout.s(24) - Layout.viewport_size.x
	_bottom_card.offset_top = -Layout.safe_bottom - Layout.s(238)
	_bottom_card.offset_bottom = -Layout.safe_bottom - Layout.s(24)
	add_child(_bottom_card)
	var hbox := OriginalTheme.hbox(18)
	_bottom_card.add_child(hbox)
	var left := OriginalTheme.vbox(6)
	left.size_flags_horizontal = SIZE_EXPAND_FILL
	hbox.add_child(left)
	_info = OriginalTheme.label("选择地块查看真实归属与守军", 18, OriginalTheme.TEXT)
	_info.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	_info.size_flags_horizontal = SIZE_EXPAND_FILL
	_info.size_flags_vertical = SIZE_EXPAND_FILL
	left.add_child(_info)
	_army_status = OriginalTheme.label("", 15, OriginalTheme.GREEN)
	_army_status.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	left.add_child(_army_status)
	var actions := OriginalTheme.vbox(8)
	hbox.add_child(actions)
	_attack = OriginalTheme.button("出征", 20)
	_attack.custom_minimum_size = Vector2(Layout.s(160), Layout.s(58))
	_attack.pressed.connect(_on_attack)
	actions.add_child(_attack)
	_deploy = OriginalTheme.button("英雄编队", 17, false)
	_deploy.custom_minimum_size = Vector2(Layout.s(160), Layout.s(50))
	_deploy.pressed.connect(func(): UIRouter.open("res://ui/hero/hero_screen.tscn", {}, UIRouter.Layer.POPUP))
	actions.add_child(_deploy)
	_reports = OriginalTheme.button("战报", 17, false)
	_reports.custom_minimum_size = Vector2(Layout.s(160), Layout.s(46))
	_reports.pressed.connect(func(): UIRouter.open("res://ui/report/battle_report_screen.tscn", {}, UIRouter.Layer.POPUP))
	actions.add_child(_reports)
	_guild_cities = OriginalTheme.button("我方城池", 17, false)
	_guild_cities.custom_minimum_size = Vector2(Layout.s(160), Layout.s(46))
	_guild_cities.pressed.connect(_request_guild_cities)
	actions.add_child(_guild_cities)

func _line(placeholder: String) -> LineEdit:
	var e := LineEdit.new()
	e.placeholder_text = placeholder
	e.custom_minimum_size = Vector2(Layout.s(60), Layout.s(54))
	e.add_theme_font_size_override("font_size", OriginalTheme.font_size(20))
	return e

func _center(cell: Vector2i) -> void:
	if cell.x > 0:
		_map.set("_center_cell", cell)
		_map.call("_center_on", cell)
		_map.call("request_view", cell)

func _goto_coord() -> void:
	var x := int(_coord_x.text)
	var y := int(_coord_y.text)
	if x > 0 and y > 0:
		_center(Vector2i(x, y))
		_on_picked(Vector2i(x, y))

func _process(delta: float) -> void:
	if _field_reply_cell.x > 0:
		_field_timeout -= delta
		if _field_timeout <= 0.0:
			_field_reply_cell = Vector2i(-1, -1)
			if _queued_field_cell.x > 0 and Session.state == Session.State.IN_GAME and Net.connected:
				var next := _queued_field_cell
				_queued_field_cell = Vector2i(-1, -1)
				_request_field(next)


func _request_field(cell: Vector2i) -> void:
	if not Net.connected or Session.state != Session.State.IN_GAME:
		_field_reply_cell = Vector2i(-1, -1)
		return
	_field_reply_cell = cell
	_field_timeout = 2.0
	_map.call("request_field_info", cell)


func _on_picked(cell: Vector2i) -> void:
	_selected_cell = cell
	_map.selected = cell
	if _field_reply_cell.x > 0:
		_queued_field_cell = cell
	else:
		_request_field(cell)
	_render_info()

func _on_tile_info_changed(cell: Vector2i) -> void:
	if cell == _selected_cell:
		_render_info()

func _on_field_info_reply(data: Variant) -> void:
	var reply_cell := _field_reply_cell
	_field_reply_cell = Vector2i(-1, -1)
	if reply_cell.x >= 0:
		_map.call("apply_field_info", reply_cell, data)
	if _queued_field_cell.x > 0:
		var next := _queued_field_cell
		_queued_field_cell = Vector2i(-1, -1)
		_request_field(next)

func _render_info() -> void:
	if _selected_cell.x < 0:
		return
	var info: Dictionary = _map.call("info_of", _selected_cell)
	var yields: Dictionary = info.get("yield", {})
	var yield_text := "粮%d 木%d 石%d 铁%d/时" % [int(yields.get("粮", 0)), int(yields.get("木", 0)), int(yields.get("石", 0)), int(yields.get("铁", 0))]
	var durability := "—"
	if int(info.get("durability_max", 0)) > 0:
		durability = "%d/%d" % [int(info["durability"]), int(info["durability_max"])]
	var garrison := "待查询"
	var is_resource_node := int(info.get("res_type", 0)) > 0 or str(info.get("kind", "")) in ["资源地", "野外资源地"]
	if int(info.get("wid", 0)) > 0 and int(info.get("level", 0)) > 0 and is_resource_node:
		var defender_teams := [1, 1, 1, 1, 1, 2, 2, 2, 2]
		var lv_idx := clampi(int(info["level"]) - 1, 0, defender_teams.size() - 1)
		garrison = "Lv.%d 守军 %d 队（详情接口兵力 %d）" % [int(info["level"]), defender_teams[lv_idx], int(info.get("force", 0))]
	elif int(info.get("force_max", 0)) > 0:
		garrison = "%d/%d（主力守军队数）" % [int(info["force"]), int(info["force_max"])]
	elif int(info.get("force", 0)) > 0:
		garrison = str(int(info["force"]))
	_info.text = "(%d,%d) %s · %s Lv.%d · %s\n归属：%s ｜ 耐久：%s ｜ 守军：%s\n%s" % [
		_selected_cell.x, _selected_cell.y, info.get("name", ""), info.get("kind", ""),
		int(info.get("level", 0)), info.get("state", ""), info.get("owner_name", "—"),
		durability, garrison, yield_text,
	]
	var can_attack := bool(info.get("is_node", false)) and bool(info.get("occupiable", false))
	_attack.disabled = not can_attack or _pending_attack or Session.state != Session.State.IN_GAME
	_attack.text = "攻城出征中…" if _pending_attack and bool(info.get("is_npc_city", false)) else ("出征中…" if _pending_attack else ("攻城出征" if bool(info.get("is_npc_city", false)) else "出征"))
	_attack.tooltip_text = "" if can_attack else ("NPC 城池需加入公会且不属于己方公会；水域、山体、城墙码头和己方领地不可攻打")

func _on_attack() -> void:
	if _selected_cell.x < 0 or _pending_attack:
		return
	var info: Dictionary = _map.call("info_of", _selected_cell)
	if GameState.available_team() <= 0:
		GameState.toast.emit("没有空闲且已编队的队伍，请先在英雄页编组或等待返程")
		return
	var error: String = _map.call("request_attack", _selected_cell)
	if not error.is_empty():
		GameState.toast.emit(error)
		return
	_pending_attack = true
	_render_info()

func _on_march_reply(ok: bool, _data: Variant) -> void:
	_pending_attack = false
	_render_info()
	if ok:
		# 到达后由军队 state=1→4 再拉一次战报；这里先刷新城池耐久/归属。
		_request_field(_selected_cell)


func _request_guild_cities() -> void:
	if Session.request_guild_cities() != OK:
		GameState.toast.emit("尚未进入游戏，无法读取我方城池")
	else:
		_guild_cities.text = "读取中…"


func _on_guild_city_list(cities: Array) -> void:
	_guild_city_rows = cities
	_guild_cities.text = "我方城池(%d)" % cities.size()
	if cities.is_empty():
		GameState.toast.emit("我方公会尚未占领 NPC 城池；修复、驻防和放弃指令服务端暂未开放")
		return
	for child in _regions.get_children():
		if child.name == "guild_cities_header" or child.name.begins_with("guild_city_"):
			child.queue_free()
	var header := OriginalTheme.label("我方公会城池", 19, OriginalTheme.GOLD)
	header.name = "guild_cities_header"
	_regions.add_child(header)
	_regions.move_child(header, 0)
	var insert_at := 1
	for city in cities:
		var wid := int(city["wid"])
		var cell := Vector2i(wid / 10000, wid % 10000)
		var b := OriginalTheme.button("%s\n%s" % [String(city["name"]), "%d,%d" % [cell.x, cell.y]], 16, false)
		b.name = "guild_city_%d" % wid
		b.custom_minimum_size.y = Layout.s(62)
		b.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		b.pressed.connect(func():
			_center(cell)
			_on_picked(cell))
		_regions.add_child(b)
		_regions.move_child(b, insert_at)
		insert_at += 1
	GameState.toast.emit("我方城池 %d 座，已固定在州域列表顶部；点击定位查看真实耐久" % cities.size())

func _on_army_event(ok: bool, text: String) -> void:
	GameState.toast.emit(text)

func _refresh_army_status() -> void:
	if is_instance_valid(_army_status):
		_army_status.text = str(_map.call("army_status_text"))

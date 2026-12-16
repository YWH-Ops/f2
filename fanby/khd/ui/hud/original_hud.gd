class_name OriginalHUD
extends Control
## 原版 MainTop/MainBtm 的 640 布局按 1.6875 倍放入 1080 宽的安全内容区。
## 长屏多出的高度交给中间地图；顶/底栏分别吸附安全区。

const TOP_SCENE_PATH := "res://scenes/panel/Layer_MainTopInterface.tscn"
const BOTTOM_SCENE_PATH := "res://scenes/panel/Layer_MainBtmInterface.tscn"

var top: Control
var bottom: Control
var world: Control
var toast_label: Label
var _toast_until: float = 0.0
var _expanded := false

func _ready() -> void:
	set_anchors_and_offsets_preset(PRESET_FULL_RECT)
	mouse_filter = MOUSE_FILTER_IGNORE
	_build_world()
	_build_top()
	_build_bottom()
	_build_toast()
	GameState.user_changed.connect(_refresh_user)
	GameState.resources_changed.connect(_refresh_resources)
	GameState.tasks_changed.connect(_refresh_tasks)
	GameState.toast.connect(show_toast)
	Layout.viewport_changed.connect(func(_s): _layout_chrome())
	_refresh_user()
	_refresh_resources()
	_refresh_tasks()
	_layout_chrome()

func _build_world() -> void:
	world = Control.new()
	world.name = "WorldLayer"
	world.set_anchors_and_offsets_preset(PRESET_FULL_RECT)
	world.mouse_filter = MOUSE_FILTER_STOP
	add_child(world)
	var map := Control.new()
	map.name = "IsoMap"
	map.set_script(load("res://ui/map/iso_map.gd"))
	map.set_anchors_and_offsets_preset(PRESET_FULL_RECT)
	# 第一阶段不把本地虚构势力/军队当成服务器状态。
	map.set("mock_ownership", false)
	world.add_child(map)

func _build_top() -> void:
	if not ResourceLoader.exists(TOP_SCENE_PATH):
		push_error("原版顶栏场景不存在：" + TOP_SCENE_PATH)
		return
	var scene: Resource = load(TOP_SCENE_PATH)
	if scene == null:
		push_error("原版顶栏加载失败（可能缺图）：" + TOP_SCENE_PATH)
		return
	top = scene.instantiate()
	top.name = "MainTop"
	top.mouse_filter = MOUSE_FILTER_IGNORE
	add_child(top)
	# 旧转换场景的英文标签位置窄且相互重叠；保留美术节点，统一用中文覆盖层。
	for old_label in top.find_children("*", "Label", true, false):
		(old_label as Label).visible = false
	_chrome_label(top, "hud_name", "", Vector2(96, 4), Vector2(190, 30), 17, OriginalTheme.TEXT)
	_chrome_label(top, "hud_fame", "", Vector2(20, 31), Vector2(218, 28), 14, OriginalTheme.TEXT_DIM)
	_chrome_label(top, "hud_power", "", Vector2(228, 4), Vector2(150, 28), 15, OriginalTheme.GOLD)
	_chrome_label(top, "hud_level", "", Vector2(228, 30), Vector2(150, 28), 15, OriginalTheme.TEXT)
	_chrome_label(top, "hud_clock", "", Vector2(492, 31), Vector2(130, 28), 15, OriginalTheme.TEXT, HORIZONTAL_ALIGNMENT_RIGHT)
	for slot in ["panel_1", "panel_2", "panel_3", "panel_4"]:
		var panel := top.get_node_or_null("panel_res/" + slot) as Control
		if panel:
			_chrome_label(panel, "hud_res_title", "", Vector2(39, 1), Vector2(119, 24), 12, OriginalTheme.GOLD)
			_chrome_label(panel, "hud_res_value", "", Vector2(37, 23), Vector2(123, 27), 13, OriginalTheme.TEXT)
	var money_panel := top.get_node_or_null("panel_money") as Control
	if money_panel:
		_chrome_label(money_panel, "hud_money", "", Vector2(54, 5), Vector2(91, 28), 13, OriginalTheme.TEXT)
		_chrome_label(money_panel, "hud_diamond", "", Vector2(143, 5), Vector2(70, 28), 13, OriginalTheme.TEXT)
	_bind_button(top, "panel_money/btn_plus", func(): show_toast("充值将在商城阶段接入"))

func _build_bottom() -> void:
	if not ResourceLoader.exists(BOTTOM_SCENE_PATH):
		push_error("原版底栏场景不存在：" + BOTTOM_SCENE_PATH)
		return
	var scene: Resource = load(BOTTOM_SCENE_PATH)
	if scene == null:
		push_error("原版底栏加载失败（可能缺图）：" + BOTTOM_SCENE_PATH)
		return
	bottom = scene.instantiate()
	bottom.name = "MainBottom"
	bottom.mouse_filter = MOUSE_FILTER_IGNORE
	add_child(bottom)
	var tips := bottom.get_node_or_null("panel_task_tips") as Control
	if tips:
		var old_desc := _bind_label(tips, "lbl_desc")
		var old_status := _bind_label(tips, "lbl_status")
		if old_desc:
			old_desc.visible = false
		if old_status:
			old_status.visible = false
		_chrome_label(tips, "hud_task_name", "", Vector2(74, 3), Vector2(196, 25), 13, OriginalTheme.TEXT)
		_chrome_label(tips, "hud_task_status", "", Vector2(74, 26), Vector2(196, 20), 11, OriginalTheme.GREEN)
	_bind_button(bottom, "panelBtm/btn_quest", func(): UIRouter.open("res://ui/task/task_screen.tscn", {}, UIRouter.Layer.POPUP))
	_bind_button(bottom, "panelBtm/btn_opt_1", func(): UIRouter.open("res://ui/hero/hero_screen.tscn", {}, UIRouter.Layer.POPUP))
	_bind_button(bottom, "panelBtm/btn_opt_2", func(): show_toast("技能系统将在英雄深度阶段开放"))
	_bind_button(bottom, "panelBtm/btn_opt_3", func(): show_toast("主城经营将在阶段 2 开放"))
	_bind_button(bottom, "panelBtm/btn_summon", func(): UIRouter.open("res://ui/hero/hero_screen.tscn", {}, UIRouter.Layer.POPUP))
	_bind_button(bottom, "panelBtm/btn_unfold", _toggle_more)
	_bind_button(bottom, "panelBtm/panelOptPop/btn_opt_12", func(): show_toast("商城订单将在支付阶段开放"))
	_bind_button(bottom, "panelBtm/panelOptPop/btn_opt_4", func(): show_toast("联盟系统尚未开放"))
	_bind_button(bottom, "panelBtm/panelOptPop/btn_opt_8", func(): show_toast("排行榜尚未开放"))
	_bind_button(bottom, "panelBtm/panelOptPop/btn_opt_9", func(): UIRouter.open("res://ui/world/world_screen.tscn", {}, UIRouter.Layer.POPUP))
	_bind_button(bottom, "panelBtm/panelOptPop/btn_opt_10", _show_settings)
	_bind_button(bottom, "panel_task_tips/panelTouch", func(): UIRouter.open("res://ui/task/task_screen.tscn", {}, UIRouter.Layer.POPUP))
	_bind_button(bottom, "panelChat/btn_chat", func(): show_toast("聊天将在地图与社交阶段开放"))
	_bind_button(bottom, "panel_coord/btn_coord", func(): UIRouter.open("res://ui/world/world_screen.tscn", {}, UIRouter.Layer.POPUP))
	_build_report_entry()
	var labels := {
		"panelBtm/btn_quest/lbl_quest": "任务",
		"panelBtm/btn_opt_1/lbl_opt_1": "英雄",
		"panelBtm/btn_opt_2/lbl_opt_2": "技能",
		"panelBtm/btn_opt_3/lbl_opt_3": "主城",
		"panelBtm/btn_summon/lbl_summon": "招募",
	}
	for path in labels:
		var label := _bind_label(bottom, path)
		if label:
			label.text = labels[path]

func _build_report_entry() -> void:
	if top == null:
		return
	var button := OriginalTheme.button("战报", 18, true)
	button.name = "hud_reports"
	button.position = Vector2(500, 72)
	button.size = Vector2(116, 44)
	button.pressed.connect(func():
		UIRouter.open("res://ui/report/battle_report_screen.tscn", {}, UIRouter.Layer.POPUP))
	top.add_child(button)


func _chrome_label(parent: Control, node_name: String, text: String, pos: Vector2, size: Vector2, font_size: int, color: Color, align: HorizontalAlignment = HORIZONTAL_ALIGNMENT_LEFT) -> Label:
	var label := Label.new()
	label.name = node_name
	label.position = pos
	label.size = size
	label.text = text
	label.mouse_filter = MOUSE_FILTER_IGNORE
	# 这些节点位于已按 ORIGINAL_SCALE 缩放的 640 设计空间，字号不能再乘 UI 缩放。
	label.add_theme_font_size_override("font_size", font_size)
	label.add_theme_color_override("font_color", color)
	label.clip_text = true
	label.horizontal_alignment = align
	label.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	parent.add_child(label)
	return label

func _bind_label(root: Control, path: String) -> Label:
	if root == null:
		return null
	var n := root.get_node_or_null(path)
	if n is Label:
		(n as Label).mouse_filter = MOUSE_FILTER_IGNORE
		return n
	return null

func _bind_button(root: Control, path: String, callback: Callable) -> Button:
	if root == null:
		return null
	var n := root.get_node_or_null(path)
	if n is Button:
		var b := n as Button
		b.mouse_filter = MOUSE_FILTER_STOP
		# 原转换场景没有主题字体；1080 基准下统一提高可读性。
		b.add_theme_font_size_override("font_size", OriginalTheme.font_size(18))
		b.pressed.connect(callback)
		return b
	# 有些原版可点击区域是 Panel/Control，用透明 Button 覆盖，保留原视觉。
	if n is Control:
		var c := n as Control
		var b := Button.new()
		b.flat = true
		b.text = ""
		b.mouse_filter = MOUSE_FILTER_STOP
		b.set_anchors_and_offsets_preset(PRESET_FULL_RECT)
		c.add_child(b)
		b.pressed.connect(callback)
		return b
	push_warning("HUD 节点不存在：" + path)
	return null

func _layout_chrome() -> void:
	if top == null or bottom == null:
		return
	var scale := minf(Layout.ORIGINAL_SCALE, Layout.MAX_CONTENT_WIDTH / 640.0)
	var content_w := 640.0 * scale
	var x := Layout.content_left() + (Layout.content_width() - content_w) * 0.5
	var top_y := Layout.s(8) + Layout.s(Layout.safe_top) / scale
	# 直接用像素，避免把已经是逻辑像素的安全区再次缩放。
	top_y = Layout.s(8) + Layout.safe_top
	# 顶层场景根节点为 Control；显式设置尺寸后再缩放，避免旧 anchor 把宽度拉成 1280。
	top.position = Vector2(x, top_y)
	top.size = Vector2(640, 180)
	top.scale = Vector2(scale, scale)
	bottom.position = Vector2(x, Layout.viewport_size.y - 220.0 * scale - Layout.safe_bottom)
	bottom.size = Vector2(640, 220)
	bottom.scale = Vector2(scale, scale)
	var pop := bottom.get_node_or_null("panelBtm/panelOptPop") as Control
	if pop:
		pop.visible = _expanded
		# 收起更多菜单，避免遮挡任务和英雄主按钮。
		if not _expanded:
			pop.modulate.a = 1.0
	# 让中间地图不被底栏完全遮住，但仍可延伸到 chrome 后方。
	world.offset_top = Layout.s(120) + Layout.safe_top
	world.offset_bottom = -Layout.s(150) - Layout.safe_bottom
	world.offset_left = 0
	world.offset_right = Layout.viewport_size.x
	if toast_label:
		toast_label.position = Vector2(Layout.content_left(), Layout.viewport_size.y * 0.68)
		toast_label.size = Vector2(Layout.content_width(), Layout.s(64))

func _process(delta: float) -> void:
	if toast_label and toast_label.visible and Time.get_ticks_msec() > _toast_until:
		toast_label.visible = false

func _refresh_user() -> void:
	if top == null:
		return
	var name_label := top.get_node_or_null("hud_name") as Label
	if name_label:
		name_label.text = GameState.player_name()
	var fame := top.get_node_or_null("hud_fame") as Label
	if fame:
		var r := GameState.renown()
		fame.text = "声望 %d / %d" % [r[0], r[1]]
	var power := top.get_node_or_null("hud_power") as Label
	if power:
		power.text = "战力 %s" % _compact(GameState.player_power())
	var level := top.get_node_or_null("hud_level") as Label
	if level:
		level.text = "主城 Lv.%d" % GameState.player_level()
	var clock_label := top.get_node_or_null("hud_clock") as Label
	if clock_label:
		var clock := Time.get_time_dict_from_system()
		clock_label.text = "%02d:%02d" % [clock.hour, clock.minute]
	var diamond := top.get_node_or_null("panel_money/hud_diamond") as Label
	if diamond:
		diamond.text = _compact(GameState.diamond())
	var money := top.get_node_or_null("panel_money/hud_money") as Label
	if money:
		money.text = _compact(GameState.money())

func _refresh_resources() -> void:
	if top == null:
		return
	var slots := {"panel_1": ["wood", "木材"], "panel_3": ["iron", "铁"], "panel_2": ["stone", "石头"], "panel_4": ["food", "粮食"]}
	for slot: String in slots:
		var resource_name: String = slots[slot][0]
		var title := top.get_node_or_null("panel_res/%s/hud_res_title" % slot) as Label
		var value := top.get_node_or_null("panel_res/%s/hud_res_value" % slot) as Label
		var data: Dictionary = GameState.resources[resource_name]
		if title:
			title.text = "%s  +%d/h" % [slots[slot][1], int(data.get("add", 0))]
		if value:
			value.text = "%s / %s" % [_compact(int(data.get("cur", 0))), _compact(int(data.get("max", 0)))]

func _refresh_tasks() -> void:
	if bottom == null:
		return
	var row := GameState.first_current_task()
	var desc := bottom.get_node_or_null("panel_task_tips/hud_task_name") as Label
	var status := bottom.get_node_or_null("panel_task_tips/hud_task_status") as Label
	if desc:
		desc.text = str(row.get("name", "暂无任务"))
	if status:
		var progress_rows: PackedStringArray = row.get("progress_rows", PackedStringArray())
		var state := "可领取" if row.get("completed", false) else "进行中"
		status.text = state + (" · " + "；".join(progress_rows) if not progress_rows.is_empty() else "")
	var badge := _bind_label(bottom, "panelBtm/btn_quest/imgNotice/lbl_num")
	if badge:
		var claimable := 0
		for task in GameState.task_rows():
			if task["completed"]:
				claimable += 1
		badge.text = str(claimable)
		badge.visible = claimable > 0

func _toggle_more() -> void:
	if bottom == null:
		return
	_expanded = not _expanded
	var pop := bottom.get_node_or_null("panelBtm/panelOptPop") as Control
	if pop:
		pop.visible = _expanded

func _show_settings() -> void:
	UIRouter.open("res://ui/settings/settings_screen.tscn", {}, UIRouter.Layer.POPUP)

func show_toast(message: String) -> void:
	if toast_label == null:
		return
	toast_label.text = message
	toast_label.visible = true
	_toast_until = Time.get_ticks_msec() + 2600

func _build_toast() -> void:
	toast_label = OriginalTheme.label("", 22, Color.WHITE)
	toast_label.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	toast_label.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	toast_label.add_theme_color_override("font_shadow_color", Color.BLACK)
	toast_label.add_theme_constant_override("shadow_offset_x", 2)
	toast_label.add_theme_constant_override("shadow_offset_y", 2)
	toast_label.mouse_filter = MOUSE_FILTER_IGNORE
	add_child(toast_label)
	toast_label.visible = false

func _compact(v: int) -> String:
	if v >= 100000000:
		return "%.1f亿" % (float(v) / 100000000.0)
	if v >= 10000:
		return "%.1f万" % (float(v) / 10000.0)
	return str(v)

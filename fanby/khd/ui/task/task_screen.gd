class_name TaskScreen
extends Control
## 任务总览 + 详情。第一阶段支持领奖和 task_jump 的地图/主城基础跳转。

var _list: VBoxContainer
var _scroll: ScrollContainer
var _detail: PanelContainer
var _detail_title: Label
var _detail_desc: Label
var _detail_progress: Label
var _detail_reward: Label
var _detail_action: Button
var _selected: Dictionary = {}
var _status: Label

func _ready() -> void:
	set_anchors_and_offsets_preset(PRESET_FULL_RECT)
	mouse_filter = MOUSE_FILTER_STOP
	var dim := ColorRect.new()
	dim.color = Color(0, 0, 0, 0.62)
	dim.set_anchors_and_offsets_preset(PRESET_FULL_RECT)
	dim.gui_input.connect(func(e):
		if e is InputEventMouseButton and e.pressed:
			UIRouter.back())
	add_child(dim)
	var margin := MarginContainer.new()
	margin.set_anchors_and_offsets_preset(PRESET_FULL_RECT)
	var m := Layout.s(48)
	margin.offset_left = Layout.content_left() + m
	margin.offset_right = Layout.content_left() + Layout.content_width() - m - Layout.viewport_size.x
	margin.offset_top = Layout.safe_top + Layout.s(70)
	margin.offset_bottom = -Layout.safe_bottom - Layout.s(70)
	add_child(margin)
	var card := OriginalTheme.panel(Color(0.055, 0.05, 0.043, 0.99))
	margin.add_child(card)
	var root := OriginalTheme.vbox(14)
	card.add_child(root)
	var header := OriginalTheme.hbox(16)
	root.add_child(header)
	header.add_child(OriginalTheme.label("任务", 32, OriginalTheme.GOLD))
	_status = OriginalTheme.label("", 18, OriginalTheme.TEXT_DIM)
	header.add_child(_status)
	header.add_child(OriginalTheme.spacer())
	var close := OriginalTheme.button("关闭", 20, false)
	close.custom_minimum_size.x = Layout.s(84)
	close.pressed.connect(func(): UIRouter.back())
	header.add_child(close)
	var content := HBoxContainer.new()
	content.add_theme_constant_override("separation", Layout.s(18))
	content.size_flags_vertical = SIZE_EXPAND_FILL
	root.add_child(content)
	_scroll = ScrollContainer.new()
	_scroll.custom_minimum_size.x = 0
	_scroll.size_flags_horizontal = SIZE_EXPAND_FILL
	_scroll.size_flags_stretch_ratio = 1.25
	_scroll.size_flags_vertical = SIZE_EXPAND_FILL
	_scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	content.add_child(_scroll)
	_list = OriginalTheme.vbox(10)
	_list.size_flags_horizontal = SIZE_EXPAND_FILL
	_scroll.add_child(_list)
	_build_detail(content)
	GameState.tasks_changed.connect(_reload)
	Session.task_reply.connect(_on_task_reply)
	_reload()

func _build_detail(parent: HBoxContainer) -> void:
	_detail = OriginalTheme.panel(Color(0.09, 0.078, 0.06, 1))
	_detail.custom_minimum_size.x = 0
	_detail.size_flags_horizontal = SIZE_EXPAND_FILL
	_detail.size_flags_stretch_ratio = 1.0
	_detail.size_flags_vertical = SIZE_EXPAND_FILL
	parent.add_child(_detail)
	var box := OriginalTheme.vbox(16)
	_detail.add_child(box)
	_detail_title = OriginalTheme.label("选择任务", 27, OriginalTheme.GOLD)
	_detail_title.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	_detail_title.size_flags_horizontal = SIZE_EXPAND_FILL
	box.add_child(_detail_title)
	_detail_progress = OriginalTheme.label("", 20, OriginalTheme.GREEN)
	_detail_progress.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	_detail_progress.size_flags_horizontal = SIZE_EXPAND_FILL
	box.add_child(_detail_progress)
	_detail_desc = OriginalTheme.label("", 19, OriginalTheme.TEXT)
	_detail_desc.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	_detail_desc.size_flags_vertical = SIZE_EXPAND_FILL
	_detail_desc.size_flags_horizontal = SIZE_EXPAND_FILL
	box.add_child(_detail_desc)
	_detail_reward = OriginalTheme.label("", 18, OriginalTheme.TEXT_DIM)
	_detail_reward.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	_detail_reward.size_flags_horizontal = SIZE_EXPAND_FILL
	box.add_child(_detail_reward)
	_detail_action = OriginalTheme.button("前往", 22)
	_detail_action.custom_minimum_size.x = Layout.s(120)
	_detail_action.pressed.connect(_on_action)
	box.add_child(_detail_action)

func _reload() -> void:
	if not is_instance_valid(_list):
		return
	for c in _list.get_children():
		c.queue_free()
	var rows := GameState.task_rows()
	_status.text = "%d 项进行中" % rows.size()
	if rows.is_empty():
		var empty := OriginalTheme.label("暂无任务数据。\n请确认已登录并收到 90005 的 Tb_task 表行。", 20, OriginalTheme.TEXT_DIM)
		empty.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		_list.add_child(empty)
	else:
		for task in rows:
			var row := preload("res://ui/task/task_row.gd").new()
			row.open_requested.connect(_show_detail)
			row.action_requested.connect(_on_row_action)
			_list.add_child(row)
			row.bind(task)
	if not _selected.is_empty():
		var refreshed := GameState.task_by_id(int(_selected.get("task_id", 0)))
		if not refreshed.is_empty():
			_show_detail(refreshed)
		elif not rows.is_empty():
			_show_detail(rows[0])
	elif not rows.is_empty():
		var preferred: Dictionary = rows[0]
		for task in rows:
			if bool(task.get("completed", false)):
				preferred = task
				break
		_show_detail(preferred)

func _show_detail(task: Dictionary) -> void:
	_selected = task
	_detail_title.text = str(task.get("name", ""))
	_detail_desc.text = str(task.get("desc", ""))
	var progress_rows: PackedStringArray = task.get("progress_rows", PackedStringArray())
	_detail_progress.text = "目标：%s\n进度：%s" % [task.get("target", ""), "；".join(progress_rows)]
	_detail_reward.text = "奖励：" + _format_rewards(str(task.get("rewards", "")))
	var completed: bool = bool(task.get("completed", false))
	_detail_action.text = "领取奖励" if completed else "前往"
	_detail_action.disabled = false

func _on_row_action(task: Dictionary) -> void:
	_show_detail(task)
	_on_action()

func _on_action() -> void:
	if _selected.is_empty():
		return
	var task_id: int = int(_selected["task_id"])
	if bool(_selected.get("completed", false)):
		_detail_action.disabled = true
		_detail_action.text = "领取中…"
		Session.request_task_reward(task_id)
	else:
		_jump_to_task(task_id)

func _on_task_reply(data: Variant) -> void:
	if not is_instance_valid(_detail_action):
		return
	_detail_action.disabled = false
	_detail_action.text = "领取奖励" if bool(_selected.get("completed", false)) else "前往"
	if data is Array and not data.is_empty() and int(data[0]) > 0:
		_selected = {}

func _jump_to_task(task_id: int) -> void:
	var jump := Tables.row("task_jump", task_id)
	var behavior: int = int(jump.get("behavior", 0))
	var target: int = int(jump.get("target_id", 0))
	# 已确认的 behavior 映射先覆盖地图/主城；其余不假装成功。
	match behavior:
		14:
			UIRouter.back()
			if target > 0:
				GameState.toast.emit("引导前往系统 %d（目标 %d）" % [behavior, target])
		15, 38, 43:
			UIRouter.back()
			UIRouter.open("res://ui/world/world_screen.tscn", {"task_id": task_id, "target": target}, UIRouter.Layer.POPUP)
		_:
			GameState.toast.emit("任务 %d 的跳转 behavior=%d 尚待接入" % [task_id, behavior])

func _format_rewards(raw: String) -> String:
	var names := {"1": "木材", "2": "石头", "3": "铁", "4": "粮食", "5": "金币", "11": "声望"}
	var out: PackedStringArray = []
	for segment in raw.split(";", false):
		var kv := segment.split(",")
		if kv.size() >= 2:
			out.append("%s×%s" % [names.get(kv[0], "道具" + kv[0]), kv[1]])
	return "，".join(out)

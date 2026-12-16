class_name TaskRow
extends Control
## 612×100 原版任务行的 1080 级实现；由列表复用/重建。

signal open_requested(task: Dictionary)
signal action_requested(task: Dictionary)

var task: Dictionary = {}
var _title: Label
var _progress: Label
var _action: Button
var _state: Label

func _ready() -> void:
	custom_minimum_size = Vector2(Layout.s(250), Layout.s(112))
	clip_contents = true
	mouse_filter = MOUSE_FILTER_STOP
	var bg := PanelContainer.new()
	bg.set_anchors_and_offsets_preset(PRESET_FULL_RECT)
	bg.mouse_filter = MOUSE_FILTER_IGNORE
	var sb: StyleBox = StyleBoxTexture.new()
	var tex := Assets.frame("Main_UI_Frame_New", "K_Login_01.png")
	if tex and sb is StyleBoxTexture:
		var texture_box := sb as StyleBoxTexture
		texture_box.texture = tex
		texture_box.texture_margin_left = 18
		texture_box.texture_margin_right = 18
		texture_box.texture_margin_top = 16
		texture_box.texture_margin_bottom = 16
	else:
		var flat := StyleBoxFlat.new()
		flat.bg_color = Color(0.09, 0.075, 0.055, 0.96)
		flat.border_color = OriginalTheme.GOLD_DARK
		flat.set_border_width_all(1)
		sb = flat
	bg.add_theme_stylebox_override("panel", sb)
	add_child(bg)
	var margin := MarginContainer.new()
	margin.set_anchors_and_offsets_preset(PRESET_FULL_RECT)
	margin.add_theme_constant_override("margin_left", Layout.s(24))
	margin.add_theme_constant_override("margin_right", Layout.s(18))
	margin.add_theme_constant_override("margin_top", Layout.s(12))
	margin.add_theme_constant_override("margin_bottom", Layout.s(12))
	margin.mouse_filter = MOUSE_FILTER_IGNORE
	add_child(margin)
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", Layout.s(16))
	row.mouse_filter = MOUSE_FILTER_IGNORE
	margin.add_child(row)
	var icon := TextureRect.new()
	icon.custom_minimum_size = Vector2(Layout.s(52), Layout.s(52))
	icon.texture = Assets.frame("Main_UI_Icons", "icon_task.png")
	icon.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	icon.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
	icon.mouse_filter = MOUSE_FILTER_IGNORE
	row.add_child(icon)
	var col := OriginalTheme.vbox(8)
	col.size_flags_horizontal = SIZE_EXPAND_FILL
	col.size_flags_stretch_ratio = 1.0
	col.custom_minimum_size.x = 0
	col.mouse_filter = MOUSE_FILTER_IGNORE
	row.add_child(col)
	var title_line := OriginalTheme.hbox(8)
	title_line.mouse_filter = MOUSE_FILTER_IGNORE
	col.add_child(title_line)
	_title = OriginalTheme.label("", 22, OriginalTheme.GOLD)
	_title.mouse_filter = MOUSE_FILTER_IGNORE
	_title.autowrap_mode = TextServer.AUTOWRAP_OFF
	_title.clip_text = true
	_title.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	_title.custom_minimum_size.y = Layout.s(34)
	_title.size_flags_horizontal = SIZE_EXPAND_FILL
	title_line.add_child(_title)
	_state = OriginalTheme.label("", 15, OriginalTheme.GREEN)
	_state.mouse_filter = MOUSE_FILTER_IGNORE
	title_line.add_child(_state)
	var bottom_line := OriginalTheme.hbox(8)
	bottom_line.mouse_filter = MOUSE_FILTER_IGNORE
	col.add_child(bottom_line)
	_progress = OriginalTheme.label("", 16, OriginalTheme.TEXT_DIM)
	_progress.mouse_filter = MOUSE_FILTER_IGNORE
	_progress.autowrap_mode = TextServer.AUTOWRAP_OFF
	_progress.clip_text = true
	_progress.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	_progress.custom_minimum_size.y = Layout.s(30)
	_progress.size_flags_horizontal = SIZE_EXPAND_FILL
	_progress.size_flags_vertical = SIZE_SHRINK_CENTER
	bottom_line.add_child(_progress)
	_action = OriginalTheme.button("前往", 18)
	_action.custom_minimum_size = Vector2(Layout.s(104), Layout.s(48))
	_action.pressed.connect(func(): action_requested.emit(task))
	bottom_line.add_child(_action)
	gui_input.connect(_on_gui_input)

func bind(data: Dictionary) -> void:
	task = data
	if _title == null:
		await ready
	_title.text = str(data.get("name", data.get("task_id", "")))
	var progress_rows: PackedStringArray = data.get("progress_rows", PackedStringArray())
	var progress := ""
	if progress_rows.size() > 0:
		progress = "进度：" + " / ".join(progress_rows)
	else:
		progress = str(data.get("target", ""))
	_progress.text = progress
	var completed: bool = bool(data.get("completed", false))
	_state.text = "可领取" if completed else "进行中"
	_state.add_theme_color_override("font_color", OriginalTheme.GREEN if completed else OriginalTheme.TEXT_DIM)
	_action.text = "领取" if completed else "前往"

func _on_gui_input(event: InputEvent) -> void:
	if event is InputEventMouseButton and event.pressed and event.button_index == MOUSE_BUTTON_LEFT:
		open_requested.emit(task)

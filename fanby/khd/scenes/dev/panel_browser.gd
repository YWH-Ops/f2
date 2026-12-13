extends Control
## 面板浏览器（开发用）：1:1 浏览 scenes/panel 下全部 270 个面板。
##   godot --path <proj> res://scenes/dev/PanelBrowser.tscn [-- --from=res://scenes/preview]
## 操作：A/D 或 ←/→ 上一个/下一个，PgUp/PgDn 跳 10，R 重载，Esc 退出。

const PAGE := 10

var _names: PackedStringArray = []
var _idx := 0
var _current: Control
var _base := "res://scenes/panel"
var _label: Label


func _ready() -> void:
	for a in OS.get_cmdline_user_args():
		if a.begins_with("--from="):
			_base = a.substr(7)
	_scan()
	_build_ui()
	_show(0)


func _scan() -> void:
	var d := DirAccess.open(_base)
	if d == null:
		push_error("目录不存在：" + _base)
		return
	for f in d.get_files():
		if f.ends_with(".tscn"):
			_names.append(f.get_basename())
	_names.sort()


func _build_ui() -> void:
	var bar := ColorRect.new()
	bar.color = Color(0, 0, 0, 0.72)
	bar.anchor_left = 0.0
	bar.anchor_right = 1.0
	bar.anchor_top = 1.0
	bar.anchor_bottom = 1.0
	bar.offset_top = -54.0
	bar.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(bar)

	_label = Label.new()
	_label.anchor_top = 1.0
	_label.anchor_bottom = 1.0
	_label.anchor_right = 1.0
	_label.offset_top = -50.0
	_label.offset_bottom = -6.0
	_label.offset_left = 12.0
	_label.offset_right = -12.0
	_label.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	_label.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	_label.add_theme_font_size_override("font_size", 18)
	_label.add_theme_color_override("font_color", Color(1, 0.9, 0.6))
	_label.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(_label)

	for spec in [["prev", 12, 100], ["next", -112, 100]]:
		var b := Button.new()
		b.text = "‹" if spec[0] == "prev" else "›"
		b.anchor_top = 1.0
		b.anchor_bottom = 1.0
		b.offset_top = -50.0
		b.offset_bottom = -6.0
		b.offset_left = spec[1]
		b.offset_right = float(spec[1]) + float(spec[2])
		if spec[0] == "next":
			b.anchor_left = 1.0
			b.anchor_right = 1.0
		b.pressed.connect(_step.bind(-1 if spec[0] == "prev" else 1))
		add_child(b)


func _show(i: int) -> void:
	if _names.is_empty():
		_label.text = "没有面板：" + _base
		return
	_idx = wrapi(i, 0, _names.size())
	if _current:
		_current.queue_free()
		_current = null
	var path := _base.path_join("%s.tscn" % _names[_idx])
	var ps := load(path) as PackedScene
	if ps == null:
		_label.text = "%d/%d  ✗ 解析失败  %s" % [_idx + 1, _names.size(), _names[_idx]]
		return
	_current = ps.instantiate()
	_current.position = Vector2.ZERO
	add_child(_current)
	# 放在 Bg 之后、遮罩条之前，保证面板可见且不挡底部信息条
	move_child(_current, 1)
	_label.text = "%d/%d  %s" % [_idx + 1, _names.size(), _names[_idx]]
	print("[browser] ", _names[_idx])


func _step(d: int) -> void:
	_show(_idx + d)


func _unhandled_key_input(e: InputEvent) -> void:
	var k := e as InputEventKey
	if k == null or not k.pressed or k.echo:
		return
	match k.keycode:
		KEY_A, KEY_LEFT:
			_step(-1)
		KEY_D, KEY_RIGHT:
			_step(1)
		KEY_PAGEUP:
			_step(-PAGE)
		KEY_PAGEDOWN:
			_step(PAGE)
		KEY_R:
			_show(_idx)
		KEY_ESCAPE:
			get_tree().quit()

extends Control
## 旧面板过渡壳：把竖屏 640×1136 的老 Cocos 转换场景，等比缩放居中放进横屏画布，
## 黑底蒙层 + Esc 关闭。用于迁移期临时调起尚未重绘的面板。
##
## 用法：
##   var p := preload("res://ui/legacy/legacy_panel.gd").new()
##   p.panel_path = "res://scenes/panel/Layer_MailUI.tscn"
##   add_child(p)

@export var panel_path := ""
@export var dim_alpha := 0.62
@export var design_size := Vector2(640, 1136)


func _ready() -> void:
	mouse_filter = Control.MOUSE_FILTER_STOP
	set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)

	var dim := ColorRect.new()
	dim.color = Color(0, 0, 0, dim_alpha)
	dim.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	add_child(dim)

	if panel_path.is_empty() or not ResourceLoader.exists(panel_path):
		push_warning("legacy_panel: 路径无效 " + panel_path)
		return
	var ps := load(panel_path) as PackedScene
	if ps == null:
		push_warning("legacy_panel: 解析失败 " + panel_path)
		return

	var holder := Control.new()
	holder.size = design_size
	add_child(holder)
	holder.add_child(ps.instantiate())

	var vp := get_viewport_rect().size
	var s: float = minf(vp.y / design_size.y, vp.x / design_size.x)
	holder.scale = Vector2(s, s)
	holder.position = (vp - design_size * s) * 0.5


func _unhandled_key_input(e: InputEvent) -> void:
	var k := e as InputEventKey
	if k and k.pressed and k.keycode == KEY_ESCAPE:
		queue_free()

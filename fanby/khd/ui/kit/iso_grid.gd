extends Control
## 主城背景：渐变底 + 等距网格 + 中心柔光 + 领地菱形环。纯 _draw，无外部资源依赖。

@export var grid_step := 92.0
@export var line_color := Color(1, 1, 1, 0.045)
@export var glow_color := Color("#4a7bff")
@export var territory_color := Color("#f0c46b")

var _glow: GradientTexture2D


func _ready() -> void:
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	_glow = _make_radial()
	resized.connect(queue_redraw)


func _make_radial() -> GradientTexture2D:
	var g := Gradient.new()
	g.set_color(0, Color(1, 1, 1, 1.0))
	g.set_color(1, Color(1, 1, 1, 0.0))
	g.add_point(0.45, Color(1, 1, 1, 0.35))
	var t := GradientTexture2D.new()
	t.gradient = g
	t.fill = GradientTexture2D.FILL_RADIAL
	t.fill_from = Vector2(0.5, 0.5)
	t.fill_to = Vector2(1.0, 0.5)
	t.width = 256
	t.height = 256
	return t


func _center() -> Vector2:
	return Vector2(size.x * 0.5, size.y * 0.54)


func _draw() -> void:
	var r := size
	# 竖向渐变
	var steps := 24
	for i in steps:
		var t := float(i) / float(steps - 1)
		var c := Color("#0d1626").lerp(Color("#06080f"), t)
		draw_rect(Rect2(0, r.y * t, r.x, r.y / steps + 1.0), c)

	# 中心柔光（径向渐变贴图，无环带）
	if _glow:
		var c0 := _center()
		var rad := minf(r.x, r.y) * 0.95
		draw_texture_rect(_glow, Rect2(c0 - Vector2(rad, rad) * 0.5, Vector2(rad, rad)),
			false, Color(glow_color.r, glow_color.g, glow_color.b, 0.30))

	# 等距网格
	var step := grid_step
	var diag := r.x + r.y
	var n := int(diag / step) + 2
	for i in range(-n, n):
		var x0 := i * step
		draw_line(Vector2(x0, -step * 0.5), Vector2(x0 + diag * 0.5, -step * 0.5 + diag * 0.25), line_color, 1.0)
		draw_line(Vector2(x0, -step * 0.5), Vector2(x0 - diag * 0.5, -step * 0.5 + diag * 0.25), line_color, 1.0)

	# 领地菱形环（2:1 等距）
	var c := _center()
	for k: float in [1.0, 0.72, 0.46]:
		var hw: float = 330.0 * k
		var hh: float = 165.0 * k
		var pts := PackedVector2Array([
			c + Vector2(0, -hh), c + Vector2(hw, 0), c + Vector2(0, hh), c + Vector2(-hw, 0),
		])
		var a := 0.16 if k < 1.0 else 0.22
		draw_polyline(PackedVector2Array([pts[0], pts[1], pts[2], pts[3], pts[0]]),
			Color(territory_color.r, territory_color.g, territory_color.b, a), 2.0, true)
		# 四个角点
		for p in pts:
			draw_circle(p, 3.0, Color(territory_color.r, territory_color.g, territory_color.b, a * 1.6))

	# 中心城点
	draw_circle(c, 9.0, Color(territory_color.r, territory_color.g, territory_color.b, 0.95))
	draw_arc(c, 20.0, 0.0, TAU, 40, Color(territory_color.r, territory_color.g, territory_color.b, 0.35), 2.0)

	# 上下压暗，给 HUD 让位
	draw_rect(Rect2(0, 0, r.x, 140.0), Color(0, 0, 0, 0.30))
	draw_rect(Rect2(0, r.y - 150.0, r.x, 150.0), Color(0, 0, 0, 0.42))

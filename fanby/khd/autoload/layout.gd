extends Node
## 竖屏设计基准与安全区。
##
## 1080×1920 覆盖 16:9；更长的屏幕使用 expand 扩展逻辑高度，
## 不把 1920 高的设计整体拉伸。所有原版 640 坐标使用同一个 SCALE。

const DESIGN_WIDTH: float = 1080.0
const DESIGN_HEIGHT: float = 1920.0
const ORIGINAL_WIDTH: float = 640.0
const ORIGINAL_SCALE: float = DESIGN_WIDTH / ORIGINAL_WIDTH
## 内容最大宽度；平板/折叠屏展开时避免 UI 无限横向拉伸。
const MAX_CONTENT_WIDTH: float = 1280.0

var safe_top: float = 0.0
var safe_bottom: float = 0.0
var safe_left: float = 0.0
var safe_right: float = 0.0
var viewport_size: Vector2 = Vector2(DESIGN_WIDTH, DESIGN_HEIGHT)

func _ready() -> void:
	process_mode = Node.PROCESS_MODE_ALWAYS
	get_tree().root.size_changed.connect(_refresh)
	_refresh.call_deferred()

func _refresh() -> void:
	var root := get_tree().root
	viewport_size = Vector2(root.get_visible_rect().size)
	var insets := DisplayServer.get_display_safe_area()
	var screen_size := DisplayServer.screen_get_size()
	if screen_size.x <= 0 or screen_size.y <= 0 or insets.size.x <= 0 or insets.size.y <= 0:
		safe_top = 0.0
		safe_bottom = 0.0
		safe_left = 0.0
		safe_right = 0.0
	else:
		var sx: float = viewport_size.x / float(screen_size.x)
		var sy: float = viewport_size.y / float(screen_size.y)
		safe_left = maxf(0.0, float(insets.position.x) * sx)
		safe_right = maxf(0.0, float(screen_size.x - insets.end.x) * sx)
		# 竖屏 Godot 视口原点在左上，DisplayServer 安全区坐标通常也是左上。
		safe_top = maxf(0.0, float(insets.position.y) * sy)
		safe_bottom = maxf(0.0, float(screen_size.y - insets.end.y) * sy)
	safe_top = minf(safe_top, 120.0)
	safe_bottom = minf(safe_bottom, 120.0)
	viewport_changed.emit(viewport_size)

func s(v: float) -> float:
	return v * ORIGINAL_SCALE

func content_width() -> float:
	return minf(viewport_size.x, MAX_CONTENT_WIDTH)

func content_left() -> float:
	return (viewport_size.x - content_width()) * 0.5

## 将 640 宽的 Cocos 面板放入 1080 宽的设计坐标。
func original_position(pos: Vector2) -> Vector2:
	return Vector2(content_left(), 0.0) + pos * ORIGINAL_SCALE

func scaled(v: Vector2) -> Vector2:
	return v * ORIGINAL_SCALE

signal viewport_changed(size: Vector2)

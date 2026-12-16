class_name OriginalTheme
extends RefCounted
## 1080 级 UI 的统一字号、颜色与组件工厂。原版 640 设计字号乘 1.5，
## 避免直接把 24px 放大到 40.5px 后在长屏上显得过大。

const GOLD := Color("#d8b878")
const GOLD_DARK := Color("#7a5a2e")
const INK := Color("#17130f")
const TEXT := Color("#f2eadc")
const TEXT_DIM := Color("#c8bca8")
const GREEN := Color("#9bd47d")
const RED := Color("#e47d6d")
const BLUE := Color("#8fc7e8")

static func font_size(original: int) -> int:
	return roundi(float(original) * 1.5)

static func label(text: String, size: int = 24, color: Color = TEXT) -> Label:
	var l := Label.new()
	l.text = text
	l.add_theme_font_size_override("font_size", font_size(size))
	l.add_theme_color_override("font_color", color)
	l.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	return l

static func button(text: String, size: int = 24, primary: bool = true) -> Button:
	var b := Button.new()
	b.text = text
	b.custom_minimum_size = Vector2(Layout.s(176), Layout.s(58))
	b.add_theme_font_size_override("font_size", font_size(size))
	b.add_theme_color_override("font_color", TEXT if primary else TEXT_DIM)
	b.add_theme_color_override("font_hover_color", Color.WHITE)
	var normal := StyleBoxFlat.new()
	normal.bg_color = Color("#6d4b24") if primary else Color("#252321")
	normal.border_color = GOLD
	normal.set_border_width_all(2)
	normal.set_corner_radius_all(6)
	normal.content_margin_left = Layout.s(20)
	normal.content_margin_right = Layout.s(20)
	normal.content_margin_top = Layout.s(8)
	normal.content_margin_bottom = Layout.s(8)
	var pressed: StyleBoxFlat = normal.duplicate()
	pressed.bg_color = Color("#8b6331")
	var disabled: StyleBoxFlat = normal.duplicate()
	disabled.bg_color = Color("#35322d")
	disabled.border_color = Color("#6e6558")
	b.add_theme_stylebox_override("normal", normal)
	b.add_theme_stylebox_override("pressed", pressed)
	b.add_theme_stylebox_override("hover", pressed)
	b.add_theme_stylebox_override("disabled", disabled)
	return b

static func panel(color: Color = Color(0.075, 0.065, 0.055, 0.96)) -> PanelContainer:
	var p := PanelContainer.new()
	var sb := StyleBoxFlat.new()
	sb.bg_color = color
	sb.border_color = GOLD_DARK
	sb.set_border_width_all(2)
	sb.set_corner_radius_all(8)
	sb.content_margin_left = Layout.s(18)
	sb.content_margin_right = Layout.s(18)
	sb.content_margin_top = Layout.s(14)
	sb.content_margin_bottom = Layout.s(14)
	p.add_theme_stylebox_override("panel", sb)
	return p

static func vbox(separation: int = 12) -> VBoxContainer:
	var v := VBoxContainer.new()
	v.add_theme_constant_override("separation", separation)
	return v

static func hbox(separation: int = 12) -> HBoxContainer:
	var h := HBoxContainer.new()
	h.add_theme_constant_override("separation", separation)
	return h

static func spacer(horizontal: bool = true) -> Control:
	var c := Control.new()
	c.size_flags_horizontal = Control.SIZE_EXPAND_FILL if horizontal else 0
	c.size_flags_vertical = 0 if horizontal else Control.SIZE_EXPAND_FILL
	return c

static func texture_rect(tex: Texture2D, stretch: TextureRect.StretchMode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED) -> TextureRect:
	var t := TextureRect.new()
	t.texture = tex
	t.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	t.stretch_mode = stretch
	t.mouse_filter = Control.MOUSE_FILTER_IGNORE
	return t

@tool
class_name Kit
extends RefCounted
## 现代风格 UI 工具箱：设计令牌 + 常用构件。
## 所有面板统一走这里取色/取样式，避免每个面板各写一套 StyleBox。

# ---------------- 设计令牌 ----------------
# 取色来源：E:\zq\game_project\frontend_web\style.css + index.html 内联样式
const BG_0 := Color("#0d141a")      # 最底
const BG_1 := Color("#16202b")      # 渐变上端
const SURF := Color("#2c3e50")      # 卡片（web: #2c3e50）
const SURF_HI := Color("#34495e")   # 卡片高亮/按钮（web: #34495e）
const SURF_LO := Color("#22303d")   # 内凹
const STROKE := Color(0.50, 0.55, 0.55, 0.55)   # web 边框 #7f8c8d
const STROKE_HI := Color(0.75, 0.79, 0.79, 0.85)
const LINE := Color("#7f8c8d")                  # web 实线边框色

const TXT := Color("#ecf0f1")
const TXT_2 := Color("#bdc3c7")
const TXT_3 := Color("#95a5a6")

const GOLD := Color("#f1c40f")      # web 主金色
const GOLD_D := Color("#d35400")    # web 金色描边/铜
const CYAN := Color("#3498db")      # web 蓝
const GREEN := Color("#2ecc71")     # web 绿（产出/己方）
const BLUE := Color("#3498db")
const RED := Color("#e74c3c")       # web 红
const PURPLE := Color("#9b59b6")    # web 紫

const R_LG := 10                    # web 圆角 10（资源条/货币条）
const R_MD := 8
const R_SM := 5                     # web 圆角 5（信息面板/战力标签）


# ---------------- 样式 ----------------
static func sb(bg: Color, radius := R_MD, stroke := STROKE, stroke_w := 1, shadow := 0.0) -> StyleBoxFlat:
	var s := StyleBoxFlat.new()
	s.bg_color = bg
	s.corner_radius_top_left = radius
	s.corner_radius_top_right = radius
	s.corner_radius_bottom_left = radius
	s.corner_radius_bottom_right = radius
	s.border_color = stroke
	s.border_width_left = stroke_w
	s.border_width_top = stroke_w
	s.border_width_right = stroke_w
	s.border_width_bottom = stroke_w
	s.anti_aliasing = true
	if shadow > 0.0:
		s.shadow_color = Color(0, 0, 0, shadow)
		s.shadow_size = 14
		s.shadow_offset = Vector2(0, 4)
	return s


static func sb_flat(bg: Color, radius := R_MD) -> StyleBoxFlat:
	return sb(bg, radius, Color(0, 0, 0, 0), 0)


# ---------------- 文本 ----------------
static func lbl(text: String, size := 20, col := TXT, align := HORIZONTAL_ALIGNMENT_LEFT) -> Label:
	var l := Label.new()
	l.text = text
	l.horizontal_alignment = align
	l.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	l.add_theme_font_size_override("font_size", size)
	l.add_theme_color_override("font_color", col)
	return l


# ---------------- 容器 ----------------
static func hbox(sep := 10) -> HBoxContainer:
	var b := HBoxContainer.new()
	b.add_theme_constant_override("separation", sep)
	return b


static func vbox(sep := 6) -> VBoxContainer:
	var b := VBoxContainer.new()
	b.add_theme_constant_override("separation", sep)
	return b


static func card(bg := SURF, radius := R_MD, pad := 12, stroke := STROKE, shadow := 0.25, stroke_w := 1) -> PanelContainer:
	var p := PanelContainer.new()
	p.add_theme_stylebox_override("panel", sb(bg, radius, stroke, stroke_w, shadow))
	var m := MarginContainer.new()
	m.add_theme_constant_override("margin_left", pad)
	m.add_theme_constant_override("margin_top", pad)
	m.add_theme_constant_override("margin_right", pad)
	m.add_theme_constant_override("margin_bottom", pad)
	p.add_child(m)
	return p


## 取 card 的内层（往里加内容）
static func card_body(c: PanelContainer) -> MarginContainer:
	return c.get_child(0) as MarginContainer


# ---------------- 构件 ----------------
## 圆形/圆角色块徽标：中间一个字
static func badge(ch: String, col: Color, d := 32, font_size := 15) -> PanelContainer:
	var p := PanelContainer.new()
	p.custom_minimum_size = Vector2(d, d)
	p.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	p.size_flags_horizontal = Control.SIZE_SHRINK_CENTER
	p.add_theme_stylebox_override("panel", sb(col.darkened(0.55), int(d / 2.0), Color(col.r, col.g, col.b, 0.55), 1))
	var l := lbl(ch, font_size, col, HORIZONTAL_ALIGNMENT_CENTER)
	l.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	p.add_child(l)
	return p


## 资源/数值小条：徽标 + 数值 + 上限
static func stat_chip(ch: String, col: Color, value: String, sub := "") -> PanelContainer:
	var p := PanelContainer.new()
	p.custom_minimum_size = Vector2(0, 62)
	p.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	p.add_theme_stylebox_override("panel", sb(Color(SURF.r, SURF.g, SURF.b, 0.86), R_MD, STROKE, 1, 0.2))
	var m := MarginContainer.new()
	m.add_theme_constant_override("margin_left", 10)
	m.add_theme_constant_override("margin_right", 12)
	m.add_theme_constant_override("margin_top", 6)
	m.add_theme_constant_override("margin_bottom", 6)
	p.add_child(m)
	var row := hbox(8)
	row.alignment = BoxContainer.ALIGNMENT_CENTER
	m.add_child(row)
	row.add_child(badge(ch, col, 28, 14))
	var col_v := vbox(0)
	col_v.alignment = BoxContainer.ALIGNMENT_CENTER
	row.add_child(col_v)
	col_v.add_child(lbl(value, 17, TXT))
	if sub != "":
		col_v.add_child(lbl(sub, 11, TXT_3))
	return p


## 方形图标按钮（圆角 + 字）
static func sq_btn(ch: String, d := 46, bg := SURF_HI, col := TXT, font_size := 20) -> Button:
	var b := Button.new()
	b.text = ch
	b.custom_minimum_size = Vector2(d, d)
	b.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	b.focus_mode = Control.FOCUS_NONE
	b.add_theme_font_size_override("font_size", font_size)
	b.add_theme_color_override("font_color", col)
	b.add_theme_color_override("font_hover_color", Color.WHITE)
	b.add_theme_color_override("font_pressed_color", col)
	var r := int(d * 0.34)
	b.add_theme_stylebox_override("normal", sb(bg, r))
	b.add_theme_stylebox_override("hover", sb(bg.lightened(0.10), r, STROKE_HI, 1))
	b.add_theme_stylebox_override("pressed", sb(bg.darkened(0.16), r))
	b.add_theme_stylebox_override("focus", StyleBoxEmpty.new())
	return b


## 竖直图标+文字（侧栏/底栏用）
static func rail_item(ch: String, text: String, col := TXT_2, d := 48, font_size := 19) -> VBoxContainer:
	var v := vbox(3)
	v.add_child(sq_btn(ch, d, SURF, col, font_size))
	var l := lbl(text, 13, Color(TXT_3.r, TXT_3.g, TXT_3.b, 0.95), HORIZONTAL_ALIGNMENT_CENTER)
	v.add_child(l)
	return v


## 细分隔线
static func divider(vertical := true) -> ColorRect:
	var c := ColorRect.new()
	c.color = Color(1, 1, 1, 0.08)
	if vertical:
		c.custom_minimum_size = Vector2(1, 34)
	else:
		c.custom_minimum_size = Vector2(0, 1)
	return c


static func spacer(min_w := 0, stretch := 1.0) -> Control:
	var c := Control.new()
	c.custom_minimum_size = Vector2(min_w, 0)
	c.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	c.size_flags_stretch_ratio = stretch
	return c


## 纵向占位：把后面的内容压到底部（VBox 里用）
static func vspacer(min_h := 0) -> Control:
	var c := Control.new()
	c.custom_minimum_size = Vector2(0, min_h)
	c.size_flags_vertical = Control.SIZE_EXPAND_FILL
	return c


## 主行动按钮（金色实心）
static func primary(text: String, w := 160, h := 46) -> Button:
	var b := Button.new()
	b.text = text
	b.custom_minimum_size = Vector2(w, h)
	b.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	b.focus_mode = Control.FOCUS_NONE
	b.add_theme_font_size_override("font_size", 17)
	b.add_theme_color_override("font_color", BG_0)
	b.add_theme_color_override("font_hover_color", Color("#101828"))
	b.add_theme_stylebox_override("normal", sb(GOLD, int(h * 0.32)))
	b.add_theme_stylebox_override("hover", sb(GOLD.lightened(0.12), int(h * 0.32)))
	b.add_theme_stylebox_override("pressed", sb(GOLD.darkened(0.12), int(h * 0.32)))
	b.add_theme_stylebox_override("focus", StyleBoxEmpty.new())
	return b


## 次级按钮（描边）
static func ghost(text: String, w := 140, h := 46) -> Button:
	var b := Button.new()
	b.text = text
	b.custom_minimum_size = Vector2(w, h)
	b.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	b.focus_mode = Control.FOCUS_NONE
	b.add_theme_font_size_override("font_size", 16)
	b.add_theme_color_override("font_color", TXT_2)
	b.add_theme_color_override("font_hover_color", TXT)
	b.add_theme_stylebox_override("normal", sb(SURF_HI, int(h * 0.32), STROKE, 1))
	b.add_theme_stylebox_override("hover", sb(SURF_HI.lightened(0.08), int(h * 0.32), STROKE_HI, 1))
	b.add_theme_stylebox_override("pressed", sb(SURF_HI.darkened(0.12), int(h * 0.32)))
	b.add_theme_stylebox_override("focus", StyleBoxEmpty.new())
	return b


# ============ E:\zq 设计语言构件（web HUD 一比一对应） ============

## 半透明黑色胶囊条（web: #resources-panel / .top-right-currency）
static func pill(alpha := 0.6, radius := R_LG, h := 36) -> PanelContainer:
	var p := PanelContainer.new()
	p.add_theme_stylebox_override("panel", sb(Color(0, 0, 0, alpha), radius))
	p.custom_minimum_size = Vector2(0, h)
	return p


## 金色实心按钮（web: #bottom-left-menu .bottom-btn —— #f1c40f 底 + #d35400 细描边 + 深色字）
static func gold_btn(text: String, w := 80, h := 40, font_size := 16) -> Button:
	var b := Button.new()
	b.text = text
	b.custom_minimum_size = Vector2(w, h)
	b.focus_mode = Control.FOCUS_NONE
	b.add_theme_font_size_override("font_size", font_size)
	b.add_theme_color_override("font_color", SURF)
	b.add_theme_color_override("font_hover_color", Color("#1b2b38"))
	b.add_theme_color_override("font_pressed_color", Color("#1b2b38"))
	var r := 4
	b.add_theme_stylebox_override("normal", sb(GOLD, r, GOLD_D, 1))
	b.add_theme_stylebox_override("hover", sb(GOLD.lightened(0.10), r, GOLD_D, 2))
	b.add_theme_stylebox_override("pressed", sb(GOLD.darkened(0.10), r, GOLD_D, 2))
	b.add_theme_stylebox_override("focus", StyleBoxEmpty.new())
	return b


## 深底金框方钮（web: .top-right-btn）
static func board_btn(text: String, w := 58, h := 42, font_size := 18) -> Button:
	var b := Button.new()
	b.text = text
	b.custom_minimum_size = Vector2(w, h)
	b.focus_mode = Control.FOCUS_NONE
	b.add_theme_font_size_override("font_size", font_size)
	b.add_theme_color_override("font_color", GOLD)
	b.add_theme_color_override("font_hover_color", Color("#fff3b0"))
	b.add_theme_stylebox_override("normal", sb(Color(SURF.r, SURF.g, SURF.b, 0.9), 4, GOLD, 1))
	b.add_theme_stylebox_override("hover", sb(Color(SURF.r, SURF.g, SURF.b, 1.0), 4, GOLD, 1))
	b.add_theme_stylebox_override("pressed", sb(Color(SURF.r, SURF.g, SURF.b, 1.0), 4, GOLD_D, 1))
	b.add_theme_stylebox_override("focus", StyleBoxEmpty.new())
	return b


## 圆形小钮（web: #friends-btn / #mail-btn）
static func round_btn(text: String, d := 30, col := TXT, font_size := 15) -> Button:
	var b := Button.new()
	b.text = text
	b.custom_minimum_size = Vector2(d, d)
	b.focus_mode = Control.FOCUS_NONE
	b.add_theme_font_size_override("font_size", font_size)
	b.add_theme_color_override("font_color", col)
	b.add_theme_color_override("font_hover_color", Color.WHITE)
	var r := int(d / 2.0)
	b.add_theme_stylebox_override("normal", sb(Color(0, 0, 0, 0.35), r, Color(1, 1, 1, 0.25), 1))
	b.add_theme_stylebox_override("hover", sb(Color(0, 0, 0, 0.7), r, Color(1, 1, 1, 0.4), 1))
	b.add_theme_stylebox_override("pressed", sb(Color(0, 0, 0, 0.8), r, Color(1, 1, 1, 0.4), 1))
	b.add_theme_stylebox_override("focus", StyleBoxEmpty.new())
	return b


## 1px 分隔线（web: border-bottom: 1px solid #7f8c8d）
static func hairline(alpha := 0.85, vertical := false) -> ColorRect:
	var c := ColorRect.new()
	c.color = Color(LINE.r, LINE.g, LINE.b, alpha)
	if vertical:
		c.custom_minimum_size = Vector2(1, 0)
	else:
		c.custom_minimum_size = Vector2(0, 1)
	return c


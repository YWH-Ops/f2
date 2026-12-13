extends Control
## 英雄列表（样式重构样板面板）：暗蒙层 + 居中大卡片 + 英雄网格。
## 数据全部取自 data/tables/hero.tbl + hero_type.tbl + 语言表，不写死名字。

const CARD_W := 206.0
const CARD_H := 306.0
const COLS := 6
const MAX_CARDS := 12

const QUALITY_COLOR := {
	1: Color("#8fb8ff"), 2: Color("#6fdb8f"), 3: Color("#59d3f0"),
	4: Color("#a98bff"), 5: Color("#f0c46b"),
}


func _ready() -> void:
	var dim := ColorRect.new()
	dim.color = Color(0, 0, 0, 0.58)
	dim.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	add_child(dim)

	var panel := Kit.card(Color("#151d2e"), 22, 0, Kit.STROKE_HI, 0.65)
	panel.anchor_left = 0.5
	panel.anchor_right = 0.5
	panel.anchor_top = 0.5
	panel.anchor_bottom = 0.5
	panel.offset_left = -760
	panel.offset_right = 760
	panel.offset_top = -440
	panel.offset_bottom = 440
	add_child(panel)

	var body := Kit.card_body(panel)
	var v := Kit.vbox(0)
	body.add_child(v)
	v.add_child(_header())
	v.add_child(_hsep())
	var content := _content()
	content.size_flags_vertical = Control.SIZE_EXPAND_FILL
	v.add_child(content)
	v.add_child(_hsep())
	v.add_child(_footer())


func _hsep() -> ColorRect:
	var c := ColorRect.new()
	c.color = Color(1, 1, 1, 0.06)
	c.custom_minimum_size = Vector2(0, 1)
	return c


func _hero_rows() -> Array:
	var rows: Array = Tables.all("hero")
	var picked := []
	for r in rows:
		if not (r is Dictionary):
			continue
		var nm := Lang.t(String(r.get("name", "")))
		if nm.is_empty() or nm.contains("未开放"):
			continue
		if int(float(r.get("quality", 0))) < 3:
			continue
		picked.append(r)
	picked.sort_custom(func(a, b):
		var qa := int(float(a.get("quality", 0)))
		var qb := int(float(b.get("quality", 0)))
		if qa == qb:
			return int(float(a.get("heroid", 0))) < int(float(b.get("heroid", 0)))
		return qa > qb)
	return picked.slice(0, MAX_CARDS)


func _type_name(hero_type: Variant) -> String:
	var tr: Dictionary = Tables.row("hero_type", hero_type)
	if tr.is_empty():
		return "兵种 %s" % str(hero_type)
	return Lang.t(String(tr.get("name", "")))


func _header() -> Control:
	var m := MarginContainer.new()
	for side in ["margin_left", "margin_right", "margin_top", "margin_bottom"]:
		m.add_theme_constant_override(side, 18)
	var row := Kit.hbox(12)
	m.add_child(row)
	row.add_child(Kit.badge("英", Kit.GOLD, 40, 18))
	var t := Kit.vbox(0)
	t.add_child(Kit.lbl("英雄", 26, Kit.TXT))
	var total: int = Tables.all("hero").size()
	t.add_child(Kit.lbl("图鉴 %d 位 · 本页 高品质 %d 位" % [total, _hero_rows().size()], 13, Kit.TXT_3))
	row.add_child(t)
	row.add_child(Kit.spacer())
	for spec in [["全部", true], ["步兵", false], ["骑兵", false], ["射手", false]]:
		row.add_child(_pill(spec[0], spec[1]))
	row.add_child(Kit.divider())
	row.add_child(Kit.ghost("品质 ↓", 110, 40))
	row.add_child(Kit.sq_btn("×", 40, Kit.SURF_HI, Kit.TXT_2, 18))
	return m


func _pill(text: String, active: bool) -> Control:
	var p := PanelContainer.new()
	p.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	var bg := Color(Kit.GOLD.r, Kit.GOLD.g, Kit.GOLD.b, 0.16) if active else Color(1, 1, 1, 0.05)
	var stroke := Color(Kit.GOLD.r, Kit.GOLD.g, Kit.GOLD.b, 0.45) if active else Color(0, 0, 0, 0)
	p.add_theme_stylebox_override("panel", Kit.sb(bg, 20, stroke, 1))
	var l := Kit.lbl(text, 15, Kit.GOLD if active else Kit.TXT_2, HORIZONTAL_ALIGNMENT_CENTER)
	l.custom_minimum_size = Vector2(86, 40)
	p.add_child(l)
	return p


func _content() -> Control:
	var m := MarginContainer.new()
	for side in ["margin_left", "margin_right"]:
		m.add_theme_constant_override(side, 18)
	m.add_theme_constant_override("margin_top", 14)
	m.add_theme_constant_override("margin_bottom", 14)
	var grid := GridContainer.new()
	grid.columns = COLS
	grid.add_theme_constant_override("h_separation", 14)
	grid.add_theme_constant_override("v_separation", 14)
	m.add_child(grid)
	var rows := _hero_rows()
	for i in rows.size():
		grid.add_child(_hero_card(rows[i], i))
	return m


func _hero_card(r: Dictionary, idx: int) -> Control:
	var q := int(float(r.get("quality", 3)))
	var rarity: Color = QUALITY_COLOR.get(q, Kit.TXT_2)
	var name := Lang.t(String(r.get("name", "")))
	var tname := _type_name(r.get("hero_type", 0))
	var atk := int(float(r.get("attack_base", 0)))
	var power := int(float(r.get("attack_base", 0)) + float(r.get("defence_base", 0))
		+ float(r.get("intel_base", 0)) + float(r.get("speed_base", 0)) + float(r.get("destroy_base", 0)))

	var p := PanelContainer.new()
	p.custom_minimum_size = Vector2(CARD_W, CARD_H)
	p.add_theme_stylebox_override("panel",
		Kit.sb(Color(Kit.SURF_HI.r, Kit.SURF_HI.g, Kit.SURF_HI.b, 0.55), 14,
			Color(rarity.r, rarity.g, rarity.b, 0.42), 1, 0.3))
	var v := Kit.vbox(0)
	p.add_child(v)

	# 立绘（占位：散图未映射到 heroid，暂按序号取）
	var art := Control.new()
	art.custom_minimum_size = Vector2(CARD_W, 178)
	art.clip_contents = true
	v.add_child(art)
	var tex := TextureRect.new()
	tex.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	tex.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_COVERED
	tex.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	var pp := "res://assets/ui/loose/hero_portrait/he_%04d.jpg" % (idx + 1)
	if ResourceLoader.exists(pp):
		tex.texture = load(pp)
	art.add_child(tex)
	var fade := Panel.new()
	fade.set_anchors_and_offsets_preset(Control.PRESET_BOTTOM_WIDE)
	fade.offset_top = -42
	fade.add_theme_stylebox_override("panel", Kit.sb(Color(0, 0, 0, 0.45), 0, Color(0, 0, 0, 0), 0))
	art.add_child(fade)
	var star := Kit.lbl("★".repeat(clampi(q, 1, 5)), 12, rarity)
	star.position = Vector2(8, 6)
	star.add_theme_constant_override("outline_size", 4)
	star.add_theme_color_override("font_outline_color", Color(0, 0, 0, 0.72))
	art.add_child(star)

	var info := MarginContainer.new()
	info.add_theme_constant_override("margin_left", 10)
	info.add_theme_constant_override("margin_right", 10)
	info.add_theme_constant_override("margin_top", 8)
	info.add_theme_constant_override("margin_bottom", 10)
	v.add_child(info)
	var iv := Kit.vbox(4)
	info.add_child(iv)
	var r1 := Kit.hbox(6)
	iv.add_child(r1)
	r1.add_child(Kit.lbl(name, 19, Kit.TXT))
	r1.add_child(Kit.spacer())
	r1.add_child(Kit.lbl("ID %d" % int(float(r.get("heroid", 0))), 11, Kit.TXT_3))
	var r2 := Kit.hbox(6)
	iv.add_child(r2)
	r2.add_child(Kit.lbl(tname, 12, rarity))
	r2.add_child(Kit.spacer())
	r2.add_child(Kit.lbl("攻 %d" % atk, 12, Kit.TXT_2))
	var r3 := Kit.hbox(6)
	iv.add_child(r3)
	r3.add_child(Kit.lbl("基础总和 %s" % _fmt(power), 12, Kit.TXT_3))
	return p


func _fmt(n: int) -> String:
	var s := str(n)
	var out := ""
	var c := 0
	for i in range(s.length() - 1, -1, -1):
		out = s[i] + out
		c += 1
		if c % 3 == 0 and i > 0:
			out = "," + out
	return out


func _footer() -> Control:
	var m := MarginContainer.new()
	for side in ["margin_left", "margin_right", "margin_top", "margin_bottom"]:
		m.add_theme_constant_override(side, 18)
	var row := Kit.hbox(12)
	m.add_child(row)
	row.add_child(Kit.lbl("立绘资源仍在映射中：卡面图按导出序号占位，其余字段均来自数据表", 13, Kit.TXT_3))
	row.add_child(Kit.spacer())
	row.add_child(Kit.ghost("分解", 110, 44))
	row.add_child(Kit.ghost("一键升级", 140, 44))
	row.add_child(Kit.primary("招募", 150, 44))
	return m

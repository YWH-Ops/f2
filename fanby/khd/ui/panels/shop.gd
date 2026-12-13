extends Control
## 商城 / 充值面板（数据驱动）：goods.tbl 充值档位 + black_market.tbl 黑市在售。

var _shell: PanelShell
var _tab := 0
var _pages: Array[Control] = []
var _tab_btns: Array[Control] = []


func _ready() -> void:
	var goods: Array = Tables.all("goods")
	var market: Array = Tables.all("black_market")
	_shell = PanelShell.create("商城", "充值 %d 档 · 黑市在售 %d 条" % [goods.size(), market.size()], 1560, 860)
	_shell.with_close_button()
	add_child(_shell)

	var split := Kit.hbox(16)
	split.size_flags_vertical = Control.SIZE_EXPAND_FILL
	_shell.body.add_child(split)

	var side := Kit.card(Kit.SURF_LO, 14, 12, Kit.STROKE, 0.2)
	side.custom_minimum_size = Vector2(230, 0)
	Kit.card_body(side).add_child(_side_col())
	split.add_child(side)

	var right := Control.new()
	right.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	right.size_flags_vertical = Control.SIZE_EXPAND_FILL
	split.add_child(right)

	var stack := Control.new()
	stack.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	right.add_child(stack)
	_pages.append(_goods_page(goods))
	_pages.append(_market_page(market))
	for p in _pages:
		p.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
		stack.add_child(p)
	_switch(0)

	_shell.foot.add_child(Kit.lbl("价格取 goods.rmb（分）/ 黑市价格取 black_market.cost", 13, Kit.TXT_3))
	_shell.foot.add_child(Kit.ghost("兑换码", 120, 44))
	_shell.foot.add_child(Kit.primary("客服", 130, 44))


func _side_col() -> Control:
	var v := Kit.vbox(8)
	v.add_child(Kit.lbl("商店", 14, Kit.TXT_3))
	var names := ["充值", "黑市"]
	for i in names.size():
		var b := _side_item(names[i], i == 0)
		_tab_btns.append(b)
		v.add_child(b)
	v.add_child(Kit.lbl("提示：支付通道未接，购买按钮仅做态", 12, Kit.TXT_3))
	return v


func _side_item(text: String, active: bool) -> Control:
	var p := PanelContainer.new()
	var bg := Color(Kit.GOLD.r, Kit.GOLD.g, Kit.GOLD.b, 0.14) if active else Color(0, 0, 0, 0)
	p.add_theme_stylebox_override("panel", Kit.sb(bg, 10, Color(0, 0, 0, 0), 0))
	var m := MarginContainer.new()
	for side in ["margin_left", "margin_right"]:
		m.add_theme_constant_override(side, 10)
	m.add_theme_constant_override("margin_top", 8)
	m.add_theme_constant_override("margin_bottom", 8)
	p.add_child(m)
	var row := Kit.hbox(8)
	m.add_child(row)
	row.add_child(Kit.badge(text.substr(0, 1), Kit.GOLD if active else Kit.TXT_2, 24, 12))
	row.add_child(Kit.lbl(text, 16, Kit.GOLD if active else Kit.TXT))
	return p


func _switch(i: int) -> void:
	_tab = i
	for k in _pages.size():
		_pages[k].visible = (k == i)


func _goods_page(goods: Array) -> Control:
	var v := Kit.vbox(12)
	v.add_child(_banner())
	var grid := GridContainer.new()
	grid.columns = 4
	grid.add_theme_constant_override("h_separation", 14)
	grid.add_theme_constant_override("v_separation", 14)
	v.add_child(grid)
	for g in goods:
		grid.add_child(_goods_card(g))
	v.add_child(Kit.vspacer())
	return v


func _banner() -> Control:
	var p := PanelContainer.new()
	p.custom_minimum_size = Vector2(0, 78)
	p.add_theme_stylebox_override("panel",
		Kit.sb(Color(Kit.GOLD.r, Kit.GOLD.g, Kit.GOLD.b, 0.10), 14,
			Color(Kit.GOLD.r, Kit.GOLD.g, Kit.GOLD.b, 0.35), 1))
	var m := MarginContainer.new()
	m.add_theme_constant_override("margin_left", 16)
	m.add_theme_constant_override("margin_top", 12)
	m.add_theme_constant_override("margin_bottom", 12)
	p.add_child(m)
	var row := Kit.hbox(12)
	m.add_child(row)
	row.add_child(Kit.badge("首", Kit.GOLD, 34, 16))
	var col := Kit.vbox(0)
	row.add_child(col)
	col.add_child(Kit.lbl("首充双倍", 18, Kit.GOLD))
	col.add_child(Kit.lbl("首次购买任意档位，元宝按 100% 额外赠送", 12, Kit.TXT_3))
	row.add_child(Kit.spacer())
	row.add_child(Kit.lbl("活动剩余 6 天 12:00", 13, Kit.TXT_2))
	return p


func _goods_card(g: Dictionary) -> Control:
	var yuanbao := int(float(g.get("yuan_bao_count", 0)))
	var bonus := int(float(g.get("first_bonus", 0)))
	var rmb := int(float(g.get("rmb", 0)))
	var p := PanelContainer.new()
	p.custom_minimum_size = Vector2(300, 168)
	p.add_theme_stylebox_override("panel",
		Kit.sb(Color(Kit.SURF_HI.r, Kit.SURF_HI.g, Kit.SURF_HI.b, 0.55), 14, Kit.STROKE, 1, 0.25))
	var m := MarginContainer.new()
	for side in ["margin_left", "margin_right", "margin_top", "margin_bottom"]:
		m.add_theme_constant_override(side, 12)
	p.add_child(m)
	var v := Kit.vbox(6)
	m.add_child(v)

	var head := Kit.hbox(8)
	v.add_child(head)
	head.add_child(Kit.badge("元", Kit.CYAN, 30, 14))
	head.add_child(Kit.lbl(Res.fmt(yuanbao), 22, Kit.TXT))
	head.add_child(Kit.spacer())
	if bonus > 0:
		head.add_child(Kit.lbl("+%s" % Res.fmt(bonus), 13, Kit.GOLD))

	v.add_child(Kit.lbl(_goods_name(g, rmb), 12, Kit.TXT_3))
	v.add_child(Kit.vspacer(4))

	var buy := Kit.hbox(8)
	v.add_child(buy)
	var price := Kit.primary("¥%.2f" % (rmb / 100.0), 150, 42)
	buy.add_child(price)
	buy.add_child(Kit.ghost("赠送", 100, 42))
	return p


## 语言表没有这条 key 时不要露出 purchase_101 这种原始 key
func _goods_name(g: Dictionary, rmb: int) -> String:
	var raw := String(g.get("name", ""))
	var nm := Lang.t(raw)
	if nm == raw and raw.contains("_"):
		return "充值 %d 元" % int(rmb / 100)
	return nm


func _market_page(market: Array) -> Control:	var v := Kit.vbox(10)
	var head := Kit.hbox(10)
	v.add_child(head)
	head.add_child(Kit.lbl("黑市在售", 18, Kit.TXT))
	head.add_child(Kit.spacer())
	head.add_child(Kit.lbl("显示前 8 条 / 共 %d 条" % market.size(), 13, Kit.TXT_3))

	var grid := GridContainer.new()
	grid.columns = 2
	grid.add_theme_constant_override("h_separation", 12)
	grid.add_theme_constant_override("v_separation", 12)
	v.add_child(grid)
	for i in mini(8, market.size()):
		grid.add_child(_market_row(market[i]))
	return v


func _market_row(it: Dictionary) -> Control:
	var p := PanelContainer.new()
	p.add_theme_stylebox_override("panel",
		Kit.sb(Color(Kit.SURF.r, Kit.SURF.g, Kit.SURF.b, 0.92), 12, Kit.STROKE, 1, 0.18))
	var m := MarginContainer.new()
	for side in ["margin_left", "margin_right", "margin_top", "margin_bottom"]:
		m.add_theme_constant_override(side, 12)
	p.add_child(m)
	var row := Kit.hbox(10)
	m.add_child(row)
	row.add_child(Kit.badge("货", Kit.PURPLE, 36, 15))
	var col := Kit.vbox(2)
	col.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	row.add_child(col)
	col.add_child(Kit.lbl(Lang.t(String(it.get("good_name", ""))), 16, Kit.TXT))
	col.add_child(Kit.lbl("数量 %s" % Res.fmt(int(float(it.get("good_num", 0)))), 12, Kit.TXT_3))
	var cost := Res.parse_pairs(String(it.get("cost", "")))
	var cost_row := Kit.hbox(8)
	row.add_child(cost_row)
	if cost.size() > 0:
		cost_row.add_child(Res.reward_chip(cost[0][0], cost[0][1]))
	row.add_child(Kit.primary("购买", 92, 40))
	return p

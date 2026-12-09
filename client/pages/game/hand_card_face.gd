class_name HandCardFace
extends RefCounted
## 手牌卡面：时代、等级星、完整介绍与当前身材；不显示费用。
##
## 元素组合固定在本组件内；手牌卡负责拖拽数据与悬停，不参与卡面构造。
## 介绍不截断：信息区向上扩展并压缩字号，角标最后添加，始终压在信息区之上。

static func build(card: Dictionary, measure_host: Node = null) -> Control:
	var card_id := str(card.get("cardId", ""))
	var entry := CardDB.card(card_id)
	var golden := bool(card.get("golden", false))
	var face_node := CardFaceBase.create_face(card_id, true)
	face_node.set_meta("golden", golden)
	CardFaceBase.add_info(
		face_node,
		card_id,
		CardText.stat_text(card.get("attack")),
		CardText.stat_text(card.get("health")),
		CardText.playstyle_text(entry),
		true,
		true,
		measure_host,
		CardText.has_stats(card),
		false,
		golden,
	)
	CardFaceBase.add_frame(face_node)
	# 顶栏最后添加：介绍需要时信息区会向上扩展，顶栏必须压在信息区之上。
	# 费用位留空：手牌与发现候选都不显示费用；奖励牌的金框已表达三连来源。
	CardFaceBase.add_corner_badges(
		face_node,
		"",
		str(entry.get("era", "")),
	)
	return face_node

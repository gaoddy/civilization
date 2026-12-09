class_name SkillDetailSection
extends RefCounted
## 技能详情：技能名、触发标签、完整文本与主动技能费用/次数。
## 额外给出当前剩余次数与不可用原因；未知技能显示空态，不泄露内部 id。


static func render(box: VBoxContainer, data: Dictionary, kit: DetailKit) -> void:
	var skill_id := str(data.get("skillId", ""))
	var info := CardDB.skill_info(skill_id)
	if not bool(info.get("exists", false)):
		box.add_child(UIControls.empty_hint(UIWording.translated_or_empty("ui.skill.empty")))
		return
	SkillList.build(box, [skill_id])
	var uses_left: Variant = data.get("usesLeft")
	if uses_left != null:
		box.add_child(kit.text_block(
			TranslationServer.translate("ui.game.side_panel.hero_power_uses") % int(uses_left)
		))
	var reason: Variant = data.get("disabledReason")
	if reason != null:
		box.add_child(kit.text_block(UIWording.error_text(str(reason))))

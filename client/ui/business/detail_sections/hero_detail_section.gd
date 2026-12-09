class_name HeroDetailSection
extends RefCounted
## 我方英雄详情：玩法、关联分类与带图标的英雄技能；英雄卡不含科学分类、时代与介绍。


static func render(box: VBoxContainer, hero_id: Variant, kit: DetailKit) -> void:
	var id := "" if hero_id == null else str(hero_id)
	box.add_child(kit.name_label(CardDB.display_name(id)))
	var entry := CardDB.hero(id)
	box.add_child(kit.row(TranslationServer.translate("ui.game.detail.playstyle"), CardText.playstyle_text(entry)))
	kit.append_association(box, entry)
	var skills: Array = entry.get("skills", [])
	if skills.is_empty():
		return
	var heading := UIControls.label(TranslationServer.translate("ui.game.detail.hero_power"), UITheme.font_size("font-caption"), false)
	heading.add_theme_color_override("font_color", UITheme.color("color-text-muted"))
	box.add_child(heading)
	SkillList.build(box, skills)

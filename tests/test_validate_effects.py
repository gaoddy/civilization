#!/usr/bin/env python3
"""validate_docs.py 的 effects DSL 校验单元测试（标准库 unittest）。

运行：python3 -m unittest discover -s tests -v
"""

import pathlib
import sys
import tempfile
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1] / "scripts"))

import validate_docs as vd  # noqa: E402


class ParseEffectsTest(unittest.TestCase):
    def test_single_effect_parses(self):
        effects, errors = vd.parse_effects("OnPlay|Growth|friendly:single|times=2")
        self.assertEqual(errors, [])
        self.assertEqual(len(effects), 1)
        self.assertEqual(effects[0]["trigger"], "OnPlay")
        self.assertEqual(effects[0]["op"], "Growth")
        self.assertEqual(effects[0]["params"], {"times": "2"})

    def test_empty_bracket_means_no_effect(self):
        effects, errors = vd.parse_effects("[]")
        self.assertEqual(errors, [])
        self.assertEqual(effects, [])

    def test_multiple_effects_split_by_semicolon(self):
        raw = "OnActivate|RefreshShop|self|free=true;OnActivate|GainMinion|self|level=current,to=hand"
        effects, errors = vd.parse_effects(raw)
        self.assertEqual(errors, [])
        self.assertEqual([e["op"] for e in effects], ["RefreshShop", "GainMinion"])

    def test_unknown_trigger_rejected(self):
        effects, errors = vd.parse_effects("Bogus|Growth|self|times=1")
        self.assertEqual(effects, [])
        self.assertTrue(any("触发" in e for e in errors))

    def test_unknown_op_rejected(self):
        effects, errors = vd.parse_effects("OnPlay|Explode|self|")
        self.assertEqual(effects, [])
        self.assertTrue(any("原语" in e for e in errors))

    def test_missing_selector_rejected(self):
        effects, errors = vd.parse_effects("OnPlay|Growth")
        self.assertEqual(effects, [])
        self.assertTrue(any("段" in e for e in errors))

    def test_bad_selector_side_rejected(self):
        effects, errors = vd.parse_effects("OnPlay|Growth|nonsense:single|times=1")
        self.assertEqual(effects, [])
        self.assertTrue(any("选择器" in e for e in errors))

    def test_bad_duration_rejected(self):
        effects, errors = vd.parse_effects("OnPlay|ModifyStats|self|health=1,duration=forever")
        self.assertEqual(effects, [])
        self.assertTrue(any("duration" in e for e in errors))

    def test_text_prefix_must_match_trigger(self):
        errors = vd.check_text_trigger("战吼：使一个友方随从获得一次成长", "OnDeath|Growth|friendly:single|times=1")
        self.assertTrue(errors)

    def test_text_prefix_matching_trigger_ok(self):
        errors = vd.check_text_trigger("战吼：使一个友方随从获得一次成长", "OnPlay|Growth|friendly:single|times=1")
        self.assertEqual(errors, [])

    def test_deathrattle_prefix_maps_to_on_death(self):
        errors = vd.check_text_trigger("亡语：召唤一个 1/1 的白蚁", "OnDeath|Summon|self|card=termite,count=1")
        self.assertEqual(errors, [])

    def test_combat_start_text_must_use_combat_start_trigger(self):
        errors = vd.check_text_trigger("战斗开始时，对敌方所有随从造成 2 点伤害", "OnPlay|DealDamage|enemy:all|amount=2")
        self.assertTrue(errors)

    def test_delayed_battlecry_enemy_effect_may_use_combat_start(self):
        errors = vd.check_text_trigger("战吼：对随机一个敌方随从造成 1 点伤害", "OnCombatStart|DealDamage|enemy:random|amount=1")
        self.assertEqual(errors, [])

    def test_until_turn_end_suffix_does_not_skip_prefix_check(self):
        errors = vd.check_text_trigger(
            "战吼：使一个友方随从获得嘲讽直到回合结束",
            "OnDeath|GrantKeyword|friendly:single|keyword=taunt,duration=combat",
        )
        self.assertTrue(errors)

    def test_unknown_pick_rejected(self):
        effects, errors = vd.parse_effects("OnPlay|Growth|friendly:singel|times=1")
        self.assertEqual(effects, [])
        self.assertTrue(any("选取" in e for e in errors))

    def test_unknown_filter_key_rejected(self):
        effects, errors = vd.parse_effects("OnPlay|Growth|friendly:all:tirbe=machine|times=1")
        self.assertEqual(effects, [])
        self.assertTrue(any("筛选" in e for e in errors))

    def test_unknown_filter_value_rejected(self):
        effects, errors = vd.parse_effects("OnPlay|Growth|friendly:all:tribe=dragon|times=1")
        self.assertEqual(effects, [])
        self.assertTrue(any("tribe" in e for e in errors))

    def test_missing_required_param_rejected(self):
        effects, errors = vd.parse_effects("OnPlay|Summon|self|count=1")
        self.assertEqual(effects, [])
        self.assertTrue(any("token" in e or "card" in e for e in errors))

    def test_non_numeric_amount_rejected(self):
        effects, errors = vd.parse_effects("OnPlay|DealDamage|enemy:all|amount=two")
        self.assertEqual(effects, [])
        self.assertTrue(any("amount" in e for e in errors))

    def test_duplicate_param_key_rejected(self):
        effects, errors = vd.parse_effects("OnPlay|ModifyStats|self|attack=1,attack=2")
        self.assertEqual(effects, [])
        self.assertTrue(any("重复" in e for e in errors))

    def test_unknown_keyword_value_rejected(self):
        effects, errors = vd.parse_effects("OnPlay|GrantKeyword|friendly:all|keyword=nonexistent,duration=permanent")
        self.assertEqual(effects, [])
        self.assertTrue(any("keyword" in e for e in errors))

    def test_aura_cannot_deal_damage(self):
        effects, errors = vd.parse_effects("Aura|DealDamage|enemy:all|amount=1")
        self.assertEqual(effects, [])
        self.assertTrue(any("光环" in e for e in errors))

    def test_bad_condition_rejected(self):
        effects, errors = vd.parse_effects(
            "ConditionalAura|ModifyStats|self|attack=1,duration=permanent,condition=count:friendly:human:>=2"
        )
        self.assertEqual(effects, [])
        self.assertTrue(any("condition" in e for e in errors))

    def test_copy_accepts_card_type_filter(self):
        effects, errors = vd.parse_effects("OnPlayEffect|Copy|self|from=hand,type=minion,to=hand")
        self.assertEqual(errors, [])
        self.assertEqual(len(effects), 1)


class PlaystyleMechanicsTest(unittest.TestCase):
    """新关键词、原语与原语玩法归属的校验；只依赖合成 YAML。"""

    def _yaml(self, body):
        with tempfile.TemporaryDirectory() as tmp:
            path = pathlib.Path(tmp) / "doc.md"
            path.write_text("---\n" + body + "\n---\n", encoding="utf-8")
            return vd.parse_front_matter(path)

    def test_armor_and_detonate_skill_accepted(self):
        skill = self._yaml(
            "id: test-skill\n"
            "text: 战斗开始时：引爆\n"
            "keyword: armor 2\n"
            "effects: OnCombatStart|Detonate|enemy:single|amount=2,threshold=3"
        )
        self.assertEqual(skill["keyword"], "armor 2")
        effects, errors = vd.parse_effects(skill["effects"])
        self.assertEqual(errors, [])
        self.assertEqual(effects[0]["op"], "Detonate")
        granted, errors = vd.parse_effects("OnDeath|GrantKeyword|self|keyword=armor 2")
        self.assertEqual(errors, [])
        self.assertEqual(granted[0]["params"]["keyword"], "armor 2")

    def test_poison_rejected_for_mammal(self):
        bad = self._yaml("id: bad-poison\ncategories: [play:mammal]\nskills: [test-skill]")
        self.assertTrue(vd.keyword_errors(bad, "poison"))
        good = self._yaml("id: ok-poison\ncategories: [play:reptile]\nskills: [test-skill]")
        self.assertEqual(vd.keyword_errors(good, "poison"), [])

    def test_poison_allowed_when_any_play_matches(self):
        multi = self._yaml(
            "id: ok-multi-poison\ncategories: [play:mammal, play:reptile]\n"
            "skills: [test-skill]")
        self.assertEqual(vd.keyword_errors(multi, "poison"), [])

    def test_mimic_allowed_outside_cephalopod(self):
        # 破格规则放宽后，Mimic 不再限定头足纲；卡面文案与设计说明自行约束。
        skill = self._yaml(
            "id: test-mimic\neffects: OnPlay|Mimic|enemy:single|duration=combat"
        )
        skill["_rendered_effects"] = skill["effects"]
        skill_map = {"test-mimic": skill}
        mammal = self._yaml("id: ok-mammal-mimic\ncategories: [play:mammal]\nskills: [test-mimic]")
        self.assertEqual(vd.mechanism_errors(mammal, skill_map), [])
        cephalopod = self._yaml(
            "id: ok-cephalopod-mimic\ncategories: [play:cephalopod]\nskills: [test-mimic]")
        self.assertEqual(vd.mechanism_errors(cephalopod, skill_map), [])

    def test_mimic_allowed_when_any_play_matches(self):
        skill = self._yaml(
            "id: test-mimic2\neffects: OnPlay|Mimic|enemy:single|duration=combat"
        )
        skill["_rendered_effects"] = skill["effects"]
        skill_map = {"test-mimic2": skill}
        multi = self._yaml(
            "id: ok-multi-mimic\ncategories: [play:mammal, play:cephalopod]\n"
            "skills: [test-mimic2]")
        self.assertEqual(vd.mechanism_errors(multi, skill_map), [])

    def test_adjacent_selector_requires_friendly_side(self):
        effects, errors = vd.parse_effects("Aura|ModifyStats|enemy:adjacent|attack=1")
        self.assertEqual(effects, [])
        self.assertTrue(any("friendly" in e for e in errors))
        effects, errors = vd.parse_effects("Aura|ModifyStats|friendly:adjacent|attack=1")
        self.assertEqual(errors, [])


class KeywordTextConsistencyTest(unittest.TestCase):
    def _errors(self, skills, allowlist=frozenset()):
        saved = vd.KEYWORD_TEXT_LEGACY_ALLOWLIST
        try:
            vd.KEYWORD_TEXT_LEGACY_ALLOWLIST = set(allowlist)
            return vd.keyword_text_errors(skills)
        finally:
            vd.KEYWORD_TEXT_LEGACY_ALLOWLIST = saved

    def test_battlecry_prefix_requires_battlecry_keyword(self):
        skills = [{"id": "test-bc", "_rendered_text": "战吼：使一个友方随从获得一次成长",
                   "keyword": None}]
        self.assertTrue(self._errors(skills))

    def test_battlecry_prefix_with_keyword_passes(self):
        skills = [{"id": "test-bc", "_rendered_text": "战吼：使一个友方随从获得一次成长",
                   "keyword": "battlecry"}]
        self.assertEqual(self._errors(skills), [])

    def test_deathrattle_prefix_requires_deathrattle_keyword(self):
        skills = [{"id": "test-dr", "_rendered_text": "亡语：使一个友方随从获得 +0/+1",
                   "keyword": None}]
        self.assertTrue(self._errors(skills))

    def test_legacy_allowlist_entry_that_no_longer_hits_is_stale(self):
        skills = [{"id": "test-clean", "_rendered_text": "使一个友方随从获得 +1 攻击力",
                   "keyword": None}]
        errors = self._errors(skills, {"mimic-1"})
        self.assertTrue(any("mimic-1" in e and "不再命中" in e for e in errors))


class UnreachableMinionSkillTest(unittest.TestCase):
    def _minion(self):
        return {"id": "test-minion", "_file": "test-minion.md", "skills": ["test-skill"]}

    def _skill(self, trigger):
        return {"id": "test-skill", "_rendered_effects": f"{trigger}|Growth|friendly:single|times=1"}

    def test_on_play_effect_on_minion_rejected(self):
        errors = vd.unreachable_minion_skill_errors(
            [self._minion()], {"test-skill": self._skill("OnPlayEffect")})
        self.assertTrue(any("OnPlayEffect" in e for e in errors))

    def test_on_activate_on_minion_passes(self):
        errors = vd.unreachable_minion_skill_errors(
            [self._minion()], {"test-skill": self._skill("OnActivate")})
        self.assertEqual(errors, [])

    def test_on_play_on_minion_passes(self):
        errors = vd.unreachable_minion_skill_errors(
            [self._minion()], {"test-skill": self._skill("OnPlay")})
        self.assertEqual(errors, [])


class AttackGrantKeywordTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        nodes, children, plays, names = vd.check_taxonomy()
        vd.TAXONOMY_NODES = nodes or {}
        vd.TAXONOMY_CHILDREN = children or {}
        vd.TAXONOMY_ORDER = {node_id: index for index, node_id in enumerate(vd.TAXONOMY_NODES)}
        vd.PLAYSTYLE_NAMES = names or {}

    def _card(self, level=1, plays=("mammal",), taxon="hominidae"):
        return {"id": "test-minion", "_file": "test-minion.md", "level": level,
                "categories": [f"play:{play}" for play in plays], "taxon": taxon,
                "skills": ["test-skill"]}

    def _errors(self, effects, card=None):
        skill = {"id": "test-skill", "_rendered_effects": effects}
        return vd.attack_grant_keyword_errors([card or self._card()], {"test-skill": skill})

    def test_target_grant_checks_unlock_level(self):
        errors = self._errors(
            "OnAttack|GrantKeyword|enemy:single|keyword=poison,duration=combat")
        self.assertTrue(any("最小星级" in e for e in errors), errors)

    def test_target_grant_checks_playstyle(self):
        errors = self._errors(
            "OnAttack|GrantKeyword|enemy:single|keyword=poison,duration=combat",
            self._card(level=5))
        self.assertTrue(any("只允许" in e for e in errors), errors)

    def test_remove_keyword_checks_unlock_level(self):
        errors = self._errors(
            "OnAttack|RemoveKeyword|enemy:single|keyword=reborn,duration=combat")
        self.assertTrue(any("最小星级" in e for e in errors), errors)

    def test_evolve_requires_biological_card(self):
        errors = self._errors(
            "OnAttack|GrantKeyword|self|keyword=evolve,duration=combat",
            self._card(level=6, plays=("machine",), taxon="automation"))
        self.assertTrue(any("生物" in e for e in errors), errors)

    def test_valid_self_grant_passes(self):
        errors = self._errors(
            "OnAttack|GrantKeyword|self|keyword=armor 2,duration=combat",
            self._card(level=4, plays=("reptile",), taxon="squamata"))
        self.assertEqual(errors, [])


class UnreachableEffectSkillTest(unittest.TestCase):
    def _effect(self):
        return {"id": "test-effect", "_file": "test-effect.md", "skills": ["test-skill"]}

    def _skill(self, trigger):
        return {"id": "test-skill", "_rendered_effects": f"{trigger}|Growth|friendly:single|times=1"}

    def test_on_attack_on_effect_card_rejected(self):
        errors = vd.unreachable_effect_skill_errors(
            [self._effect()], {"test-skill": self._skill("OnAttack")})
        self.assertTrue(any("OnAttack" in e for e in errors), errors)

    def test_on_play_effect_on_effect_card_passes(self):
        errors = vd.unreachable_effect_skill_errors(
            [self._effect()], {"test-skill": self._skill("OnPlayEffect")})
        self.assertEqual(errors, [])


if __name__ == "__main__":
    unittest.main()

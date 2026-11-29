extends "res://tests/smoke_case.gd"
## 时代视觉系统验收：7 个时代配色与纹样、正文对比度、框体时代装饰、
## 时代转换动画与三连升星特效。


func _ready() -> void:
    _check_era_colors()
    await _check_frame_decoration()
    await _check_era_transition()
    await _check_star_up()
    _finish()


## 7 个时代的三种色值都可用，纹样纹理齐全；正文与深色背景满足 WCAG AA。
func _check_era_colors() -> void:
    for era in 7:
        for color_type in ["main", "accent", "glow"]:
            var color := UITheme.get_era_color(era, color_type)
            _expect(color.a > 0.0, "时代 %d 的 %s 色缺失" % [era, color_type])
        var pattern: String = FrameMaterial.ERA_PATTERNS[era]
        _expect(ResourceLoader.exists(pattern), "时代 %d 纹样纹理缺失：%s" % [era, pattern])
    var bg := UITheme.color("color-bg")
    var text := UITheme.color("color-text")
    _expect(
        ContrastChecker.meets_wcag_aa(text, bg),
        "正文与深色背景对比度未达 4.5:1（%.2f）" % ContrastChecker.check_contrast(text, bg)
    )


## 带 era_index 接入的框体应开启纹样，并以时代主色染色。
func _check_frame_decoration() -> void:
    var panel := Panel.new()
    var box := StyleBoxFlat.new()
    box.bg_color = UITheme.color("color-surface")
    box.set_border_width_all(1)
    panel.add_theme_stylebox_override("panel", box)
    panel.size = Vector2(120, 160)
    add_child(panel)
    await get_tree().process_frame
    FrameMaterial.apply(panel, FrameMaterial.Style.BEVEL, {
        "tint": FrameMaterial.tint_for_era("industrial"),
        "era_index": 4,
    })
    var overlay := panel.find_child("FrameMaterial", true, false) as ColorRect
    _expect(overlay != null, "框体材质层应存在")
    if overlay != null:
        var material := overlay.material as ShaderMaterial
        _expect(material != null, "框体材质应使用 ShaderMaterial")
        if material != null:
            _expect(bool(material.get_shader_parameter("use_pattern")), "时代索引应开启纹样")
            var era_color: Color = material.get_shader_parameter("era_color")
            _expect(
                era_color.is_equal_approx(UITheme.get_era_color(4, "main")),
                "纹样染色应取时代 4 主色，实际 %s" % era_color
            )
    panel.queue_free()

    # 整树时代装饰：页面级 surface 换成时代主色并开启纹样。
    var tree_panel := Panel.new()
    var tree_box := StyleBoxFlat.new()
    tree_box.bg_color = UITheme.color("color-surface")
    tree_box.set_border_width_all(1)
    tree_panel.add_theme_stylebox_override("panel", tree_box)
    tree_panel.size = Vector2(240, 120)
    add_child(tree_panel)
    await get_tree().process_frame
    FrameMaterial.apply(tree_panel, FrameMaterial.Style.BEVEL)
    FrameMaterial.apply_era_to_tree(tree_panel, 6)
    var tree_overlay := tree_panel.find_child("FrameMaterial", true, false) as ColorRect
    _expect(tree_overlay != null, "整树时代装饰应保留材质层")
    if tree_overlay != null:
        _expect(
            (tree_overlay.get_meta("tint") as Color).is_equal_approx(UITheme.get_era_color(6, "main")),
            "整树时代装饰应使用时代 6 主色"
        )
        var tree_material := tree_overlay.material as ShaderMaterial
        if tree_material != null:
            _expect(bool(tree_material.get_shader_parameter("use_pattern")), "整树时代装饰应开启纹样")
    tree_panel.queue_free()


## 立即设置即时生效；转换动画期间保持进行中，0.3 秒后复位并发信号。
func _check_era_transition() -> void:
    var transition := EraTransition.new()
    add_child(transition)
    # lambda 按值捕获局部变量，改用数组容器接收信号参数。
    var seen := [-1]
    transition.era_changed.connect(func(era: int) -> void: seen[0] = era)
    transition.set_era_immediate(3)
    _expect(transition.get_current_era() == 3, "set_era_immediate 应直接设置时代")
    _expect(seen[0] == 3, "立即设置应发出 era_changed")
    transition.transition_to_era(5)
    _expect(transition.get_current_era() == 5, "转换应立刻更新目标时代")
    _expect(transition.is_transitioning(), "转换期间应处于进行中")
    await get_tree().create_timer(EraTransition.TRANSITION_DURATION + 0.1).timeout
    _expect(not transition.is_transitioning(), "转换结束后应复位")
    _expect(seen[0] == 5, "转换完成应发出 era_changed")
    transition.queue_free()


## 升星特效：金光层与粒子层都挂到卡上。
func _check_star_up() -> void:
    var card := Control.new()
    card.size = Vector2(112, 146)
    add_child(card)
    await get_tree().process_frame
    CardFx.star_up(card)
    _expect(card.find_child("StarUpFlash", true, false) != null, "升星应生成金光层")
    var has_burst := false
    for child in card.get_children():
        if child is CardFx.Burst:
            has_burst = true
    _expect(has_burst, "升星应生成粒子层")
    card.queue_free()

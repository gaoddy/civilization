class_name ProfileIdentityCard
extends PanelContainer
## 个人主页身份卡：头像、显示名与当前段位。
##
## 桌面纵向居中并吸收左栏整高；手机改横向一行，避免压缩战绩区高度。
## 只接收页面传入的资料，不读取全局状态。

var _fill_height := false
var _body: BoxContainer


func _init(fill_height: bool) -> void:
    _fill_height = fill_height
    name = "ProfileIdentityCard"
    UIControls.apply_panel_style(self, "raised")
    if fill_height:
        custom_minimum_size.x = UITheme.metric("profile-side-width")
        size_flags_vertical = Control.SIZE_EXPAND_FILL
    else:
        size_flags_horizontal = Control.SIZE_EXPAND_FILL

    _body = UIControls.column("space-lg") if fill_height else UIControls.row("space-lg")
    _body.name = "ProfileIdentityBody"
    _body.alignment = BoxContainer.ALIGNMENT_CENTER
    add_child(_body)


func set_profile(profile: Dictionary) -> void:
    var avatar := UserAvatar.create(
        str(profile.get("avatarId", "")),
        int(UITheme.stage_metric("profile-avatar-size")),
        UITheme.color("color-accent"),
    )
    avatar.name = "ProfileAvatar"
    avatar.size_flags_horizontal = Control.SIZE_SHRINK_CENTER
    avatar.size_flags_vertical = Control.SIZE_SHRINK_CENTER
    _body.add_child(avatar)

    var info := UIControls.column("space-xs")
    info.alignment = BoxContainer.ALIGNMENT_CENTER
    info.size_flags_horizontal = Control.SIZE_FILL if _fill_height else Control.SIZE_EXPAND_FILL
    _body.add_child(info)

    var text_align := HORIZONTAL_ALIGNMENT_CENTER if _fill_height else HORIZONTAL_ALIGNMENT_LEFT
    var name_label := UIControls.label(
        str(profile.get("displayName", "")), UITheme.font_size("font-title-xl")
    )
    name_label.name = "ProfileName"
    name_label.horizontal_alignment = text_align
    info.add_child(name_label)

    var tier_caption := UIControls.label(tr("ui.profile.tier"), UITheme.font_size("font-caption"))
    tier_caption.horizontal_alignment = text_align
    UIControls.apply_text_color(tier_caption, UITheme.color("color-text-muted"))
    info.add_child(tier_caption)

    var tier_value := UIControls.label(
        UIWording.tier_text(str(profile.get("tier", ""))), UITheme.font_size("font-display")
    )
    tier_value.name = "ProfileTier"
    tier_value.horizontal_alignment = text_align
    UIControls.apply_text_color(tier_value, UITheme.color("color-accent"))
    info.add_child(tier_value)

//! Rune 版本必须与 card-viewer 保持一致，避免组件与 app 编译出两份不兼容的 El。

fn revs(manifest: &str) -> Vec<&str> {
    manifest
        .match_indices("rev = \"")
        .filter_map(|(start, needle)| {
            let rest = &manifest[start + needle.len()..];
            rest.find('"').map(|end| &rest[..end])
        })
        .collect()
}

#[test]
fn rune_rev_matches_card_viewer() {
    let rattune = revs(include_str!("../Cargo.toml"));
    let card_viewer = revs(include_str!("../../card-viewer/Cargo.toml"));

    assert!(!rattune.is_empty(), "rattune 未固定 Rune rev");

    let mut left: Vec<&str> = rattune.clone();
    left.sort_unstable();
    left.dedup();
    let mut right: Vec<&str> = card_viewer.clone();
    right.sort_unstable();
    right.dedup();

    assert_eq!(
        left, right,
        "rattune 与 card-viewer 的 Rune rev 集合必须一致"
    );
}

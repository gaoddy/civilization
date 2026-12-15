//! 应用文件规范与数据驱动的约束检查：页面目录四项齐全、依赖方向与状态只经 Action 修改。

use std::fs;
use std::path::{Path, PathBuf};

/// UI 与页面组件允许读取的共享状态成员；`dispatch_*` 派发与 `_mut` 文本绑定访问器另行放行。
///
/// 卡牌列表按虚拟行构建，行回调拿不到页面状态参数，只能从宿主取卡牌数据。
const ALLOWED_STATE_MEMBERS: &[&str] = &["cards"];

fn src() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|error| panic!("无法读取 {}：{error}", path.display()))
}

fn page_names(pages: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(pages)
        .expect("pages 目录")
        .filter_map(|entry| {
            let entry = entry.ok()?;
            entry
                .path()
                .is_dir()
                .then(|| entry.file_name().to_string_lossy().into_owned())
        })
        .collect();
    names.sort();
    names
}

/// 页面 UI、页面组件与全局组件文件。
fn ui_files() -> Vec<PathBuf> {
    let src = src();
    let mut files = Vec::new();
    let components = src.join("components");
    for entry in fs::read_dir(&components).expect("components 目录") {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|ext| ext == "rs") {
            files.push(path);
        }
    }
    for page in page_names(&src.join("pages")) {
        let page_dir = src.join("pages").join(&page);
        files.push(page_dir.join("ui.rs"));
        let components = page_dir.join("components");
        for entry in fs::read_dir(&components).expect("页面 components 目录") {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|ext| ext == "rs") {
                files.push(path);
            }
        }
    }
    files
}

#[test]
fn pages_follow_file_convention() {
    let src = src();
    assert!(
        src.join("components/mod.rs").is_file(),
        "缺少全局组件目录 components/mod.rs"
    );
    assert!(
        src.join("pages/mod.rs").is_file(),
        "缺少页面目录 pages/mod.rs"
    );
    let pages = src.join("pages");
    let names = page_names(&pages);
    assert!(!names.is_empty(), "没有页面目录");
    for name in &names {
        assert!(
            name.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'),
            "页面目录 {name} 必须使用 snake_case"
        );
        let dir = pages.join(name);
        for required in ["mod.rs", "ui.rs", "data.rs", "components/mod.rs"] {
            assert!(dir.join(required).is_file(), "页面 {name} 缺少 {required}");
        }
        for entry in fs::read_dir(&dir).expect("页面目录") {
            let entry = entry.unwrap();
            let file_name = entry.file_name().to_string_lossy().into_owned();
            if entry.path().is_dir() {
                assert_eq!(
                    file_name, "components",
                    "页面 {name} 出现多余目录 {file_name}"
                );
            } else {
                assert!(
                    matches!(file_name.as_str(), "mod.rs" | "ui.rs" | "data.rs"),
                    "页面 {name} 出现四项之外的源码文件 {file_name}"
                );
            }
        }
        let components = dir.join("components");
        assert!(
            components.join("mod.rs").is_file(),
            "页面 {name} 缺少 components/mod.rs"
        );
        for entry in fs::read_dir(&components).expect("页面组件目录") {
            let entry = entry.unwrap();
            let path = entry.path();
            let file_name = entry.file_name().to_string_lossy().into_owned();
            assert!(
                !path.is_dir(),
                "页面 {name} 的 components 不应再有子目录 {file_name}"
            );
            assert!(
                file_name.ends_with(".rs"),
                "页面 {name} 的 components 出现非 Rust 文件 {file_name}"
            );
            assert!(
                file_name
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '.'),
                "页面组件 {file_name} 必须使用 snake_case"
            );
        }
        let data = read(&dir.join("data.rs"));
        assert!(
            data.contains("pub enum Action"),
            "页面 {name} 的 data.rs 必须定义 Action"
        );
        assert!(
            !data.contains("::ui::"),
            "页面 {name} 的 data.rs 不得引用页面 UI"
        );
        assert!(
            !data.contains("components::"),
            "页面 {name} 的 data.rs 不得引用组件"
        );
        for line in data.lines() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("pub ")
                && trimmed.contains(':')
                && !trimmed.starts_with("pub fn ")
                && !trimmed.starts_with("pub enum ")
                && !trimmed.starts_with("pub struct ")
                && !trimmed.starts_with("pub type ")
                && !trimmed.starts_with("pub const ")
            {
                panic!("页面 {name} 的 data.rs 不得公开状态字段：{line}");
            }
        }
        for file in [dir.join("ui.rs")].into_iter().chain(
            fs::read_dir(&components)
                .unwrap()
                .map(|e| e.unwrap().path())
                .filter(|p| p.extension().is_some_and(|ext| ext == "rs")),
        ) {
            let text = read(&file);
            for other in &names {
                if other != name {
                    let reference = format!("pages::{other}");
                    assert!(
                        !text.contains(&reference),
                        "{} 不得引用其他页面 {reference}",
                        file.display()
                    );
                }
            }
        }
    }
}

#[test]
fn global_components_do_not_reference_pages() {
    for entry in fs::read_dir(src().join("components")).expect("components 目录") {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|ext| ext == "rs") {
            let text = read(&path);
            assert!(
                !text.contains("pages::"),
                "全局组件 {} 不得引用页面",
                path.display()
            );
        }
    }
}

#[test]
fn ui_dispatches_actions_only() {
    for file in ui_files() {
        let text = read(&file);
        for forbidden in ["&mut host.state", "&mut state", "&mut s.state", ".session."] {
            assert!(
                !text.contains(forbidden),
                "{} 不得直接修改状态：出现 {forbidden}",
                file.display()
            );
        }
        for line in text.lines() {
            let code = line.split("//").next().unwrap_or("");
            if let Some(index) = code.find('=') {
                let before = &code[..index];
                let after = code[index + 1..].chars().next().unwrap_or(' ');
                if !matches!(after, '=' | '>')
                    && !before.ends_with('!')
                    && !before.ends_with('<')
                    && !before.ends_with('>')
                    && !before.ends_with('-')
                {
                    let lhs = before.trim();
                    assert!(
                        !(lhs.contains("state.")
                            || lhs.starts_with("s.")
                            || lhs.contains("host.state")),
                        "{} 不得直接赋值状态：{line}",
                        file.display()
                    );
                }
            }
            let mut rest = code;
            while let Some(index) = rest.find(".state.") {
                rest = &rest[index + ".state.".len()..];
                let member: String = rest
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                    .collect();
                let allowed = ALLOWED_STATE_MEMBERS.contains(&member.as_str())
                    || member.starts_with("dispatch_")
                    || member.ends_with("_mut");
                assert!(
                    allowed,
                    "{} 调用了未允许的状态成员 state.{member}：{line}",
                    file.display()
                );
            }
        }
        assert!(
            !text.contains(".router."),
            "{} 不得直接操作路由",
            file.display()
        );
    }
}

//! 物种分类树：节点、祖先匹配与路径。
//!
//! 数据来自 `server/data/current/taxonomy.json`，节点按 id 去重。
//! 祖先匹配沿父链上溯，深度不超过 5；240 张卡规模下无需缓存。

use std::collections::{BTreeMap, HashMap};

use serde::Deserialize;

/// 分类层级；仅用于表达分类树的结构，不参与匹配。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rank {
    Kingdom,
    Phylum,
    Class,
    Order,
    Family,
    Technique,
    /// 科学、人文与社会根下的学科叶子。
    Discipline,
}

/// 单个分类节点。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaxonNode {
    pub parent: Option<String>,
    pub rank: Rank,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TaxonEntry {
    id: String,
    parent: Option<String>,
    rank: Rank,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TaxonomyFile {
    nodes: Vec<TaxonEntry>,
    /// 玩法 id 清单；引擎以 [`crate::data::Playstyle`] 为准，这里只做结构接受。
    #[serde(default)]
    #[allow(
        dead_code,
        reason = "serde 反序列化接受该字段，引擎以 data::Playstyle 为准，当前不读取"
    )]
    playstyles: Vec<String>,
}

/// 只读分类树，按节点 id 索引。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Taxonomy {
    nodes: BTreeMap<String, TaxonNode>,
    /// 节点 id 到整数下标的映射；下标按 `nodes` 的升序分配，构建后不再变化。
    ids: HashMap<String, u16>,
    /// 与 `names` 下标一一对应的父节点下标；根节点为 `None`。
    parents: Vec<Option<u16>>,
    /// 下标到节点 id 的反向映射，与 `parents` 同序。
    #[allow(
        dead_code,
        reason = "保留与 parents 同序的节点名，供调试与后续按名查询"
    )]
    names: Vec<String>,
}

impl Taxonomy {
    /// 解析 `taxonomy.json`；重复 id 视为非法。
    pub fn from_json(raw: &str) -> Result<Self, serde_json::Error> {
        let file: TaxonomyFile = serde_json::from_str(raw)?;
        let mut nodes = BTreeMap::new();
        for entry in file.nodes {
            if nodes.contains_key(&entry.id) {
                return Err(serde::de::Error::custom(format!(
                    "taxonomy.json: 重复的节点 id: {}",
                    entry.id
                )));
            }
            nodes.insert(
                entry.id,
                TaxonNode {
                    parent: entry.parent,
                    rank: entry.rank,
                },
            );
        }
        let names: Vec<String> = nodes.keys().cloned().collect();
        let ids: HashMap<String, u16> = names
            .iter()
            .enumerate()
            .map(|(index, name)| {
                (
                    name.clone(),
                    u16::try_from(index).expect("分类树节点数超出 u16 上限"),
                )
            })
            .collect();
        let parents: Vec<Option<u16>> = names
            .iter()
            .map(|name| {
                nodes[name]
                    .parent
                    .as_deref()
                    .and_then(|parent| ids.get(parent).copied())
            })
            .collect();
        Ok(Self {
            nodes,
            ids,
            parents,
            names,
        })
    }

    /// 节点是否存在。
    pub fn contains(&self, id: &str) -> bool {
        self.nodes.contains_key(id)
    }

    /// 是否为叶子节点（没有任何子节点）。
    ///
    /// 未知节点返回 `false`。只在加载期调用，线性扫描可接受。
    pub fn is_leaf(&self, id: &str) -> bool {
        self.nodes.contains_key(id)
            && !self
                .nodes
                .values()
                .any(|node| node.parent.as_deref() == Some(id))
    }

    /// `leaf` 是否为 `ancestor` 本身或其后代。
    ///
    /// 沿整数父链上溯，最多 5 层；任一节点不存在时返回 `false`。
    pub fn is_within(&self, leaf: &str, ancestor: &str) -> bool {
        let (Some(&leaf), Some(&ancestor)) = (self.ids.get(leaf), self.ids.get(ancestor)) else {
            return false;
        };
        self.is_within_id(leaf, ancestor)
    }

    /// 整数下标的祖先匹配；供加载期预计算过节点下标的调用方复用。
    pub fn is_within_id(&self, leaf: u16, ancestor: u16) -> bool {
        let mut current = Some(leaf);
        for _ in 0..=5 {
            match current {
                Some(id) if id == ancestor => return true,
                Some(id) => current = self.parents[usize::from(id)],
                None => return false,
            }
        }
        false
    }

    /// 节点 id 的整数下标；未知节点返回 `None`。
    pub fn node_id(&self, name: &str) -> Option<u16> {
        self.ids.get(name).copied()
    }

    /// 节点自身与全部祖先的整数下标；循环引用时提前停止。
    pub fn ancestor_ids(&self, node: u16) -> Vec<u16> {
        let mut result = Vec::new();
        let mut current = Some(node);
        while let Some(id) = current {
            if result.contains(&id) {
                break;
            }
            result.push(id);
            current = self.parents[usize::from(id)];
        }
        result
    }

    /// 从叶子到根的节点路径（含自身）；未知节点返回空列表。
    pub fn path<'a>(&'a self, leaf: &'a str) -> Vec<&'a str> {
        let mut path = Vec::new();
        let mut current = leaf;
        while let Some(node) = self.nodes.get(current) {
            path.push(current);
            match node.parent.as_deref() {
                Some(parent) => current = parent,
                None => break,
            }
        }
        path
    }
}

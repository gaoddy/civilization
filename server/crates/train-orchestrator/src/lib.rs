//! 训练编排 crate：run 目录与阶段表、启动/停止/续跑、子进程与报告生成。
//!
//! 管理平台服务端（`admin/admin-server`）只负责 REST、卡牌数据与卡面，
//! 训练编排通过本 crate 的公共接口调用；本 crate 自带命令行入口 `train-orchestrator`。

pub mod api;
pub mod catalog;
pub mod cli;
pub mod client;
pub mod error;
pub mod log_tail;
pub mod model;
pub mod orchestrator;
pub mod process;
pub mod report;
pub mod run_dir;
pub mod stages;
pub mod stats;
pub mod supervisor;

pub use crate::error::HubError;

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use crate::run_dir::HubPaths;

/// 编排器共享状态：run 根目录、访问令牌与进程内启动标记。
pub struct Hub {
    pub paths: HubPaths,
    pub token: String,
    /// 本进程内正在启动或运行的 run；进程存活判断仍以 PID 为准。
    pub active: Mutex<HashSet<String>>,
    /// 卡面目录；由管理平台服务端注入，编排器本身不读取。
    pub card_face_dir: Option<Arc<PathBuf>>,
}

impl Hub {
    pub fn new(paths: HubPaths, token: String) -> Self {
        Self {
            paths,
            token,
            active: Mutex::new(HashSet::new()),
            card_face_dir: None,
        }
    }

    pub fn with_card_face_dir(mut self, dir: Option<Arc<PathBuf>>) -> Self {
        self.card_face_dir = dir;
        self
    }
}

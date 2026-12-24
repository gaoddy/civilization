//! 训练 run 的写命令：启动、停止、续跑与删除。
//!
//! 这些命令都会改变训练列表与训练记录页的数据，属跨页数据服务，放应用根由页面数据调用；
//! 结果统一写回应用根状态并刷新受影响的两页数据。

use serde_json::{Value, json};

use crate::AppState;
use crate::api;
use crate::pages::{train, train_record};
use crate::state::ResumeMode;

/// 用请求体启动训练；成功后进入新 run 的记录页并收起抽屉。
pub fn start_run(state: &mut AppState, body: Value) {
    action(state, "/api/runs".to_string(), body, true);
}

/// 打开一条训练记录：进入记录页并拉取详情与日志。
///
/// 跨页的组合入口放这里，页面数据只声明「打开某条记录」，不引用另一页的模块。
pub fn open_run(state: &mut AppState, run_id: String) {
    state.open_run(run_id);
    train_record::data::enter(state);
}

/// 停止当前 run。
pub fn stop_run(state: &mut AppState) {
    let Some(run_id) = state.selected_run().map(str::to_string) else {
        return;
    };
    action(state, format!("/api/runs/{run_id}/stop"), json!({}), false);
}

/// 按续跑模式续跑当前 run。
pub fn resume_run(state: &mut AppState, mode: ResumeMode) {
    let Some(run_id) = state.selected_run().map(str::to_string) else {
        return;
    };
    action(
        state,
        format!("/api/runs/{run_id}/resume"),
        json!({ "mode": mode.as_str() }),
        false,
    );
}

/// 删除当前 run；成功后回到训练记录列表。
pub fn delete_run(state: &mut AppState) {
    state.record_mut().close_delete_confirm();
    let Some(run_id) = state.selected_run().map(str::to_string) else {
        return;
    };
    let (base, token) = (state.base(), state.effective_token());
    let seq = state.next_action_seq();
    let _ = state.spawn_update(move || {
        let result = api::delete(&base, &token, &format!("/api/runs/{run_id}"));
        Box::new(move |state: &mut AppState| {
            if state.action_seq() != seq {
                return;
            }
            match result {
                Ok(value) => {
                    state.clear_error();
                    if state.selected_run() == Some(run_id.as_str()) {
                        state.dispatch_app(crate::state::AppAction::CloseRun);
                    }
                    state.set_status(
                        value
                            .get("message")
                            .and_then(Value::as_str)
                            .unwrap_or("已删除")
                            .to_string(),
                    );
                    train::data::reload_runs(state);
                }
                Err(error) => state.set_error(error),
            }
        })
    });
}

/// 提交实验组配置；成功后关闭抽屉并刷新实验组与 run 列表。
pub fn start_experiment(state: &mut AppState) {
    let body = state.train().experiment_body();
    let (base, token) = (state.base(), state.effective_token());
    let seq = state.next_action_seq();
    let _ = state.spawn_update(move || {
        let result = api::post(&base, &token, "/api/experiments", body);
        Box::new(move |state: &mut AppState| {
            if state.action_seq() != seq {
                return;
            }
            match result {
                Ok(value) => {
                    state.clear_error();
                    state.train_mut().close_experiment_sheet();
                    let group_id = value.get("group_id").and_then(Value::as_str).unwrap_or("");
                    state.set_status(format!("已提交实验组 {group_id}"));
                    train::data::reload_experiments(state);
                    train::data::reload_runs(state);
                }
                Err(error) => state.set_error(error),
            }
        })
    });
}

/// 触发构建本卡表指纹的基座；成功后刷新基座状态。
pub fn build_base(state: &mut AppState) {
    let (base, token) = (state.base(), state.effective_token());
    let seq = state.next_action_seq();
    let _ = state.spawn_update(move || {
        let result = api::post(&base, &token, "/api/base/build", json!({}));
        Box::new(move |state: &mut AppState| {
            if state.action_seq() != seq {
                return;
            }
            match result {
                Ok(_) => {
                    state.clear_error();
                    state.set_status("已提交基座构建".to_string());
                    train::data::reload_base(state);
                }
                Err(error) => state.set_error(error),
            }
        })
    });
}

/// 删除基座归档；服务端会确认没有 run 引用。
pub fn delete_base_archive(state: &mut AppState, name: String) {
    state.train_mut().cancel_delete_archive();
    let (base, token) = (state.base(), state.effective_token());
    let seq = state.next_action_seq();
    let _ = state.spawn_update(move || {
        let result = api::delete(&base, &token, &format!("/api/base/archives/{name}"));
        Box::new(move |state: &mut AppState| {
            if state.action_seq() != seq {
                return;
            }
            match result {
                Ok(value) => {
                    state.clear_error();
                    state.set_status(
                        value
                            .get("message")
                            .and_then(Value::as_str)
                            .unwrap_or("已删除基座归档")
                            .to_string(),
                    );
                    train::data::reload_base(state);
                }
                Err(error) => state.set_error(error),
            }
        })
    });
}

/// 发起写命令；过期响应按序号丢弃，成功后刷新记录列表与当前记录页。
fn action(state: &mut AppState, path: String, body: Value, start: bool) {
    let (base, token) = (state.base(), state.effective_token());
    let seq = state.next_action_seq();
    let _ = state.spawn_update(move || {
        let result = api::post(&base, &token, &path, body);
        Box::new(move |state: &mut AppState| {
            if state.action_seq() != seq {
                return;
            }
            match result {
                Ok(value) => {
                    state.clear_error();
                    if start && let Some(run_id) = value.get("run_id").and_then(Value::as_str) {
                        state.train_mut().close_sheet();
                        // 记录页的数据由下面的统一刷新补齐，这里只做导航与状态归零。
                        state.open_run(run_id.to_string());
                    }
                    state.set_status(
                        value
                            .get("message")
                            .and_then(Value::as_str)
                            .unwrap_or("操作成功")
                            .to_string(),
                    );
                    train::data::reload_runs(state);
                    if state.selected_run().is_some() {
                        train_record::data::reload_detail(state);
                        train_record::data::reload_log(state);
                    }
                }
                Err(error) => state.set_error(error),
            }
        })
    });
}

//! 权重文件必须拒绝非有限值：训练发散时导出的 NaN 权重如果被静默接受，
//! 评测会给出一个看起来很正常的分数（ReLU 会把 NaN 吃掉），掩盖真正的故障。

use std::collections::BTreeMap;
use std::path::Path;

use ai_model::Weights;
use tempfile::tempdir;

fn weights_with(value: f32) -> Weights {
    let mut tensors = BTreeMap::new();
    tensors.insert("trunk.0.weight".to_string(), vec![value; 4]);
    Weights {
        tensors,
        card_count: 1,
        hero_count: 1,
        skill_count: 1,
    }
}

/// 第一个张量在文件中的绝对起始位置。
fn first_tensor_offset(path: &Path) -> usize {
    let bytes = std::fs::read(path).expect("读取权重文件");
    let header_len = u64::from_le_bytes(bytes[0..8].try_into().expect("头")) as usize;
    let header: serde_json::Value =
        serde_json::from_slice(&bytes[8..8 + header_len]).expect("头部 JSON");
    let start = header["trunk.0.weight"]["data_offsets"][0]
        .as_u64()
        .expect("数据偏移") as usize;
    8 + header_len + start
}

#[test]
fn save_rejects_non_finite_tensor() {
    let dir = tempdir().expect("临时目录");
    let path = dir.path().join("deploy.safetensors");
    let error = weights_with(f32::NAN)
        .save(&path)
        .expect_err("含 NaN 的权重不应写入磁盘");
    assert!(
        error.to_string().contains("trunk.0.weight"),
        "错误信息应指出张量名：{error}"
    );
    assert!(!path.exists(), "校验失败时不应留下权重文件");
}

#[test]
fn load_rejects_non_finite_data() {
    let dir = tempdir().expect("临时目录");
    let path = dir.path().join("deploy.safetensors");
    weights_with(0.5).save(&path).expect("有效权重应能写入");

    let offset = first_tensor_offset(&path);
    let mut bytes = std::fs::read(&path).expect("读取权重文件");
    bytes[offset..offset + 4].copy_from_slice(&f32::INFINITY.to_le_bytes());
    std::fs::write(&path, bytes).expect("写入权重文件");

    let error = Weights::load(&path).expect_err("含非有限值的权重不应被加载");
    assert!(
        error.to_string().contains("trunk.0.weight"),
        "错误信息应指出张量名：{error}"
    );
}

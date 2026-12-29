//! 夸克网盘非官方接口接入
//!
//! 端点集中在 `endpoints` 模块，夸克若调整接口只需修改一处。
//! Cookie 仅保存在本机应用数据目录，不上传到任何第三方。

mod client;
pub mod endpoints;
mod model;

pub use client::QuarkClient;
pub use model::*;

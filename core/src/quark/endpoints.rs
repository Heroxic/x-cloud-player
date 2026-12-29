//! 夸克网盘接口端点定义（非官方，可能随夸克调整而变化）
//!
//! 扫码登录链路与夸克 PC 客户端一致：
//! 1. uop.quark.cn 获取二维码 token
//! 2. 轮询换取 service_ticket
//! 3. pan.quark.cn/account/info + drive-pc config 合成完整 Cookie

pub const PASSPORT_BASE: &str = "https://uop.quark.cn";
pub const DRIVE_BASE: &str = "https://drive.quark.cn";
pub const DRIVE_PC_BASE: &str = "https://drive-pc.quark.cn";
pub const PAN_BASE: &str = "https://pan.quark.cn";

/// 公共查询参数，夸克接口普遍要求携带
pub const COMMON_PARAMS: &[(&str, &str)] = &[("pr", "ucpro"), ("fr", "pc"), ("uc_param_str", "")];

pub const LOGIN_CLIENT_ID: &str = "532";

/// 获取登录二维码 token
pub fn qr_token_url() -> String {
    format!("{PASSPORT_BASE}/cas/ajax/getTokenForQrcodeLogin")
}

/// 轮询二维码扫码状态
pub fn qr_status_url() -> String {
    format!("{PASSPORT_BASE}/cas/ajax/getServiceTicketByQrcodeToken")
}

/// 二维码实际内容（手机夸克 App 识别）
pub fn qr_content_url(token: &str) -> String {
    format!(
        "https://su.quark.cn/4_eMHBJ?token={token}&client_id={LOGIN_CLIENT_ID}&ssb=weblogin&uc_param_str=&uc_biz_str=S%3Acustom%7COPT%3ASAREA%400%7COPT%3AIMMERSIVE%401%7COPT%3ABACK_BTN_STYLE%400"
    )
}

/// 扫码确认后换取登录 Cookie
pub fn account_login_url(service_ticket: &str) -> String {
    format!("{PAN_BASE}/account/info?st={service_ticket}&lw=scan")
}

pub fn drive_config_url() -> String {
    format!("{DRIVE_PC_BASE}/1/clouddrive/config")
}

pub fn file_list_url() -> String {
    format!("{DRIVE_BASE}/1/clouddrive/file/sort")
}

pub fn play_url() -> String {
    format!("{DRIVE_BASE}/1/clouddrive/file/v2/play/project")
}

pub fn download_url() -> String {
    format!("{DRIVE_BASE}/1/clouddrive/file/download")
}

pub fn user_info_url() -> String {
    format!("{PAN_BASE}/account/info")
}

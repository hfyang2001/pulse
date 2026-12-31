use serde::Serialize;

#[derive(Debug, thiserror::Error)]
pub enum PulseError {
    #[error("数据库错误：{0}")]
    Db(#[from] rusqlite::Error),
    #[error("文件读写错误：{0}")]
    Io(#[from] std::io::Error),
    #[error("网络错误：{0}")]
    Http(reqwest::Error),
    #[error("请求超时：在设定时间内未收到响应")]
    Timeout,
    #[error("JSON 解析失败：{0}")]
    Json(String),
    #[error("未找到：{0}")]
    NotFound(String),
    #[error("参数错误：{0}")]
    BadInput(String),
    #[error("请求已取消")]
    Cancelled,
    #[error("{0}")]
    Other(String),
}

impl From<reqwest::Error> for PulseError {
    fn from(e: reqwest::Error) -> Self {
        if e.is_timeout() {
            PulseError::Timeout
        } else {
            PulseError::Http(e)
        }
    }
}

impl Serialize for PulseError {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

pub type PulseResult<T> = Result<T, PulseError>;

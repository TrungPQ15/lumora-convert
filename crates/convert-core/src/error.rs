use convert_types::ErrorCode;

pub type Result<T> = std::result::Result<T, Error>;

/// Why a conversion failed: a stable code for the interface and a detail for
/// people who want to know more.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{}: {detail}", code.as_str())]
pub struct Error {
    pub code: ErrorCode,
    pub detail: String,
}

impl Error {
    pub fn new(code: ErrorCode, detail: impl ToString) -> Self {
        Self {
            code,
            detail: detail.to_string(),
        }
    }

    pub(crate) fn damaged(detail: impl ToString) -> Self {
        Self::new(ErrorCode::Damaged, detail)
    }

    pub(crate) fn write(detail: impl ToString) -> Self {
        Self::new(ErrorCode::WriteFailed, detail)
    }
}

impl From<ErrorCode> for Error {
    fn from(code: ErrorCode) -> Self {
        Self::new(code, "")
    }
}

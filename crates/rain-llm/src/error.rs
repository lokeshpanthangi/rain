use std::time::Duration;

/// Why a model call failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LlmError {
    #[error("no model provider named {0:?} is set up")]
    UnknownProvider(String),
    #[error("{0:?} is not a model reference; write it as provider/model")]
    BadModelRef(String),
    #[error("the model service is rate limiting us: {message}")]
    RateLimited {
        retry_after: Option<Duration>,
        message: String,
    },
    #[error("the model service had a problem ({status}): {message}")]
    Server { status: u16, message: String },
    #[error("the model service refused the request ({status}): {message}")]
    Rejected { status: u16, message: String },
    #[error("could not reach the model service: {0}")]
    Network(String),
    #[error("the model service took too long to answer")]
    Timeout,
    #[error("the model service sent something we could not read: {0}")]
    Decode(String),
    #[error("the reply stopped part way through")]
    StreamCut,
}

impl LlmError {
    /// Whether trying the same call again later might work.
    pub fn is_retryable(&self) -> bool {
        matches!(
            self,
            Self::RateLimited { .. }
                | Self::Server { .. }
                | Self::Network(_)
                | Self::Timeout
                | Self::StreamCut
        )
    }

    pub(crate) fn from_reqwest(err: reqwest::Error) -> Self {
        if err.is_timeout() {
            Self::Timeout
        } else if err.is_decode() {
            Self::Decode(err.without_url().to_string())
        } else {
            // The URL never holds a key, but leave it out to keep logs short.
            Self::Network(err.without_url().to_string())
        }
    }

    /// Turn a non-2xx response into an error. `message` is the provider's
    /// own error text when the body had one.
    pub(crate) fn from_status(
        status: reqwest::StatusCode,
        retry_after: Option<Duration>,
        message: String,
    ) -> Self {
        let code = status.as_u16();
        match code {
            429 => Self::RateLimited {
                retry_after,
                message,
            },
            // 529 is Anthropic's "overloaded".
            500..=599 => Self::Server {
                status: code,
                message,
            },
            _ => Self::Rejected {
                status: code,
                message,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statuses_map_to_the_right_kind() {
        let limited = LlmError::from_status(
            reqwest::StatusCode::TOO_MANY_REQUESTS,
            Some(Duration::from_secs(3)),
            "slow down".into(),
        );
        assert!(matches!(limited, LlmError::RateLimited { .. }));
        assert!(limited.is_retryable());

        let overloaded = LlmError::from_status(
            reqwest::StatusCode::from_u16(529).expect("529"),
            None,
            String::new(),
        );
        assert!(matches!(overloaded, LlmError::Server { status: 529, .. }));

        let bad = LlmError::from_status(reqwest::StatusCode::BAD_REQUEST, None, "nope".into());
        assert!(matches!(bad, LlmError::Rejected { status: 400, .. }));
        assert!(!bad.is_retryable());
    }
}

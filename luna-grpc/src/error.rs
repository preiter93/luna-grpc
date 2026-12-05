/// The result type of this crate.
pub type Result<T> = std::result::Result<T, Error>;

/// The errors of this crate.
#[derive(thiserror::Error, Debug)]
pub enum Error {
    /// The proto files cannot be compiled.
    #[error("error compiling proto files")]
    Compile(#[source] protox::Error),

    /// The file descriptor set is invalid.
    #[error("error decoding file descriptor set")]
    DescriptorSet(#[source] prost_reflect::DescriptorError),

    /// The server answered server reflection with an error or an unexpected response.
    #[error("server reflection: {0}")]
    Reflection(String),

    /// The JSON does not match the message.
    #[error("error deserializing message from json")]
    DeserializeJson(#[source] serde_json::Error),

    /// The message cannot be written as JSON.
    #[error("error serializing message to json")]
    SerializeJson(#[source] serde_json::Error),

    /// A header key or value is not valid ASCII.
    #[error("invalid header {0}")]
    InvalidHeader(String),

    /// The server address is not a valid uri.
    #[error("invalid address {0}")]
    InvalidAddress(String),

    /// The custom TLS certificate cannot be read.
    #[error("failed to load custom TLS certificate")]
    Certificate(#[source] std::io::Error),

    /// The connection to the server failed.
    #[error("transport error: {0}")]
    Transport(#[from] tonic::transport::Error),

    /// The server answered with an error status.
    #[error("grpc: status: {:?}, message: {:?}", .0.code(), .0.message())]
    Status(tonic::Status),
}

impl From<tonic::Status> for Error {
    fn from(status: tonic::Status) -> Self {
        Self::Status(status)
    }
}

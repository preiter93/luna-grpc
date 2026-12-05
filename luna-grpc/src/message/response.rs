use super::Message;

/// A response from a `gRPC` method.
#[derive(Debug, Clone)]
pub struct Response {
    pub message: Message,
}

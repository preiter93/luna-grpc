use super::{Message, Metadata};
use crate::error::Result;
use prost_reflect::MethodDescriptor;

/// A request to a `gRPC` method: its message and headers.
#[derive(Debug, Clone)]
pub struct Request {
    method: MethodDescriptor,
    message: Message,
    metadata: Metadata,
}

impl Request {
    /// Creates a request with an empty message for the method.
    #[must_use]
    pub fn new(method: MethodDescriptor) -> Self {
        Self {
            message: Message::new(method.input()),
            method,
            metadata: Metadata::new(),
        }
    }

    /// Creates a request for the method with the message from a JSON string.
    ///
    /// # Errors
    ///
    /// Errors if the JSON does not match the request message.
    pub fn from_json(method: MethodDescriptor, json: &str) -> Result<Self> {
        let mut request = Self::new(method);
        request.message.from_json(json)?;
        Ok(request)
    }

    /// Returns the method the request is sent to.
    #[must_use]
    pub fn method(&self) -> &MethodDescriptor {
        &self.method
    }

    /// Returns the request message.
    #[must_use]
    pub fn message(&self) -> &Message {
        &self.message
    }

    /// Returns the request message to change it.
    #[must_use]
    pub fn message_mut(&mut self) -> &mut Message {
        &mut self.message
    }

    /// Returns the headers of the request.
    #[must_use]
    pub fn metadata(&self) -> &Metadata {
        &self.metadata
    }

    /// Adds a header to the request.
    ///
    /// # Errors
    ///
    /// Errors if the key or value is not valid ASCII.
    pub fn insert_metadata(&mut self, key: &str, value: &str) -> Result<()> {
        self.metadata.insert_ascii(key, value)
    }
}

impl From<Request> for tonic::Request<Request> {
    fn from(request: Request) -> Self {
        let metadata = request.metadata.inner.clone();
        let mut tonic_request = tonic::Request::new(request);
        *tonic_request.metadata_mut() = metadata;
        tonic_request
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::Schema;

    #[test]
    fn test_from_json() {
        struct TestCase {
            name: &'static str,
            given_json: &'static str,
            expected_error: bool,
            expected_json: &'static str,
        }

        let test_cases = vec![
            TestCase {
                name: "success: valid json",
                given_json: "{\"number\":5}",
                expected_error: false,
                expected_json: "{\"number\":5}",
            },
            TestCase {
                name: "failure: unknown field",
                given_json: "{\"unknown\":5}",
                expected_error: true,
                expected_json: "",
            },
        ];

        let schema = Schema::from_files(vec!["."], vec!["test_files/test.proto"]).unwrap();
        let method = schema.method("proto.TestService.Simple").unwrap();

        for test_case in test_cases {
            let request = Request::from_json(method.clone(), test_case.given_json);

            assert_eq!(
                request.is_err(),
                test_case.expected_error,
                "{}",
                test_case.name
            );
            let json = request
                .map(|request| request.message().to_json().unwrap())
                .unwrap_or_default();
            assert_eq!(json, test_case.expected_json, "{}", test_case.name);
        }
    }

    #[test]
    fn test_into_tonic_request() {
        // given
        let schema = Schema::from_files(vec!["."], vec!["test_files/test.proto"]).unwrap();
        let method = schema.method("proto.TestService.Simple").unwrap();
        let mut request = Request::new(method.clone());
        request
            .insert_metadata("metadata-key", "metadata-value")
            .unwrap();

        // when
        let tonic_request: tonic::Request<Request> = request.into();

        // then
        let metadata = tonic_request.metadata();
        assert_eq!(metadata.get("metadata-key").unwrap(), "metadata-value");
        assert_eq!(tonic_request.get_ref().method(), &method);
    }
}

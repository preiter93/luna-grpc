mod metadata;
mod request;
mod response;

pub use metadata::Metadata;
pub use request::Request;
pub use response::Response;

use crate::error::{Error, Result};
use prost_reflect::{
    DeserializeOptions, DynamicMessage, MessageDescriptor, ReflectMessage, SerializeOptions,
};
use serde::{Serialize, Serializer};
use std::ops::{Deref, DerefMut};

/// A protobuf message of any message type, read from and written as JSON.
#[derive(Debug, Clone)]
pub struct Message {
    inner: DynamicMessage,
}

impl Deref for Message {
    type Target = DynamicMessage;

    fn deref(&self) -> &DynamicMessage {
        &self.inner
    }
}

impl DerefMut for Message {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.inner
    }
}

impl From<DynamicMessage> for Message {
    fn from(inner: DynamicMessage) -> Self {
        Self { inner }
    }
}

impl Message {
    /// Creates an empty message of the given message type.
    #[must_use]
    pub fn new(descriptor: MessageDescriptor) -> Self {
        Self {
            inner: DynamicMessage::new(descriptor),
        }
    }

    /// Returns the message type.
    #[must_use]
    pub fn descriptor(&self) -> MessageDescriptor {
        self.inner.descriptor()
    }

    /// Replaces the message with the one from a JSON string.
    ///
    /// # Errors
    ///
    /// Errors if the JSON does not match the message type.
    pub fn from_json(&mut self, json: &str) -> Result<()> {
        let mut deserializer = serde_json::Deserializer::from_str(json);
        let message = DynamicMessage::deserialize_with_options(
            self.descriptor(),
            &mut deserializer,
            &DeserializeOptions::new(),
        )
        .map_err(Error::DeserializeJson)?;
        deserializer.end().map_err(Error::DeserializeJson)?;
        self.inner = message;
        Ok(())
    }

    /// Returns the message as a JSON string, including fields with default values.
    ///
    /// # Errors
    ///
    /// Errors if the message cannot be serialized.
    pub fn to_json(&self) -> Result<String> {
        serde_json::to_string(self).map_err(Error::SerializeJson)
    }
}

impl Serialize for Message {
    fn serialize<S>(&self, serializer: S) -> core::result::Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        self.inner.serialize_with_options(
            serializer,
            &SerializeOptions::new()
                .stringify_64_bit_integers(false)
                .skip_default_fields(false),
        )
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::Schema;

    #[test]
    fn test_json() {
        struct TestCase {
            name: &'static str,
            given_message: &'static str,
            given_json: &'static str,
            expected_error: bool,
            expected_json: &'static str,
        }

        let test_cases = vec![
            TestCase {
                name: "success: empty message has default fields",
                given_message: "proto.SimpleReq",
                given_json: "{}",
                expected_error: false,
                expected_json: "{\"number\":0}",
            },
            TestCase {
                name: "success: set field",
                given_message: "proto.MultipleReq",
                given_json: "{\"number\":1}",
                expected_error: false,
                expected_json: "{\"id\":\"\",\"number\":1}",
            },
            TestCase {
                name: "failure: unknown field",
                given_message: "proto.SimpleReq",
                given_json: "{\"unknown\":5}",
                expected_error: true,
                expected_json: "{\"number\":0}",
            },
        ];

        let schema = Schema::from_files(vec!["."], vec!["test_files/test.proto"]).unwrap();

        for test_case in test_cases {
            let mut message = Message::new(schema.message(test_case.given_message).unwrap());

            let result = message.from_json(test_case.given_json);

            assert_eq!(
                result.is_err(),
                test_case.expected_error,
                "{}",
                test_case.name
            );
            assert_eq!(
                message.to_json().unwrap(),
                test_case.expected_json,
                "{}",
                test_case.name
            );
        }
    }
}

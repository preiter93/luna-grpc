use super::{Message, Metadata};

/// A part of the response of a `gRPC` method, in the order the server sends
/// them: the headers, any number of messages and the trailers.
#[derive(Debug, Clone)]
pub enum ResponsePart {
    /// The headers sent before the first message.
    Headers(Metadata),
    /// A response message.
    Message(Message),
    /// The trailers sent after the last message.
    Trailers(Metadata),
}

impl ResponsePart {
    /// Returns the message, or `None` for headers and trailers.
    #[must_use]
    pub fn into_message(self) -> Option<Message> {
        match self {
            Self::Message(message) => Some(message),
            Self::Headers(_) | Self::Trailers(_) => None,
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::Schema;

    #[test]
    fn test_into_message() {
        struct TestCase {
            name: &'static str,
            given_part: ResponsePart,
            expected_message: bool,
        }

        let schema = Schema::from_files(vec!["."], vec!["test_files/test.proto"]).unwrap();
        let message = Message::new(schema.message("proto.SimpleReq").unwrap());

        let test_cases = vec![
            TestCase {
                name: "success: message",
                given_part: ResponsePart::Message(message),
                expected_message: true,
            },
            TestCase {
                name: "failure: headers",
                given_part: ResponsePart::Headers(Metadata::new()),
                expected_message: false,
            },
            TestCase {
                name: "failure: trailers",
                given_part: ResponsePart::Trailers(Metadata::new()),
                expected_message: false,
            },
        ];

        for test_case in test_cases {
            let message = test_case.given_part.into_message();

            assert_eq!(
                message.is_some(),
                test_case.expected_message,
                "{}",
                test_case.name
            );
        }
    }
}

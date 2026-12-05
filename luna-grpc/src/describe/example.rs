use crate::message::Message;
use prost_reflect::{DynamicMessage, Kind, MapKey, MessageDescriptor, ReflectMessage, Value};
use std::collections::HashMap;

/// The default length of vectors used for message templates.
const TEMPLATE_VEC_LENGTH: usize = 1;

/// The max message depth to avoid stack overflow on recursive protos.
const MAX_MESSAGE_RECURSION: usize = 10;

/// Returns a message with every field filled in, as an example to start a
/// request from.
#[must_use]
pub fn example(descriptor: &MessageDescriptor) -> Message {
    let mut message = DynamicMessage::new(descriptor.clone());
    apply_template_for_message(&mut message, 0);
    message.into()
}

/// Applies default values to fields of a `DynamicMessage`.
///
/// This function iterates over each field of the message and sets default values
/// based on the field's data type.
fn apply_template_for_message(msg: &mut DynamicMessage, recursion_depth: usize) {
    if recursion_depth > MAX_MESSAGE_RECURSION {
        return;
    }
    for field in msg.descriptor().fields() {
        let kind = field.kind();
        let value = msg.get_field_mut(&field);

        match value {
            Value::List(_) => *value = default_value_list(&kind, recursion_depth),
            Value::Message(msg) => {
                *value = default_value_message(&msg.descriptor(), recursion_depth);
            }
            Value::Map(_) => *value = default_value_map(&kind, recursion_depth),
            _ => *value = default_value(&kind, recursion_depth),
        }
    }
}

/// Get the default value for a specific data type (Kind).
fn default_value(kind: &Kind, recursion_depth: usize) -> Value {
    match kind {
        Kind::String => Value::String(String::new()),
        Kind::Message(desc) => default_value_message(desc, recursion_depth),
        _ => Value::default_value(kind),
    }
}

/// Get the default value for a list of a specific data type (Kind).
fn default_value_list(kind: &Kind, recursion_depth: usize) -> Value {
    let default = default_value(kind, recursion_depth);
    Value::List(vec![default; TEMPLATE_VEC_LENGTH])
}

/// Get the default value for a map with one entry of a specific data type (Kind).
fn default_value_map(kind: &Kind, recursion_depth: usize) -> Value {
    let Some(entry) = kind.as_message() else {
        return Value::Map(HashMap::new());
    };
    let key = MapKey::default_value(&entry.map_entry_key_field().kind());
    let value = default_value(&entry.map_entry_value_field().kind(), recursion_depth);
    Value::Map(HashMap::from([(key, value)]))
}

/// Get the default value for a message.
fn default_value_message(desc: &MessageDescriptor, recursion_depth: usize) -> Value {
    let mut msg = DynamicMessage::new(desc.clone());
    apply_template_for_message(&mut msg, recursion_depth + 1);
    Value::Message(msg)
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::Schema;

    #[test]
    fn test_example() {
        struct TestCase {
            name: &'static str,
            given_message: &'static str,
            expected_json: &'static str,
        }

        let test_cases = vec![
            TestCase {
                name: "success: nested message",
                given_message: "proto.NestedReq",
                expected_json: "{\"items\":[{\"number\":0,\"text\":\"\"}]}",
            },
            TestCase {
                name: "success: repeated field",
                given_message: "proto.RepeatedReq",
                expected_json: "{\"number\":[0]}",
            },
            TestCase {
                name: "success: enum field",
                given_message: "proto.EnumReq",
                expected_json: "{\"color\":\"NONE\"}",
            },
            TestCase {
                name: "success: map field",
                given_message: "proto.MapReq",
                expected_json: "{\"numbers\":{\"\":0}}",
            },
        ];

        let schema = Schema::from_files(vec!["."], vec!["test_files/test.proto"]).unwrap();

        for test_case in test_cases {
            let message = schema.message(test_case.given_message).unwrap();

            let example = example(&message);

            assert_eq!(
                example.to_json().unwrap(),
                test_case.expected_json,
                "{}",
                test_case.name
            );
        }
    }
}

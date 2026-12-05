use super::{comment, options_json};
use prost_reflect::{FieldDescriptor, Kind, MessageDescriptor};
use serde_json::{Map, Value, json};

/// Returns the JSON Schema of a message in the JSON format that requests are written in.
#[must_use]
pub fn json_schema(message: &MessageDescriptor) -> Value {
    let mut definitions = Map::new();
    let mut schema = message_schema(message, &mut definitions);

    schema["$defs"] = Value::Object(definitions);
    schema
}

/// Adds the message and all messages it uses to the definitions and returns
/// a reference to it.
fn message_schema(message: &MessageDescriptor, definitions: &mut Map<String, Value>) -> Value {
    let name = message.full_name().to_string();
    if definitions.contains_key(&name) {
        return reference(message);
    }
    // Reserve the name first so that recursive messages stop here.
    definitions.insert(name.clone(), Value::Null);

    let mut properties = Map::new();
    for field in message.fields() {
        properties.insert(
            field.json_name().to_string(),
            field_schema(&field, definitions),
        );
    }

    let mut schema = json!({
        "type": "object",
        "properties": properties,
        "additionalProperties": false,
    });
    add_description(&mut schema, comment(&message.parent_file(), message.path()));
    definitions.insert(name, schema);

    reference(message)
}

fn field_schema(field: &FieldDescriptor, definitions: &mut Map<String, Value>) -> Value {
    let mut schema = match field.kind() {
        Kind::Message(entry) if field.is_map() => {
            let value = kind_schema(&entry.map_entry_value_field().kind(), definitions);
            json!({ "type": "object", "additionalProperties": value })
        }
        kind if field.is_list() => {
            json!({ "type": "array", "items": kind_schema(&kind, definitions) })
        }
        kind => kind_schema(&kind, definitions),
    };

    add_description(&mut schema, comment(&field.parent_file(), field.path()));
    if let Some(oneof) = field
        .containing_oneof()
        .filter(|oneof| !oneof.is_synthetic())
    {
        add_description(
            &mut schema,
            Some(format!("Only one field of `{}` may be set.", oneof.name())),
        );
    }
    if let Some(options) = options_json(&field.options()) {
        schema["x-options"] = options;
    }

    schema
}

fn kind_schema(kind: &Kind, definitions: &mut Map<String, Value>) -> Value {
    match kind {
        Kind::Double | Kind::Float => json!({ "type": "number" }),
        Kind::Int32
        | Kind::Int64
        | Kind::Uint32
        | Kind::Uint64
        | Kind::Sint32
        | Kind::Sint64
        | Kind::Fixed32
        | Kind::Fixed64
        | Kind::Sfixed32
        | Kind::Sfixed64 => json!({ "type": "integer" }),
        Kind::Bool => json!({ "type": "boolean" }),
        Kind::String => json!({ "type": "string" }),
        Kind::Bytes => json!({ "type": "string", "contentEncoding": "base64" }),
        Kind::Enum(enumeration) => {
            let names: Vec<String> = enumeration
                .values()
                .map(|value| value.name().to_string())
                .collect();
            json!({ "type": "string", "enum": names })
        }
        Kind::Message(message) => well_known_schema(message, definitions)
            .unwrap_or_else(|| message_schema(message, definitions)),
    }
}

/// Returns the schema of the well-known types that have their own JSON format.
fn well_known_schema(
    message: &MessageDescriptor,
    definitions: &mut Map<String, Value>,
) -> Option<Value> {
    match message.full_name() {
        "google.protobuf.Timestamp" => Some(json!({ "type": "string", "format": "date-time" })),
        "google.protobuf.Duration" | "google.protobuf.FieldMask" => {
            Some(json!({ "type": "string" }))
        }
        "google.protobuf.Struct"
        | "google.protobuf.Value"
        | "google.protobuf.ListValue"
        | "google.protobuf.Any" => Some(json!({})),
        "google.protobuf.DoubleValue"
        | "google.protobuf.FloatValue"
        | "google.protobuf.Int64Value"
        | "google.protobuf.UInt64Value"
        | "google.protobuf.Int32Value"
        | "google.protobuf.UInt32Value"
        | "google.protobuf.BoolValue"
        | "google.protobuf.StringValue"
        | "google.protobuf.BytesValue" => {
            let value = message.get_field(1)?;
            Some(kind_schema(&value.kind(), definitions))
        }
        _ => None,
    }
}

fn reference(message: &MessageDescriptor) -> Value {
    json!({ "$ref": format!("#/$defs/{}", message.full_name()) })
}

fn add_description(schema: &mut Value, description: Option<String>) {
    let Some(description) = description else {
        return;
    };

    let description = match schema.get("description").and_then(Value::as_str) {
        Some(existing) => format!("{existing}\n{description}"),
        None => description,
    };
    schema["description"] = Value::String(description);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Schema;

    #[test]
    fn test_json_schema() {
        struct TestCase {
            name: &'static str,
            given_message: &'static str,
            given_field: &'static str,
            expected_schema: Value,
        }

        let test_cases = vec![
            TestCase {
                name: "success: scalar",
                given_message: "schema.Scalars",
                given_field: "count",
                expected_schema: json!({ "type": "integer" }),
            },
            TestCase {
                name: "success: bytes",
                given_message: "schema.Scalars",
                given_field: "data",
                expected_schema: json!({ "type": "string", "contentEncoding": "base64" }),
            },
            TestCase {
                name: "success: repeated message",
                given_message: "schema.Lists",
                given_field: "items",
                expected_schema: json!({ "type": "array", "items": { "$ref": "#/$defs/schema.Item" } }),
            },
            TestCase {
                name: "success: enum",
                given_message: "schema.Colored",
                given_field: "color",
                expected_schema: json!({ "type": "string", "enum": ["COLOR_UNSPECIFIED", "COLOR_RED"] }),
            },
            TestCase {
                name: "success: map",
                given_message: "schema.Labels",
                given_field: "counts",
                expected_schema: json!({ "type": "object", "additionalProperties": { "type": "integer" } }),
            },
            TestCase {
                name: "success: recursive message",
                given_message: "schema.Tree",
                given_field: "children",
                expected_schema: json!({ "type": "array", "items": { "$ref": "#/$defs/schema.Tree" } }),
            },
            TestCase {
                name: "success: oneof",
                given_message: "schema.Choice",
                given_field: "id",
                expected_schema: json!({ "type": "string", "description": "Only one field of `target` may be set." }),
            },
            TestCase {
                name: "success: timestamp",
                given_message: "schema.Choice",
                given_field: "createdAt",
                expected_schema: json!({ "type": "string", "format": "date-time" }),
            },
            TestCase {
                name: "success: comment as description",
                given_message: "schema.User",
                given_field: "displayName",
                expected_schema: json!({ "type": "string", "description": "The display name." }),
            },
            TestCase {
                name: "success: field options",
                given_message: "schema.Annotated",
                given_field: "id",
                expected_schema: json!({
                    "type": "string",
                    "x-options": { "deprecated": true, "[schema.example]": "order-1" },
                }),
            },
        ];

        let schema = Schema::from_files(vec!["."], vec!["test_files/schema.proto"]).unwrap();

        for test_case in test_cases {
            let message = schema.message(test_case.given_message).unwrap();

            let json_schema = json_schema(&message);

            let field_schema =
                &json_schema["$defs"][test_case.given_message]["properties"][test_case.given_field];
            assert_eq!(
                field_schema, &test_case.expected_schema,
                "{}",
                test_case.name
            );
        }
    }
}

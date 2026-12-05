mod example;
mod json_schema;

pub use example::example;
pub use json_schema::json_schema;

use prost_reflect::{DynamicMessage, FileDescriptor};
use serde_json::Value;

/// Returns the comment written above a service, method, message or field in
/// the proto file.
pub fn comment(file: &FileDescriptor, path: &[i32]) -> Option<String> {
    let source_code_info = file.file_descriptor_proto().source_code_info.as_ref()?;
    let location = source_code_info
        .location
        .iter()
        .find(|location| location.path == path)?;
    let comment = location.leading_comments.as_deref()?.trim();

    (!comment.is_empty()).then(|| comment.to_string())
}

/// Returns the options of a service, method or field, like `google.api.http`,
/// as JSON, or `None` when none are set.
#[must_use]
pub fn options_json(options: &DynamicMessage) -> Option<Value> {
    let json = serde_json::to_value(options).ok()?;
    json.as_object()
        .is_some_and(|options| !options.is_empty())
        .then_some(json)
}

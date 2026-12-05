mod reflection;

use crate::client::Client;
use crate::error::{Error, Result};
use crate::message::Metadata;
use prost::Message;
use prost_reflect::{DescriptorPool, MessageDescriptor, MethodDescriptor, ServiceDescriptor};
use std::path::Path;

/// The services, methods and messages of a set of proto files.
#[derive(Default, Debug, Clone)]
pub struct Schema {
    pool: DescriptorPool,
}

impl Schema {
    /// Compiles the proto files, looking up imports in the include paths.
    ///
    /// # Errors
    ///
    /// Errors if the proto files cannot be compiled.
    pub fn from_files(
        includes: impl IntoIterator<Item = impl AsRef<Path>>,
        files: impl IntoIterator<Item = impl AsRef<Path>>,
    ) -> Result<Self> {
        // protox::compile drops custom options like google.api.http.
        let pool = protox::Compiler::new(includes)
            .map_err(Error::Compile)?
            .open_files(files)
            .map_err(Error::Compile)?
            .descriptor_pool();
        Ok(Self { pool })
    }

    /// Loads the proto files from the client's server with server reflection,
    /// sending the metadata with each request.
    ///
    /// # Errors
    ///
    /// Errors if the server does not support reflection or answers with an error.
    pub async fn from_reflection(client: &Client, metadata: &Metadata) -> Result<Self> {
        let files = reflection::file_descriptor_set(client.channel(), metadata).await?;
        Self::from_descriptor_set(&files.encode_to_vec())
    }

    /// Loads the proto files from an encoded file descriptor set, like the
    /// output of `protoc --descriptor_set_out` or `buf build -o`.
    ///
    /// # Errors
    ///
    /// Errors if the bytes are not a valid file descriptor set.
    pub fn from_descriptor_set(bytes: &[u8]) -> Result<Self> {
        let pool = DescriptorPool::decode(bytes).map_err(Error::DescriptorSet)?;
        Ok(Self { pool })
    }

    /// Returns all services, sorted by their full name.
    #[must_use]
    pub fn services(&self) -> Vec<ServiceDescriptor> {
        let mut services: Vec<ServiceDescriptor> = self.pool.services().collect();
        services.sort_by(|a, b| a.full_name().cmp(b.full_name()));
        services
    }

    /// Returns a service by its full name like `proto.Greeter`.
    #[must_use]
    pub fn service(&self, name: &str) -> Option<ServiceDescriptor> {
        self.pool.get_service_by_name(name)
    }

    /// Returns the methods of a service, sorted by their full name.
    #[must_use]
    pub fn methods(&self, service: &ServiceDescriptor) -> Vec<MethodDescriptor> {
        let mut methods: Vec<MethodDescriptor> = service.methods().collect();
        methods.sort_by(|a, b| a.full_name().cmp(b.full_name()));
        methods
    }

    /// Returns a method by its full name like `proto.Greeter.SayHello` or
    /// `proto.Greeter/SayHello`.
    #[must_use]
    pub fn method(&self, full_name: &str) -> Option<MethodDescriptor> {
        let (service_name, method_name) = full_name.rsplit_once(['/', '.'])?;
        self.service(service_name)?
            .methods()
            .find(|method| method.name() == method_name)
    }

    /// Returns a message by its full name like `proto.HelloRequest`.
    #[must_use]
    pub fn message(&self, name: &str) -> Option<MessageDescriptor> {
        self.pool.get_message_by_name(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_method() {
        struct TestCase {
            name: &'static str,
            given_full_name: &'static str,
            expected_method: Option<&'static str>,
        }

        let test_cases = vec![
            TestCase {
                name: "success: dot form",
                given_full_name: "proto.TestService.Simple",
                expected_method: Some("proto.TestService.Simple"),
            },
            TestCase {
                name: "success: slash form",
                given_full_name: "proto.TestService/Simple",
                expected_method: Some("proto.TestService.Simple"),
            },
            TestCase {
                name: "failure: no service part",
                given_full_name: "Simple",
                expected_method: None,
            },
            TestCase {
                name: "failure: unknown method",
                given_full_name: "proto.TestService.Unknown",
                expected_method: None,
            },
        ];

        let schema = Schema::from_files(vec!["."], vec!["test_files/test.proto"]).unwrap();

        for test_case in test_cases {
            let method = schema.method(test_case.given_full_name);

            let full_name = method.as_ref().map(MethodDescriptor::full_name);
            assert_eq!(full_name, test_case.expected_method, "{}", test_case.name);
        }
    }

    #[test]
    fn test_custom_options_are_kept() {
        struct TestCase {
            name: &'static str,
            given_method: &'static str,
            expected_json: &'static str,
        }

        let test_cases = vec![TestCase {
            name: "success: method option is kept",
            given_method: "options.OrderService.GetOrder",
            expected_json: r#"{"[options.http]":{"get":"/v1/orders/{id}"}}"#,
        }];

        let schema = Schema::from_files(vec!["."], vec!["test_files/options.proto"]).unwrap();

        for test_case in test_cases {
            let method = schema.method(test_case.given_method).unwrap();

            let json = serde_json::to_string(&method.options()).unwrap();
            assert_eq!(json, test_case.expected_json, "{}", test_case.name);
        }
    }

    #[test]
    fn test_from_descriptor_set() {
        struct TestCase {
            name: &'static str,
            given_bytes: Vec<u8>,
            expected_error: bool,
            expected_options: Option<&'static str>,
        }

        let options_file = protox::Compiler::new(["."])
            .unwrap()
            .include_imports(true)
            .open_file("test_files/options.proto")
            .unwrap()
            .encode_file_descriptor_set();

        let test_cases = vec![
            TestCase {
                name: "success: custom option is kept",
                given_bytes: options_file,
                expected_error: false,
                expected_options: Some(r#"{"[options.http]":{"get":"/v1/orders/{id}"}}"#),
            },
            TestCase {
                name: "failure: invalid bytes",
                given_bytes: vec![0xff, 0xff],
                expected_error: true,
                expected_options: None,
            },
        ];

        for test_case in test_cases {
            let schema = Schema::from_descriptor_set(&test_case.given_bytes);

            assert_eq!(
                schema.is_err(),
                test_case.expected_error,
                "{}",
                test_case.name
            );
            let options = schema
                .ok()
                .and_then(|schema| schema.method("options.OrderService.GetOrder"))
                .map(|method| serde_json::to_string(&method.options()).unwrap());
            assert_eq!(
                options.as_deref(),
                test_case.expected_options,
                "{}",
                test_case.name
            );
        }
    }
}

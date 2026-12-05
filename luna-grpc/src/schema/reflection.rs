use crate::error::{Error, Result};
use crate::message::Metadata;
use tonic::{transport::Channel, Code};

/// A file descriptor set that keeps each file as the bytes the server sent,
/// so custom options are not lost.
#[derive(Clone, PartialEq, prost::Message)]
pub(crate) struct RawFileDescriptorSet {
    #[prost(bytes = "vec", repeated, tag = "1")]
    pub file: Vec<Vec<u8>>,
}

/// Returns the files of all services of the server, with their dependencies.
pub(crate) async fn file_descriptor_set(
    channel: Channel,
    metadata: &Metadata,
) -> Result<RawFileDescriptorSet> {
    let v1_result = v1::file_descriptor_set(channel.clone(), metadata).await;

    let v1_unimplemented =
        matches!(&v1_result, Err(Error::Status(status)) if status.code() == Code::Unimplemented);
    if v1_unimplemented {
        if let Ok(files) = v1alpha::file_descriptor_set(channel, metadata).await {
            return Ok(files);
        }
    }

    v1_result
}

/// Defines the reflection client of one protocol version. Both versions have
/// the same messages, generated in different modules.
macro_rules! reflection_protocol {
    ($version:ident) => {
        mod $version {
            use super::RawFileDescriptorSet;
            use crate::error::{Error, Result};
            use crate::message::Metadata;
            use prost::Message;
            use prost_types::FileDescriptorProto;
            use std::collections::HashMap;
            use tokio_stream::StreamExt;
            use tonic::transport::Channel;
            use tonic_reflection::pb::$version::{
                server_reflection_client::ServerReflectionClient,
                server_reflection_request::MessageRequest,
                server_reflection_response::MessageResponse, ServerReflectionRequest,
            };

            type Client = ServerReflectionClient<Channel>;

            /// Returns the files of all services of the server, with their dependencies.
            pub(super) async fn file_descriptor_set(
                channel: Channel,
                metadata: &Metadata,
            ) -> Result<RawFileDescriptorSet> {
                let mut client = ServerReflectionClient::new(channel);
                let mut files = HashMap::new();

                for service in list_services(&mut client, metadata).await? {
                    if service.contains("ServerReflection") {
                        continue;
                    }
                    let request = MessageRequest::FileContainingSymbol(service);
                    for file in request_files(&mut client, metadata, request).await? {
                        add_with_dependencies(&mut client, metadata, file, &mut files).await?;
                    }
                }

                Ok(RawFileDescriptorSet {
                    file: files.into_values().collect(),
                })
            }

            /// Adds the file and requests the dependencies that are still missing.
            async fn add_with_dependencies(
                client: &mut Client,
                metadata: &Metadata,
                raw_file: Vec<u8>,
                files: &mut HashMap<String, Vec<u8>>,
            ) -> Result<()> {
                let file = FileDescriptorProto::decode(raw_file.as_slice())
                    .map_err(|err| Error::Reflection(format!("invalid file descriptor: {err}")))?;
                files.insert(file.name().to_string(), raw_file);

                for dependency in file.dependency {
                    if files.contains_key(&dependency) {
                        continue;
                    }
                    let request = MessageRequest::FileByFilename(dependency);
                    for raw_dependency in request_files(client, metadata, request).await? {
                        Box::pin(add_with_dependencies(
                            client,
                            metadata,
                            raw_dependency,
                            files,
                        ))
                        .await?;
                    }
                }

                Ok(())
            }

            async fn list_services(
                client: &mut Client,
                metadata: &Metadata,
            ) -> Result<Vec<String>> {
                let request = MessageRequest::ListServices(String::new());
                match send(client, metadata, request).await? {
                    MessageResponse::ListServicesResponse(response) => Ok(response
                        .service
                        .into_iter()
                        .map(|service| service.name)
                        .collect()),
                    _ => Err(Error::Reflection(String::from("unexpected response"))),
                }
            }

            async fn request_files(
                client: &mut Client,
                metadata: &Metadata,
                request: MessageRequest,
            ) -> Result<Vec<Vec<u8>>> {
                match send(client, metadata, request).await? {
                    MessageResponse::FileDescriptorResponse(response) => {
                        Ok(response.file_descriptor_proto)
                    }
                    _ => Err(Error::Reflection(String::from("unexpected response"))),
                }
            }

            /// Sends one reflection request and returns the server's answer.
            async fn send(
                client: &mut Client,
                metadata: &Metadata,
                message: MessageRequest,
            ) -> Result<MessageResponse> {
                let request = ServerReflectionRequest {
                    host: String::new(),
                    message_request: Some(message),
                };
                let mut request = tonic::Request::new(tokio_stream::once(request));
                *request.metadata_mut() = metadata.inner.clone();

                let mut responses = client.server_reflection_info(request).await?.into_inner();
                let response = responses
                    .next()
                    .await
                    .ok_or(Error::Reflection(String::from("no response")))??;

                match response.message_response {
                    Some(MessageResponse::ErrorResponse(error)) => {
                        Err(Error::Reflection(error.error_message))
                    }
                    Some(response) => Ok(response),
                    None => Err(Error::Reflection(String::from("empty response"))),
                }
            }
        }
    };
}

reflection_protocol!(v1);
reflection_protocol!(v1alpha);

mod codec;
pub mod tls;

use crate::error::{Error, Result};
use crate::message::{Message, Request, ResponsePart};
use codec::DynamicCodec;
use futures_util::stream::{self, BoxStream};
use http::uri::PathAndQuery;
use prost_reflect::MethodDescriptor;
use std::pin::Pin;
use tls::TlsConfig;
use tokio_stream::{Stream, StreamExt};
use tonic::transport::{Channel, Uri};
use tonic::{Status, Streaming, client::Grpc};

/// A stream of the headers, messages and trailers of a `gRPC` response.
pub type ResponseStream = Pin<Box<dyn Stream<Item = Result<ResponsePart>> + Send>>;

/// A `gRPC` client for one server that calls methods of any kind. Cloning it
/// is cheap and reuses the connection.
#[derive(Clone, Debug)]
pub struct Client {
    channel: Channel,
}

impl Client {
    /// Creates a client for the server address. It connects on the first call.
    /// Without TLS the connection is unencrypted.
    ///
    /// # Errors
    ///
    /// Errors if the address is invalid or the TLS config cannot be applied.
    pub fn new(address: &str, tls: Option<TlsConfig>) -> Result<Self> {
        let uri = Uri::try_from(address).map_err(|_| Error::InvalidAddress(address.to_string()))?;
        let builder = Channel::builder(uri);

        let channel = match tls {
            Some(tls) => builder.tls_config(tls.0)?.connect_lazy(),
            None => builder.connect_lazy(),
        };

        Ok(Self { channel })
    }

    /// Returns the connection to the server.
    pub(crate) fn channel(&self) -> Channel {
        self.channel.clone()
    }

    /// Sends a request to a method of any kind and returns its responses.
    /// Client- and bidirectional-streaming methods send it as their only message.
    pub async fn send(&self, request: Request) -> ResponseStream {
        let messages = tokio_stream::iter(vec![request.clone()]);
        self.call(request, messages).await
    }

    /// Calls a method of any kind and returns its responses. Unary and
    /// server-streaming methods send `head`, client- and bidirectional-streaming
    /// methods send `messages` with the headers of `head`.
    pub async fn call<S>(&self, head: Request, messages: S) -> ResponseStream
    where
        S: Stream<Item = Request> + Send + 'static,
    {
        let mut grpc = Grpc::new(self.channel());
        if let Err(err) = grpc.ready().await {
            return error_stream(Error::Transport(err));
        }

        let method = head.method().clone();
        let path = path(&method);
        let codec = DynamicCodec::new(method.clone());

        // Unary and server-streaming methods are streams of one message on the
        // wire, so all kinds share one call that keeps headers and trailers apart.
        let messages: BoxStream<'static, Request> = if method.is_client_streaming() {
            Box::pin(messages)
        } else {
            Box::pin(tokio_stream::once(head.clone()))
        };
        let request = streaming_request(&head, messages);
        let response = grpc.streaming(request, path, codec).await;
        response_stream(response)
    }
}

/// Returns the `/package.Service/Method` path of a method.
fn path(method: &MethodDescriptor) -> PathAndQuery {
    let path = format!("/{}/{}", method.parent_service().full_name(), method.name());
    PathAndQuery::try_from(path).expect("service and method names are valid paths")
}

/// Builds a streaming request from the messages with the headers of `head`.
fn streaming_request<S>(head: &Request, messages: S) -> tonic::Request<S> {
    let mut request = tonic::Request::new(messages);
    *request.metadata_mut() = head.metadata().inner.clone();
    request
}

/// Returns the headers, the messages and then the trailers of a response.
fn response_stream(
    response: std::result::Result<tonic::Response<Streaming<Message>>, Status>,
) -> ResponseStream {
    let response = match response {
        Ok(response) => response,
        Err(status) => return error_stream(status.into()),
    };

    let headers = ResponsePart::Headers(response.metadata().clone().into());
    let messages = response.into_inner();

    let rest = stream::unfold(Some(messages), |messages| async move {
        let mut messages = messages?;
        match messages.message().await {
            Ok(Some(message)) => Some((Ok(ResponsePart::Message(message)), Some(messages))),
            Ok(None) => match messages.trailers().await {
                Ok(Some(trailers)) => Some((Ok(ResponsePart::Trailers(trailers.into())), None)),
                Ok(None) => None,
                Err(status) => Some((Err(status.into()), None)),
            },
            Err(status) => Some((Err(status.into()), None)),
        }
    });

    Box::pin(tokio_stream::once(Ok(headers)).chain(rest))
}

fn error_stream(err: Error) -> ResponseStream {
    Box::pin(tokio_stream::once(Err(err)))
}

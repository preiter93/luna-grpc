pub mod client;
pub mod describe;
pub mod error;
pub mod message;
pub mod schema;

pub use client::{tls::TlsConfig, Client, ResponseStream};
pub use error::{Error, Result};
pub use message::{Message, Metadata, Request, Response};
pub use schema::Schema;

pub use tonic::{Code, Status};

pub use prost_reflect::MessageDescriptor;
pub use prost_reflect::MethodDescriptor;
pub use prost_reflect::ServiceDescriptor;

pub mod client;
pub mod describe;
pub mod error;
pub mod message;
pub mod schema;

pub use client::{Client, ResponseStream, tls::TlsConfig};
pub use error::{Error, Result};
pub use message::{Message, Metadata, Request, ResponsePart};
pub use schema::Schema;

pub use tonic::{Code, Status};

pub use prost_reflect::MessageDescriptor;
pub use prost_reflect::MethodDescriptor;
pub use prost_reflect::ServiceDescriptor;

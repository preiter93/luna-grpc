# luna-grpc

Load a gRPC schema from proto files, server reflection or a file descriptor set, describe its services and messages, and call any of its methods with JSON, without generated code.

```rust
use luna_grpc::{Client, Metadata, Request, ResponsePart, Schema};
use tokio_stream::StreamExt;

let client = Client::new("http://localhost:50051", None)?;
let schema = Schema::from_reflection(&client, &Metadata::new()).await?;

let method = schema.method("proto.Greeter.SayHello").ok_or("method not found")?;
let request = Request::from_json(method, r#"{"name":"luna"}"#)?;

let mut responses = client.send(request).await;
while let Some(response) = responses.next().await {
    match response? {
        ResponsePart::Headers(headers) => println!("headers: {}", serde_json::to_string(&headers)?),
        ResponsePart::Message(message) => println!("{}", message.to_json()?),
        ResponsePart::Trailers(trailers) => println!("trailers: {}", serde_json::to_string(&trailers)?),
    }
}
```

## Examples

```sh
cargo run --example reflection -- http://localhost:50051
cargo run --example call -- http://localhost:50051 proto.Greeter.SayHello '{"name":"luna"}'
```

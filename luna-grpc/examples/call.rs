use luna_grpc::{Client, Metadata, Request, ResponsePart, Schema, describe};
use std::error::Error;
use tokio_stream::StreamExt;

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let address = args.next().ok_or("missing address")?;
    let method_name = args.next().ok_or("missing method")?;

    let client = Client::new(&address, None)?;
    let schema = Schema::from_reflection(&client, &Metadata::new()).await?;
    let method = schema.method(&method_name).ok_or("method not found")?;

    let json = match args.next() {
        Some(json) => json,
        None => describe::example(&method.input()).to_json()?,
    };
    let request = Request::from_json(method, &json)?;

    let mut responses = client.send(request).await;
    while let Some(response) = responses.next().await {
        match response? {
            ResponsePart::Headers(headers) => {
                println!("headers: {}", serde_json::to_string(&headers)?)
            }
            ResponsePart::Message(message) => println!("{}", message.to_json()?),
            ResponsePart::Trailers(trailers) => {
                println!("trailers: {}", serde_json::to_string(&trailers)?)
            }
        }
    }

    Ok(())
}

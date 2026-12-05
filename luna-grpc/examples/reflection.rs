use luna_grpc::{Client, Metadata, Schema};
use std::error::Error;

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let address = std::env::args()
        .nth(1)
        .unwrap_or(String::from("http://localhost:50051"));

    let client = Client::new(&address, None)?;
    let schema = Schema::from_reflection(&client, &Metadata::new()).await?;

    for service in schema.services() {
        println!("{}", service.full_name());
        for method in schema.methods(&service) {
            println!("  {}", method.name());
        }
    }

    Ok(())
}

use futures::StreamExt;
use luna_grpc::{
    Client, Metadata, MethodDescriptor, Request, Schema, ServiceDescriptor, TlsConfig,
    describe::{comment, example, json_schema, options_json},
};
use rmcp::{
    ServerHandler, ServiceExt,
    handler::server::{
        router::tool::{ToolRoute, ToolRouter},
        tool::IntoCallToolResult,
        wrapper::Parameters,
    },
    model::{Implementation, ServerCapabilities, ServerConfig, Tool},
    tool, tool_handler, tool_router,
    transport::stdio,
};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    error::Error,
    future::Future,
    pin::Pin,
    sync::{Arc, RwLock},
    time::Duration,
};
/// The address used when neither the agent nor the options give one.
const DEFAULT_ADDRESS: &str = "http://localhost:50051";

/// The most responses `call_method` returns.
const MAX_RESPONSES: usize = 100;

/// How long `call_method` and `reflect` wait for the server, since some streams never end.
const MAX_WAIT: Duration = Duration::from_secs(30);

const INSTRUCTIONS: &str = "\
Use list_services to find a gRPC service, list_services with that service to find a method, \
describe_method to get the JSON Schema and an example of its request, \
and call_method to send it, or call_command, if offered, to get a command the user can run themselves. \
Use reflect to load the services of a server with server reflection.";

/// Returns the headers that are sent with every call and reflection.
pub type HeadersBuilder = Arc<dyn Fn() -> Vec<(String, String)> + Send + Sync>;

/// Builds a shell command that sends a request, from the method, the request
/// as JSON, the headers the agent gave and the server address.
pub type CommandBuilder =
    Arc<dyn Fn(&MethodDescriptor, &str, &BTreeMap<String, String>, &str) -> String + Send + Sync>;

/// Runs an extra tool with its arguments. An error marks the call as failed.
pub type ExtraToolCall = Arc<
    dyn Fn(Value) -> Pin<Box<dyn Future<Output = Result<String, String>> + Send>> + Send + Sync,
>;

/// A tool offered next to the built-in ones.
#[derive(Clone)]
pub struct ExtraTool {
    pub name: String,

    pub description: String,

    /// The JSON Schema of the tool's arguments.
    pub input_schema: serde_json::Map<String, Value>,

    pub call: ExtraToolCall,
}

/// The protos and defaults the MCP server starts with.
#[derive(Clone)]
pub struct Options {
    /// The protos, until `reflect` loads the ones of a server.
    pub schema: Schema,
    /// The server address used when the agent gives none.
    pub address: Option<String>,
    /// The TLS config of calls, or `None` for unencrypted connections.
    pub tls: Option<TlsConfig>,
    /// Returns the headers sent before the agent's ones. It runs for every
    /// request, so short-lived tokens stay fresh.
    pub headers: Option<HeadersBuilder>,
    /// Builds the command that `call_command` returns. Without it, the tool is
    /// not offered.
    pub command: Option<CommandBuilder>,
    /// Text added to the built-in server instructions.
    pub instructions: Option<String>,
    pub tools: Vec<ExtraTool>,
}

impl Options {
    /// Returns options for the protos without any defaults.
    #[must_use]
    pub fn new(schema: Schema) -> Self {
        Self {
            schema,
            address: None,
            tls: None,
            headers: None,
            command: None,
            instructions: None,
            tools: Vec::new(),
        }
    }
}

/// Runs the MCP server on stdin and stdout until the client disconnects.
///
/// # Errors
///
/// Errors if the connection to the client fails.
pub async fn run(options: Options) -> Result<(), Box<dyn Error>> {
    let session = Arc::new(RwLock::new(Session {
        descriptor: options.schema.clone(),
        address: None,
    }));

    let mut tool_router = LunaServer::tool_router();
    if options.command.is_none() {
        tool_router.remove_route("call_command");
    }

    for tool in &options.tools {
        tool_router.add_route(extra_tool_route(tool.clone()));
    }

    let server = LunaServer {
        options,
        session,
        tool_router,
    };
    server.serve(stdio()).await?.waiting().await?;

    Ok(())
}

#[derive(Clone)]
struct LunaServer {
    options: Options,
    /// The protos and default address, replaced by `reflect`.
    session: Arc<RwLock<Session>>,
    tool_router: ToolRouter<Self>,
}

#[derive(Clone)]
struct Session {
    descriptor: Schema,
    /// The server the protos were reflected from, used as the default address.
    address: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
struct ListServicesRequest {
    /// The full service name, for example proto.Greeter, to list its methods in detail
    service: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
struct DescribeMethodRequest {
    /// The full method name, for example proto.Greeter.SayHello
    method: String,
}

#[derive(Deserialize, JsonSchema)]
struct CallMethodRequest {
    /// The full method name, for example proto.Greeter.SayHello
    method: String,
    /// The request message as JSON, as described by describe_method
    request: Value,
    /// Additional headers, for example {"x-trace-id": "abc"}. They are sent as given.
    #[serde(default)]
    headers: BTreeMap<String, String>,
    /// The server address, for example http://localhost:50051. Defaults to the reflected server, the default address, or http://localhost:50051.
    address: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
struct ReflectRequest {
    /// The server address, for example http://localhost:50051. Defaults to the default address, or http://localhost:50051.
    address: Option<String>,
    /// Additional headers, for example {"x-trace-id": "abc"}. They are sent as given.
    #[serde(default)]
    headers: BTreeMap<String, String>,
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for LunaServer {
    fn get_info(&self) -> ServerConfig {
        let instructions = match &self.options.instructions {
            Some(instructions) => format!("{INSTRUCTIONS}\n\n{instructions}"),
            None => INSTRUCTIONS.to_string(),
        };

        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new(
                "luna-grpc-mcp",
                env!("CARGO_PKG_VERSION"),
            ))
            .with_instructions(instructions)
    }
}

fn extra_tool_route(tool: ExtraTool) -> ToolRoute<LunaServer> {
    let call = tool.call;

    ToolRoute::new_dyn(
        Tool::new(tool.name, tool.description, tool.input_schema),
        move |context| {
            let arguments = Value::Object(context.arguments.unwrap_or_default());
            let result = call(arguments);

            Box::pin(async move { result.await.into_call_tool_result() })
        },
    )
}

#[tool_router]
impl LunaServer {
    #[tool(
        description = "Lists the loaded gRPC services, from the protos the server started with or from the server reflected with reflect. Without a service, returns each service with the first line of its comment and its method names. With a service, returns its methods with their kind, comments and options like google.api.http."
    )]
    async fn list_services(
        &self,
        Parameters(request): Parameters<ListServicesRequest>,
    ) -> Result<String, String> {
        let descriptor = self.session().descriptor;
        let Some(name) = request.service else {
            return Ok(services_json(&descriptor).to_string());
        };

        let service = descriptor
            .service(&name)
            .ok_or(format!("service {name} not found"))?;
        Ok(service_json(&descriptor, &service).to_string())
    }

    #[tool(
        description = "Loads the gRPC services of a server with server reflection. The other tools then use these services instead of the protos the server started with, and the server as their default address, until the session ends. Returns the services like list_services."
    )]
    async fn reflect(
        &self,
        Parameters(request): Parameters<ReflectRequest>,
    ) -> Result<String, String> {
        let address = request
            .address
            .or(self.options.address.clone())
            .unwrap_or(DEFAULT_ADDRESS.to_string());

        let client =
            Client::new(&address, self.options.tls.clone()).map_err(|err| error_message(&err))?;
        let mut metadata = Metadata::new();
        for (key, value) in self.headers(request.headers) {
            metadata
                .insert_ascii(&key, &value)
                .map_err(|err| error_message(&err))?;
        }

        let descriptor =
            tokio::time::timeout(MAX_WAIT, Schema::from_reflection(&client, &metadata))
                .await
                .map_err(|_| format!("no response within {} seconds", MAX_WAIT.as_secs()))?
                .map_err(|err| error_message(&err))?;
        let services = services_json(&descriptor);

        *self.session.write().unwrap() = Session {
            descriptor,
            address: Some(address),
        };
        Ok(services.to_string())
    }

    #[tool(
        description = "Describes a gRPC method: its kind, comment, options like google.api.http, the JSON Schema of its request and response, and an example request"
    )]
    async fn describe_method(
        &self,
        Parameters(request): Parameters<DescribeMethodRequest>,
    ) -> Result<String, String> {
        let descriptor = self.session().descriptor;
        let method = descriptor
            .method(&request.method)
            .ok_or(format!("method {} not found", request.method))?;

        let example =
            serde_json::to_value(example(&method.input())).map_err(|err| error_message(&err))?;

        let description = json!({
            "method": method.full_name(),
            "kind": method_kind(&method),
            "description": comment(&method.parent_file(), method.path()),
            "options": options_json(&method.options()),
            "request_schema": json_schema(&method.input()),
            "response_schema": json_schema(&method.output()),
            "example_request": example,
        });
        Ok(description.to_string())
    }

    #[tool(
        description = "Calls a gRPC method and returns the responses received within 30 seconds as a JSON array (at most 100). Client and bidirectional streaming methods send the request as their only message."
    )]
    async fn call_method(
        &self,
        Parameters(request): Parameters<CallMethodRequest>,
    ) -> Result<String, String> {
        let session = self.session();
        let address = self.address(&session, request.address);
        let method = session
            .descriptor
            .method(&request.method)
            .ok_or(format!("method {} not found", request.method))?;

        let mut call_request = Request::from_json(method, &request.request.to_string())
            .map_err(|err| error_message(&err))?;
        for (key, value) in self.headers(request.headers) {
            call_request
                .insert_metadata(&key, &value)
                .map_err(|err| error_message(&err))?;
        }

        let client =
            Client::new(&address, self.options.tls.clone()).map_err(|err| error_message(&err))?;

        let mut messages = Vec::new();
        let collect = async {
            let mut responses = client.send(call_request).await;

            while let Some(response) = responses.next().await {
                let response = response.map_err(|err| error_message(&err))?;
                let Some(message) = response.into_message() else {
                    continue;
                };
                let message = serde_json::to_value(&message).map_err(|err| error_message(&err))?;
                messages.push(message);
                if messages.len() == MAX_RESPONSES {
                    break;
                }
            }
            Ok::<(), String>(())
        };
        let result = tokio::time::timeout(MAX_WAIT, collect).await;

        // A stream that is still open after the time limit returns what arrived so far.
        match result {
            Ok(result) => result?,
            Err(_) if messages.is_empty() => {
                return Err(format!("no response within {} seconds", MAX_WAIT.as_secs()));
            }
            Err(_) => {}
        }

        Ok(Value::Array(messages).to_string())
    }

    #[tool(
        description = "Returns a shell command that sends the request, without sending it, so the user can run it themselves"
    )]
    async fn call_command(
        &self,
        Parameters(request): Parameters<CallMethodRequest>,
    ) -> Result<String, String> {
        let command = self
            .options
            .command
            .clone()
            .ok_or("call_command is not available")?;
        let session = self.session();
        let method = session
            .descriptor
            .method(&request.method)
            .ok_or(format!("method {} not found", request.method))?;

        let address = self.address(&session, request.address);

        Ok(command(
            &method,
            &request.request.to_string(),
            &request.headers,
            &address,
        ))
    }
}

impl LunaServer {
    /// Returns the current protos and default address.
    fn session(&self) -> Session {
        self.session.read().unwrap().clone()
    }

    /// Returns the given address, or else the reflected server, the one from
    /// the options, or [`DEFAULT_ADDRESS`].
    fn address(&self, session: &Session, address: Option<String>) -> String {
        address
            .or(session.address.clone())
            .or(self.options.address.clone())
            .unwrap_or(DEFAULT_ADDRESS.to_string())
    }

    /// Returns the headers from the options followed by the given ones.
    fn headers(&self, headers: BTreeMap<String, String>) -> Vec<(String, String)> {
        let mut all_headers = self
            .options
            .headers
            .as_ref()
            .map(|default_headers| default_headers())
            .unwrap_or_default();
        all_headers.extend(headers);
        all_headers
    }
}

/// Returns each service with the first line of its comment and its method
/// names, short enough for large configs.
fn services_json(descriptor: &Schema) -> Value {
    let services: Vec<Value> = descriptor
        .services()
        .iter()
        .map(|service| {
            let methods: Vec<String> = descriptor
                .methods(service)
                .iter()
                .map(|method| method.name().to_string())
                .collect();

            json!({
                "service": service.full_name(),
                "description": comment(&service.parent_file(), service.path())
                    .and_then(|comment| comment.lines().next().map(str::to_string)),
                "methods": methods,
            })
        })
        .collect();

    Value::Array(services)
}

/// Returns a service with its methods' kind, full comments and options.
fn service_json(descriptor: &Schema, service: &ServiceDescriptor) -> Value {
    let methods: Vec<Value> = descriptor
        .methods(service)
        .iter()
        .map(|method| {
            json!({
                "method": method.full_name(),
                "kind": method_kind(method),
                "description": comment(&method.parent_file(), method.path()),
                "options": options_json(&method.options()),
            })
        })
        .collect();

    json!({
        "service": service.full_name(),
        "description": comment(&service.parent_file(), service.path()),
        "options": options_json(&service.options()),
        "methods": methods,
    })
}

fn method_kind(method: &MethodDescriptor) -> &'static str {
    match (method.is_client_streaming(), method.is_server_streaming()) {
        (false, false) => "unary",
        (false, true) => "server streaming",
        (true, false) => "client streaming",
        (true, true) => "bidirectional streaming",
    }
}

/// Returns an error and its causes, one per line.
fn error_message(err: &dyn Error) -> String {
    let mut message = err.to_string();

    let mut source = err.source();
    while let Some(cause) = source {
        message.push_str(&format!("\n  caused by: {cause}"));
        source = cause.source();
    }
    message
}

use pmcp::server::adapters::{GenericTransportAdapter, TransportAdapter};
use pmcp::server::builder::ServerCoreBuilder;
use pmcp::server::core::{ProtocolHandler, ServerCore};
use pmcp::shared::{Transport as TransportTrait, TransportMessage};
use pmcp::{Error, ServerCapabilities, SimpleTool};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use tokio::process::Command;
use tracing_subscriber::EnvFilter;

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GlobalOptions {
    #[serde(default)]
    actor: Option<String>,
    #[serde(default)]
    db: Option<String>,
    #[serde(default)]
    json: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListArgs {
    #[serde(default)]
    assignee: Option<String>,
    #[serde(default)]
    limit: Option<u32>,
    #[serde(default)]
    priority: Option<u8>,
    #[serde(default)]
    status: Option<String>,
    #[serde(default, rename = "type")]
    issue_type: Option<String>,
    #[serde(flatten)]
    global: GlobalOptions,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReadyArgs {
    #[serde(default)]
    assignee: Option<String>,
    #[serde(default)]
    limit: Option<u32>,
    #[serde(default)]
    priority: Option<u8>,
    #[serde(flatten)]
    global: GlobalOptions,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ShowArgs {
    id: String,
    #[serde(flatten)]
    global: GlobalOptions,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateArgs {
    title: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    design: Option<String>,
    #[serde(default)]
    acceptance: Option<String>,
    #[serde(default)]
    labels: Option<Vec<String>>,
    #[serde(default)]
    assignee: Option<String>,
    #[serde(default)]
    priority: Option<u8>,
    #[serde(default, rename = "type")]
    issue_type: Option<String>,
    #[serde(flatten)]
    global: GlobalOptions,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UpdateArgs {
    id: String,
    #[serde(default)]
    acceptance_criteria: Option<String>,
    #[serde(default)]
    assignee: Option<String>,
    #[serde(default)]
    design: Option<String>,
    #[serde(default)]
    notes: Option<String>,
    #[serde(default)]
    priority: Option<u8>,
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    title: Option<String>,
    #[serde(flatten)]
    global: GlobalOptions,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CloseArgs {
    ids: Vec<String>,
    #[serde(default)]
    reason: Option<String>,
    #[serde(flatten)]
    global: GlobalOptions,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct InitArgs {
    #[serde(default)]
    prefix: Option<String>,
    #[serde(flatten)]
    global: GlobalOptions,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExportArgs {
    #[serde(default)]
    format: Option<String>,
    #[serde(default)]
    output: Option<String>,
    #[serde(default)]
    status: Option<String>,
    #[serde(flatten)]
    global: GlobalOptions,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ImportArgs {
    #[serde(default)]
    dry_run: Option<bool>,
    #[serde(default)]
    input: Option<String>,
    #[serde(default)]
    resolve_collisions: Option<bool>,
    #[serde(default)]
    skip_existing: Option<bool>,
    #[serde(default)]
    strict: Option<bool>,
    #[serde(flatten)]
    global: GlobalOptions,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DepAddArgs {
    issue_id: String,
    depends_on_id: String,
    #[serde(default)]
    #[serde(rename = "type")]
    dependency_type: Option<String>,
    #[serde(flatten)]
    global: GlobalOptions,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DepRemoveArgs {
    issue_id: String,
    depends_on_id: String,
    #[serde(flatten)]
    global: GlobalOptions,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DepTreeArgs {
    #[serde(default)]
    issue_id: Option<String>,
    #[serde(flatten)]
    global: GlobalOptions,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SimpleGlobalArgs {
    #[serde(flatten)]
    global: GlobalOptions,
}

macro_rules! register_beads_tools {
    ($builder:expr) => {{
        $builder
            .tool("bd-list", list_tool())
            .tool("bd-ready", ready_tool())
            .tool("bd-show", show_tool())
            .tool("bd-create", create_tool())
            .tool("bd-update", update_tool())
            .tool("bd-close", close_tool())
            .tool("bd-blocked", blocked_tool())
            .tool("bd-stats", stats_tool())
            .tool("bd-quickstart", quickstart_tool())
            .tool("bd-version", version_tool())
            .tool("bd-init", init_tool())
            .tool("bd-export", export_tool())
            .tool("bd-import", import_tool())
            .tool("bd-dep-add", dep_add_tool())
            .tool("bd-dep-remove", dep_remove_tool())
            .tool("bd-dep-cycles", dep_cycles_tool())
            .tool("bd-dep-tree", dep_tree_tool())
    }};
}

fn build_server_core() -> Result<ServerCore, Error> {
    let builder = ServerCoreBuilder::new()
        .name("bd-mcp-wrapper")
        .version(env!("CARGO_PKG_VERSION"))
        .capabilities(ServerCapabilities::tools_only());
    let builder = register_beads_tools!(builder);
    builder.build()
}

#[derive(Debug)]
struct LoggingTransport<T> {
    inner: T,
    enabled: bool,
    label: &'static str,
}

impl<T> LoggingTransport<T> {
    fn new(label: &'static str, inner: T) -> Self {
        let enabled = std::env::var("BEADS_MCP_TRACE")
            .map(|value| value != "0")
            .unwrap_or(false);
        Self {
            inner,
            enabled,
            label,
        }
    }

    fn log(&self, direction: &str, message: &TransportMessage) {
        if !self.enabled {
            return;
        }

        let summary = match message {
            TransportMessage::Request { request, .. } => match request {
                pmcp::types::Request::Client(client_req) => match client_req.as_ref() {
                    pmcp::types::ClientRequest::Initialize(_) => "client initialize".to_string(),
                    pmcp::types::ClientRequest::ListTools(_) => "client tools/list".to_string(),
                    pmcp::types::ClientRequest::CallTool(call) => {
                        format!("client tools/call {}", call.name)
                    }
                    other => format!("client request {:?}", other),
                },
                pmcp::types::Request::Server(server_req) => {
                    format!("server request {:?}", server_req)
                }
            },
            TransportMessage::Response(response) => {
                format!("response id {:?}", response.id)
            }
            TransportMessage::Notification(notification) => {
                format!("notification {:?}", notification)
            }
        };

        let payload = serde_json::to_string_pretty(message)
            .unwrap_or_else(|error| format!("<serde error: {error}>"));

        eprintln!("[mcp:{}] {} {}", self.label, direction, summary);
        eprintln!("[mcp:{}] {} payload:\n{}", self.label, direction, payload);
    }
}

#[pmcp::async_trait]
impl<T> TransportTrait for LoggingTransport<T>
where
    T: TransportTrait + Send + Sync + std::fmt::Debug,
{
    async fn send(&mut self, message: TransportMessage) -> pmcp::Result<()> {
        self.log("send", &message);
        self.inner.send(message).await
    }

    async fn receive(&mut self) -> pmcp::Result<TransportMessage> {
        let message = self.inner.receive().await?;
        self.log("recv", &message);
        Ok(message)
    }

    async fn close(&mut self) -> pmcp::Result<()> {
        self.inner.close().await
    }

    fn is_connected(&self) -> bool {
        self.inner.is_connected()
    }

    fn transport_type(&self) -> &'static str {
        self.inner.transport_type()
    }
}

#[tokio::main]
async fn main() -> Result<(), Error> {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .with_writer(std::io::stderr)
        .try_init();

    let server = std::sync::Arc::new(build_server_core()?);
    let handler: std::sync::Arc<dyn ProtocolHandler> = server.clone();
    let transport = LoggingTransport::new("stdio", pmcp::shared::StdioTransport::new());
    let adapter = GenericTransportAdapter::new(transport);

    let result = adapter.serve(handler).await;

    match result {
        Ok(()) => {
            if !server.is_initialized().await {
                let message = "No MCP initialize request received. Ensure stdin uses 'Content-Length' framing per https://modelcontextprotocol.io/specification/2025-06-18/basic/transports#stdio";
                eprintln!("{message}");
                Err(Error::validation(message))
            } else {
                Ok(())
            }
        }
        Err(err) => {
            eprintln!(
                "beads-mcp stdio transport error: {err}.\nEnsure input follows MCP stdio framing with Content-Length headers: https://modelcontextprotocol.io/specification/2025-06-18/basic/transports#stdio"
            );
            Err(err)
        }
    }
}

fn list_tool() -> SimpleTool<
    impl Fn(
        Value,
        pmcp::RequestHandlerExtra,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Value, Error>> + Send>>
    + Send
    + Sync,
> {
    SimpleTool::new("bd-list", |args, _extra| {
        Box::pin(async move {
            let params: ListArgs = deserialize_args(args)?;
            let mut cmd = vec!["list".to_string()];
            push_opt(&mut cmd, "--assignee", params.assignee);
            push_opt(&mut cmd, "--limit", params.limit);
            push_opt(&mut cmd, "--priority", params.priority);
            push_opt(&mut cmd, "--status", params.status);
            push_opt(&mut cmd, "--type", params.issue_type);
            append_global(&mut cmd, &params.global);
            run_bd(cmd).await
        })
    })
    .with_description("List issues with optional filters.")
    .with_schema({
        let mut props = Map::new();
        props.insert(
            "assignee".into(),
            json!({"type": "string", "description": "Filter by assignee"}),
        );
        props.insert(
            "limit".into(),
            json!({"type": "integer", "minimum": 1, "description": "Maximum number of issues"}),
        );
        props.insert(
            "priority".into(),
            json!({"type": "integer", "minimum": 0, "maximum": 4, "description": "Priority filter (0-4)"}),
        );
        props.insert(
            "status".into(),
            json!({"type": "string", "description": "Filter by status"}),
        );
        props.insert(
            "type".into(),
            json!({"type": "string", "description": "Filter by issue type"}),
        );
        schema(props, &[])
    })
}

fn ready_tool() -> SimpleTool<
    impl Fn(
        Value,
        pmcp::RequestHandlerExtra,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Value, Error>> + Send>>
    + Send
    + Sync,
> {
    SimpleTool::new("bd-ready", |args, _extra| {
        Box::pin(async move {
            let params: ReadyArgs = deserialize_args(args)?;
            let mut cmd = vec!["ready".to_string()];
            push_opt(&mut cmd, "--assignee", params.assignee);
            push_opt(&mut cmd, "--limit", params.limit);
            push_opt(&mut cmd, "--priority", params.priority);
            append_global(&mut cmd, &params.global);
            run_bd(cmd).await
        })
    })
    .with_description("Show ready work without blockers.")
    .with_schema({
        let mut props = Map::new();
        props.insert(
            "assignee".into(),
            json!({"type": "string", "description": "Filter by assignee"}),
        );
        props.insert(
            "limit".into(),
            json!({"type": "integer", "minimum": 1, "description": "Maximum number of issues (default 10)"}),
        );
        props.insert(
            "priority".into(),
            json!({"type": "integer", "minimum": 0, "maximum": 4, "description": "Priority filter"}),
        );
        schema(props, &[])
    })
}

fn show_tool() -> SimpleTool<
    impl Fn(
        Value,
        pmcp::RequestHandlerExtra,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Value, Error>> + Send>>
    + Send
    + Sync,
> {
    SimpleTool::new("bd-show", |args, _extra| {
        Box::pin(async move {
            let params: ShowArgs = deserialize_args(args)?;
            let mut cmd = vec!["show".to_string(), params.id];
            append_global(&mut cmd, &params.global);
            run_bd(cmd).await
        })
    })
    .with_description("Show details for a single issue.")
    .with_schema({
        let mut props = Map::new();
        props.insert(
            "id".into(),
            json!({"type": "string", "description": "Issue identifier", "minLength": 1}),
        );
        schema(props, &["id"])
    })
}

fn create_tool() -> SimpleTool<
    impl Fn(
        Value,
        pmcp::RequestHandlerExtra,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Value, Error>> + Send>>
    + Send
    + Sync,
> {
    SimpleTool::new("bd-create", |args, _extra| {
        Box::pin(async move {
            let params: CreateArgs = deserialize_args(args)?;
            let mut cmd = vec!["create".to_string(), params.title];
            push_opt(&mut cmd, "--description", params.description);
            push_opt(&mut cmd, "--design", params.design);
            push_opt(&mut cmd, "--acceptance", params.acceptance);
            if let Some(labels) = params.labels {
                if !labels.is_empty() {
                    push_opt(&mut cmd, "--labels", Some(labels.join(",")));
                }
            }
            push_opt(&mut cmd, "--assignee", params.assignee);
            push_opt(&mut cmd, "--priority", params.priority);
            push_opt(&mut cmd, "--type", params.issue_type);
            append_global(&mut cmd, &params.global);
            run_bd(cmd).await
        })
    })
    .with_description("Create a new issue.")
    .with_schema({
        let mut props = Map::new();
        props.insert(
            "title".into(),
            json!({"type": "string", "description": "Issue title", "minLength": 1}),
        );
        props.insert(
            "description".into(),
            json!({"type": "string", "description": "Issue description"}),
        );
        props.insert(
            "design".into(),
            json!({"type": "string", "description": "Design notes"}),
        );
        props.insert(
            "acceptance".into(),
            json!({"type": "string", "description": "Acceptance criteria"}),
        );
        props.insert(
            "labels".into(),
            json!({"type": "array", "items": {"type": "string"}, "description": "Labels to apply"}),
        );
        props.insert(
            "assignee".into(),
            json!({"type": "string", "description": "Assign issue to this user"}),
        );
        props.insert(
            "priority".into(),
            json!({"type": "integer", "minimum": 0, "maximum": 4, "description": "Priority level (0-4, 0=highest)"}),
        );
        props.insert(
            "type".into(),
            json!({"type": "string", "description": "Issue type (bug|feature|task|epic|chore)"}),
        );
        schema(props, &["title"])
    })
}

fn update_tool() -> SimpleTool<
    impl Fn(
        Value,
        pmcp::RequestHandlerExtra,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Value, Error>> + Send>>
    + Send
    + Sync,
> {
    SimpleTool::new("bd-update", |args, _extra| {
        Box::pin(async move {
            let params: UpdateArgs = deserialize_args(args)?;
            let mut cmd = vec!["update".to_string(), params.id];
            push_opt(
                &mut cmd,
                "--acceptance-criteria",
                params.acceptance_criteria,
            );
            push_opt(&mut cmd, "--assignee", params.assignee);
            push_opt(&mut cmd, "--design", params.design);
            push_opt(&mut cmd, "--notes", params.notes);
            push_opt(&mut cmd, "--priority", params.priority);
            push_opt(&mut cmd, "--status", params.status);
            push_opt(&mut cmd, "--title", params.title);
            append_global(&mut cmd, &params.global);
            run_bd(cmd).await
        })
    })
    .with_description("Update properties of an existing issue.")
    .with_schema({
        let mut props = Map::new();
        props.insert(
            "id".into(),
            json!({"type": "string", "description": "Issue identifier", "minLength": 1}),
        );
        props.insert(
            "acceptanceCriteria".into(),
            json!({"type": "string", "description": "New acceptance criteria"}),
        );
        props.insert(
            "assignee".into(),
            json!({"type": "string", "description": "New assignee"}),
        );
        props.insert(
            "design".into(),
            json!({"type": "string", "description": "Updated design notes"}),
        );
        props.insert(
            "notes".into(),
            json!({"type": "string", "description": "Additional notes"}),
        );
        props.insert(
            "priority".into(),
            json!({"type": "integer", "minimum": 0, "maximum": 4, "description": "New priority"}),
        );
        props.insert(
            "status".into(),
            json!({"type": "string", "description": "New status"}),
        );
        props.insert(
            "title".into(),
            json!({"type": "string", "description": "New title"}),
        );
        schema(props, &["id"])
    })
}

fn close_tool() -> SimpleTool<
    impl Fn(
        Value,
        pmcp::RequestHandlerExtra,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Value, Error>> + Send>>
    + Send
    + Sync,
> {
    SimpleTool::new("bd-close", |args, _extra| {
        Box::pin(async move {
            let params: CloseArgs = deserialize_args(args)?;
            if params.ids.is_empty() {
                return Err(Error::validation(
                    "At least one issue id must be provided",
                ));
            }
            let mut cmd = Vec::with_capacity(2 + params.ids.len());
            cmd.push("close".to_string());
            cmd.extend(params.ids);
            push_opt(&mut cmd, "--reason", params.reason);
            append_global(&mut cmd, &params.global);
            run_bd(cmd).await
        })
    })
    .with_description("Close one or more issues with an optional reason.")
    .with_schema({
        let mut props = Map::new();
        props.insert(
            "ids".into(),
            json!({"type": "array", "items": {"type": "string"}, "minItems": 1, "description": "Issue identifiers"}),
        );
        props.insert(
            "reason".into(),
            json!({"type": "string", "description": "Reason for closing"}),
        );
        schema(props, &["ids"])
    })
}

fn blocked_tool() -> SimpleTool<
    impl Fn(
        Value,
        pmcp::RequestHandlerExtra,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Value, Error>> + Send>>
    + Send
    + Sync,
> {
    SimpleTool::new("bd-blocked", |args, _extra| {
        Box::pin(async move {
            let params: SimpleGlobalArgs = deserialize_args(args)?;
            let mut cmd = vec!["blocked".to_string()];
            append_global(&mut cmd, &params.global);
            run_bd(cmd).await
        })
    })
    .with_description("Show blocked issues.")
    .with_schema(schema(Map::new(), &[]))
}

fn stats_tool() -> SimpleTool<
    impl Fn(
        Value,
        pmcp::RequestHandlerExtra,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Value, Error>> + Send>>
    + Send
    + Sync,
> {
    SimpleTool::new("bd-stats", |args, _extra| {
        Box::pin(async move {
            let params: SimpleGlobalArgs = deserialize_args(args)?;
            let mut cmd = vec!["stats".to_string()];
            append_global(&mut cmd, &params.global);
            run_bd(cmd).await
        })
    })
    .with_description("Show aggregate statistics.")
    .with_schema(schema(Map::new(), &[]))
}

fn quickstart_tool() -> SimpleTool<
    impl Fn(
        Value,
        pmcp::RequestHandlerExtra,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Value, Error>> + Send>>
    + Send
    + Sync,
> {
    SimpleTool::new("bd-quickstart", |args, _extra| {
        Box::pin(async move {
            let params: SimpleGlobalArgs = deserialize_args(args)?;
            let mut cmd = vec!["quickstart".to_string()];
            append_global(&mut cmd, &params.global);
            run_bd(cmd).await
        })
    })
    .with_description("Display the quick start guide.")
    .with_schema(schema(Map::new(), &[]))
}

fn version_tool() -> SimpleTool<
    impl Fn(
        Value,
        pmcp::RequestHandlerExtra,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Value, Error>> + Send>>
    + Send
    + Sync,
> {
    SimpleTool::new("bd-version", |args, _extra| {
        Box::pin(async move {
            let params: SimpleGlobalArgs = deserialize_args(args)?;
            let mut cmd = vec!["version".to_string()];
            append_global(&mut cmd, &params.global);
            run_bd(cmd).await
        })
    })
    .with_description("Show bd version information.")
    .with_schema(schema(Map::new(), &[]))
}

fn init_tool() -> SimpleTool<
    impl Fn(
        Value,
        pmcp::RequestHandlerExtra,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Value, Error>> + Send>>
    + Send
    + Sync,
> {
    SimpleTool::new("bd-init", |args, _extra| {
        Box::pin(async move {
            let params: InitArgs = deserialize_args(args)?;
            let mut cmd = vec!["init".to_string()];
            push_opt(&mut cmd, "--prefix", params.prefix);
            append_global(&mut cmd, &params.global);
            run_bd(cmd).await
        })
    })
    .with_description("Initialize bd in the current directory.")
    .with_schema({
        let mut props = Map::new();
        props.insert(
            "prefix".into(),
            json!({"type": "string", "description": "Custom issue prefix"}),
        );
        schema(props, &[])
    })
}

fn export_tool() -> SimpleTool<
    impl Fn(
        Value,
        pmcp::RequestHandlerExtra,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Value, Error>> + Send>>
    + Send
    + Sync,
> {
    SimpleTool::new("bd-export", |args, _extra| {
        Box::pin(async move {
            let params: ExportArgs = deserialize_args(args)?;
            let mut cmd = vec!["export".to_string()];
            push_opt(&mut cmd, "--format", params.format);
            push_opt(&mut cmd, "--output", params.output);
            push_opt(&mut cmd, "--status", params.status);
            append_global(&mut cmd, &params.global);
            run_bd(cmd).await
        })
    })
    .with_description("Export issues to JSONL.")
    .with_schema({
        let mut props = Map::new();
        props.insert(
            "format".into(),
            json!({"type": "string", "description": "Export format (default jsonl)"}),
        );
        props.insert(
            "output".into(),
            json!({"type": "string", "description": "Output file path, stdout by default"}),
        );
        props.insert(
            "status".into(),
            json!({"type": "string", "description": "Filter by status"}),
        );
        schema(props, &[])
    })
}

fn import_tool() -> SimpleTool<
    impl Fn(
        Value,
        pmcp::RequestHandlerExtra,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Value, Error>> + Send>>
    + Send
    + Sync,
> {
    SimpleTool::new("bd-import", |args, _extra| {
        Box::pin(async move {
            let params: ImportArgs = deserialize_args(args)?;
            let mut cmd = vec!["import".to_string()];
            push_flag(&mut cmd, "--dry-run", params.dry_run);
            push_opt(&mut cmd, "--input", params.input);
            push_flag(&mut cmd, "--resolve-collisions", params.resolve_collisions);
            push_flag(&mut cmd, "--skip-existing", params.skip_existing);
            push_flag(&mut cmd, "--strict", params.strict);
            append_global(&mut cmd, &params.global);
            run_bd(cmd).await
        })
    })
    .with_description("Import issues from JSONL.")
    .with_schema({
        let mut props = Map::new();
        props.insert(
            "dryRun".into(),
            json!({"type": "boolean", "description": "Preview changes without updating"}),
        );
        props.insert(
            "input".into(),
            json!({"type": "string", "description": "Input file path, stdin by default"}),
        );
        props.insert(
            "resolveCollisions".into(),
            json!({"type": "boolean", "description": "Automatically resolve ID collisions"}),
        );
        props.insert(
            "skipExisting".into(),
            json!({"type": "boolean", "description": "Skip existing issues instead of updating"}),
        );
        props.insert(
            "strict".into(),
            json!({"type": "boolean", "description": "Fail on dependency errors"}),
        );
        schema(props, &[])
    })
}

fn dep_add_tool() -> SimpleTool<
    impl Fn(
        Value,
        pmcp::RequestHandlerExtra,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Value, Error>> + Send>>
    + Send
    + Sync,
> {
    SimpleTool::new("bd-dep-add", |args, _extra| {
        Box::pin(async move {
            let params: DepAddArgs = deserialize_args(args)?;
            let mut cmd = vec![
                "dep".to_string(),
                "add".to_string(),
                params.issue_id,
                params.depends_on_id,
            ];
            push_opt(&mut cmd, "--type", params.dependency_type);
            append_global(&mut cmd, &params.global);
            run_bd(cmd).await
        })
    })
    .with_description("Add a dependency between issues.")
    .with_schema({
        let mut props = Map::new();
        props.insert(
            "issueId".into(),
            json!({"type": "string", "description": "Issue that depends on another", "minLength": 1}),
        );
        props.insert(
            "dependsOnId".into(),
            json!({"type": "string", "description": "Issue that is depended on", "minLength": 1}),
        );
        props.insert(
            "type".into(),
            json!({"type": "string", "enum": ["blocks", "related", "parent-child", "discovered-from"], "description": "Dependency type"}),
        );
        schema(props, &["issueId", "dependsOnId"])
    })
}

fn dep_remove_tool() -> SimpleTool<
    impl Fn(
        Value,
        pmcp::RequestHandlerExtra,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Value, Error>> + Send>>
    + Send
    + Sync,
> {
    SimpleTool::new("bd-dep-remove", |args, _extra| {
        Box::pin(async move {
            let params: DepRemoveArgs = deserialize_args(args)?;
            let mut cmd = vec![
                "dep".to_string(),
                "remove".to_string(),
                params.issue_id,
                params.depends_on_id,
            ];
            append_global(&mut cmd, &params.global);
            run_bd(cmd).await
        })
    })
    .with_description("Remove a dependency between issues.")
    .with_schema({
        let mut props = Map::new();
        props.insert(
            "issueId".into(),
            json!({"type": "string", "description": "Issue that depends on another", "minLength": 1}),
        );
        props.insert(
            "dependsOnId".into(),
            json!({"type": "string", "description": "Issue that is depended on", "minLength": 1}),
        );
        schema(props, &["issueId", "dependsOnId"])
    })
}

fn dep_cycles_tool() -> SimpleTool<
    impl Fn(
        Value,
        pmcp::RequestHandlerExtra,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Value, Error>> + Send>>
    + Send
    + Sync,
> {
    SimpleTool::new("bd-dep-cycles", |args, _extra| {
        Box::pin(async move {
            let params: SimpleGlobalArgs = deserialize_args(args)?;
            let mut cmd = vec!["dep".to_string(), "cycles".to_string()];
            append_global(&mut cmd, &params.global);
            run_bd(cmd).await
        })
    })
    .with_description("Detect dependency cycles.")
    .with_schema(schema(Map::new(), &[]))
}

fn dep_tree_tool() -> SimpleTool<
    impl Fn(
        Value,
        pmcp::RequestHandlerExtra,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Value, Error>> + Send>>
    + Send
    + Sync,
> {
    SimpleTool::new("bd-dep-tree", |args, _extra| {
        Box::pin(async move {
            let params: DepTreeArgs = deserialize_args(args)?;
            let mut cmd = vec!["dep".to_string(), "tree".to_string()];
            if let Some(id) = params.issue_id {
                cmd.push(id);
            }
            append_global(&mut cmd, &params.global);
            run_bd(cmd).await
        })
    })
    .with_description("Show dependency tree for an issue.")
    .with_schema({
        let mut props = Map::new();
        props.insert(
            "issueId".into(),
            json!({"type": "string", "description": "Issue identifier to start the tree from"}),
        );
        schema(props, &[])
    })
}

fn deserialize_args<T: for<'de> Deserialize<'de>>(value: Value) -> Result<T, Error> {
    serde_json::from_value(value)
        .map_err(|err| Error::validation(format!("Invalid arguments: {err}")))
}

fn push_opt<T: ToString>(args: &mut Vec<String>, flag: &str, value: Option<T>) {
    if let Some(val) = value {
        args.push(flag.to_string());
        args.push(val.to_string());
    }
}

fn push_flag(args: &mut Vec<String>, flag: &str, value: Option<bool>) {
    if value.unwrap_or(false) {
        args.push(flag.to_string());
    }
}

fn append_global(args: &mut Vec<String>, global: &GlobalOptions) {
    if let Some(actor) = &global.actor {
        args.push("--actor".to_string());
        args.push(actor.clone());
    }
    if let Some(db) = &global.db {
        args.push("--db".to_string());
        args.push(db.clone());
    }
    if global.json.unwrap_or(false) {
        args.push("--json".to_string());
    }
}

async fn run_bd(arguments: Vec<String>) -> Result<Value, Error> {
    let output = Command::new("bd")
        .args(&arguments)
        .output()
        .await
        .map_err(|err| Error::internal(format!("Failed to execute bd: {err}")))?;

    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    let mut cmd = Vec::with_capacity(arguments.len() + 1);
    cmd.push("bd".to_string());
    cmd.extend(arguments.clone());
    let display = cmd
        .iter()
        .map(|part| shell_escape(part))
        .collect::<Vec<_>>()
        .join(" ");

    if !output.status.success() {
        let message = if !stderr.is_empty() {
            stderr
        } else if !stdout.is_empty() {
            stdout
        } else {
            "bd command failed".to_string()
        };
        return Err(Error::internal(format!(
            "bd command failed ({display}): {message}"
        )));
    }

    let mut result = json!({
        "command": {
            "argv": cmd,
            "display": display,
        },
        "success": true,
        "exitCode": output.status.code(),
        "stdout": stdout.clone(),
    });

    if !stderr.is_empty() {
        result["stderr"] = Value::String(stderr);
    }

    if let Some(parsed) = parse_json_output(&stdout) {
        result["parsedOutput"] = parsed;
    }

    Ok(result)
}

fn parse_json_output(stdout: &str) -> Option<Value> {
    let trimmed = stdout.trim();
    if trimmed.is_empty() {
        return None;
    }

    if let Ok(value) = serde_json::from_str::<Value>(trimmed) {
        return Some(value);
    }

    let mut values = Vec::new();
    for line in trimmed.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        match serde_json::from_str::<Value>(line) {
            Ok(val) => values.push(val),
            Err(_) => return None,
        }
    }

    if values.is_empty() {
        None
    } else {
        Some(Value::Array(values))
    }
}

fn schema(mut properties: Map<String, Value>, required: &[&str]) -> Value {
    add_global_properties(&mut properties);

    let mut schema = Map::new();
    schema.insert("type".into(), Value::String("object".into()));
    schema.insert("properties".into(), Value::Object(properties));
    schema.insert("additionalProperties".into(), Value::Bool(false));

    if !required.is_empty() {
        schema.insert(
            "required".into(),
            Value::Array(
                required
                    .iter()
                    .map(|s| Value::String((*s).to_string()))
                    .collect(),
            ),
        );
    }

    Value::Object(schema)
}

fn add_global_properties(properties: &mut Map<String, Value>) {
    properties.insert(
        "actor".into(),
        json!({"type": "string", "description": "Override actor name for audit trail"}),
    );
    properties.insert(
        "db".into(),
        json!({"type": "string", "description": "Custom database path"}),
    );
    properties.insert(
        "json".into(),
        json!({"type": "boolean", "description": "Request JSON output from bd"}),
    );
}

fn shell_escape(part: &str) -> String {
    if part.is_empty() {
        return "''".to_string();
    }
    if part
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '/' | '.' | ':'))
    {
        part.to_string()
    } else {
        format!("'{}'", part.replace('\'', "'\"'\"'"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pmcp::error::TransportError;
    use pmcp::server::adapters::TransportAdapter;
    use pmcp::shared::TransportMessage;
    use pmcp::types::{ClientRequest, Request};
    use pmcp::{
        CallToolResult, Client, ClientCapabilities, Content, RequestHandlerExtra, ToolHandler,
        Transport, async_trait,
    };
    use serde_json::{Value, json};
    use std::error::Error;
    use std::fmt;
    use std::path::{Path, PathBuf};
    use std::sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, Ordering},
    };
    use tokio::sync::{Mutex, OwnedSemaphorePermit, Semaphore, mpsc};
    use tokio::time::Duration;
    use tokio_util::sync::CancellationToken;

    static WORKSPACE_SEMAPHORE: OnceLock<Arc<Semaphore>> = OnceLock::new();

    struct TestWorkspace {
        dir: tempfile::TempDir,
        previous_dir: PathBuf,
        _permit: OwnedSemaphorePermit,
    }

    impl TestWorkspace {
        async fn new() -> std::io::Result<Self> {
            let semaphore = WORKSPACE_SEMAPHORE
                .get_or_init(|| Arc::new(Semaphore::new(1)))
                .clone();
            let permit = semaphore
                .acquire_owned()
                .await
                .expect("workspace semaphore closed");

            let previous_dir = std::env::current_dir()?;
            let dir = tempfile::tempdir()?;
            std::env::set_current_dir(dir.path())?;
            Ok(Self {
                dir,
                previous_dir,
                _permit: permit,
            })
        }

        fn path(&self) -> &Path {
            self.dir.path()
        }
    }

    impl Drop for TestWorkspace {
        fn drop(&mut self) {
            let _ = std::env::set_current_dir(&self.previous_dir);
        }
    }

    fn next_extra(counter: &mut u64) -> RequestHandlerExtra {
        *counter += 1;
        RequestHandlerExtra::new(format!("test-{}", counter), CancellationToken::new())
    }

    fn assert_success(tool: &str, value: &Value) {
        let success = value
            .get("success")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if !success {
            panic!("{tool} reported failure: {value}");
        }
        if let Some(error) = value.get("error") {
            panic!("{tool} returned error metadata: {error}");
        }
    }

    const MCP_TIMEOUT: Duration = Duration::from_secs(10);

    struct MemoryTransport {
        name: &'static str,
        rx: Mutex<mpsc::Receiver<TransportMessage>>,
        tx: mpsc::Sender<TransportMessage>,
        closed: AtomicBool,
    }

    impl MemoryTransport {
        fn new(
            name: &'static str,
            rx: mpsc::Receiver<TransportMessage>,
            tx: mpsc::Sender<TransportMessage>,
        ) -> Self {
            Self {
                name,
                rx: Mutex::new(rx),
                tx,
                closed: AtomicBool::new(false),
            }
        }
    }

    impl fmt::Debug for MemoryTransport {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.debug_struct("MemoryTransport")
                .field("name", &self.name)
                .field("closed", &self.closed.load(Ordering::Relaxed))
                .finish()
        }
    }

    #[async_trait]
    impl Transport for MemoryTransport {
        async fn send(&mut self, message: TransportMessage) -> pmcp::Result<()> {
            if self.closed.load(Ordering::Acquire) {
                return Err(TransportError::ConnectionClosed.into());
            }

            log_transport_message(self.name, "send", &message);
            self.tx.send(message).await.map_err(|error| {
                self.closed.store(true, Ordering::Release);
                TransportError::Send(format!("{} transport send failed: {error}", self.name)).into()
            })
        }

        async fn receive(&mut self) -> pmcp::Result<TransportMessage> {
            if self.closed.load(Ordering::Acquire) {
                return Err(TransportError::ConnectionClosed.into());
            }

            let mut receiver = self.rx.lock().await;
            match receiver.recv().await {
                Some(message) => {
                    log_transport_message(self.name, "recv", &message);
                    Ok(message)
                }
                None => {
                    self.closed.store(true, Ordering::Release);
                    Err(TransportError::ConnectionClosed.into())
                }
            }
        }

        async fn close(&mut self) -> pmcp::Result<()> {
            self.closed.store(true, Ordering::Release);
            {
                let mut receiver = self.rx.lock().await;
                receiver.close();
            }
            let (replacement, _rx) = mpsc::channel(1);
            self.tx = replacement;
            Ok(())
        }

        fn is_connected(&self) -> bool {
            !self.closed.load(Ordering::Acquire)
        }

        fn transport_type(&self) -> &'static str {
            self.name
        }
    }

    fn memory_transport_pair(buffer: usize) -> (MemoryTransport, MemoryTransport) {
        let (client_to_server_tx, client_to_server_rx) = mpsc::channel(buffer);
        let (server_to_client_tx, server_to_client_rx) = mpsc::channel(buffer);

        let client =
            MemoryTransport::new("memory-client", server_to_client_rx, client_to_server_tx);
        let server =
            MemoryTransport::new("memory-server", client_to_server_rx, server_to_client_tx);

        (client, server)
    }

    fn log_transport_message(name: &str, direction: &str, message: &TransportMessage) {
        let summary = match message {
            TransportMessage::Request { request, .. } => match request {
                Request::Client(client_req) => match client_req.as_ref() {
                    ClientRequest::Initialize(_) => "client initialize".to_string(),
                    ClientRequest::ListTools(_) => "client listTools".to_string(),
                    ClientRequest::CallTool(call) => {
                        format!("client callTool {}", call.name)
                    }
                    other => format!("client request {:?}", other),
                },
                Request::Server(server_req) => format!("server request {:?}", server_req),
            },
            TransportMessage::Response(response) => {
                format!("response id {:?}", response.id)
            }
            TransportMessage::Notification(notification) => {
                format!("notification {:?}", notification)
            }
        };

        let payload = serde_json::to_string_pretty(message)
            .unwrap_or_else(|error| format!("<serde error: {error}>"));

        eprintln!("[mcp:{name}] {direction} {summary}");
        eprintln!("[mcp:{name}] {direction} payload:\n{payload}");
    }

    fn parse_tool_result_json(result: &CallToolResult) -> Value {
        let text_content = result
            .content
            .iter()
            .find_map(|content| match content {
                Content::Text { text } => Some(text.clone()),
                _ => None,
            })
            .expect("tool result should include text content");

        serde_json::from_str(&text_content).expect("tool result content should be valid JSON")
    }

    #[tokio::test]
    async fn mcp_client_lists_tools_and_runs_bd_list() -> Result<(), Box<dyn Error>> {
        let workspace = TestWorkspace::new().await?;

        let (client_transport, server_transport) = memory_transport_pair(32);
        let server = std::sync::Arc::new(build_server_core()?);
        let adapter = pmcp::server::adapters::GenericTransportAdapter::new(server_transport);
        let handler = server.clone() as std::sync::Arc<dyn pmcp::server::core::ProtocolHandler>;

        let server_handle = tokio::spawn(async move {
            if let Err(error) = adapter.serve(handler).await {
                eprintln!("server exited with error: {error:?}");
            }
        });

        let mut client = Client::new(client_transport);

        let init = tokio::time::timeout(
            MCP_TIMEOUT,
            client.initialize(ClientCapabilities::default()),
        )
        .await
        .expect("client initialization timed out")?;
        assert_eq!(init.server_info.name, "bd-mcp-wrapper");
        assert!(
            init.capabilities.tools.is_some(),
            "server did not advertise tool capabilities"
        );

        let listed_tools = tokio::time::timeout(MCP_TIMEOUT, client.list_tools(None))
            .await
            .expect("listTools timed out")?;
        assert!(
            listed_tools.tools.iter().any(|tool| tool.name == "bd-list"),
            "bd-list tool not returned by server"
        );

        let init_result = tokio::time::timeout(
            MCP_TIMEOUT,
            client.call_tool("bd-init".to_string(), json!({ "prefix": "TST" })),
        )
        .await
        .expect("bd-init timed out")?;
        assert!(
            !init_result.is_error,
            "bd-init reported error: {:?}",
            init_result.content
        );

        let db_path = workspace.path().join(".beads").join("TST.db");
        assert!(
            db_path.exists(),
            "bd-init did not produce database at {:?}",
            db_path
        );
        let db = db_path.to_string_lossy().to_string();

        for title in ["First MCP task", "Second MCP task"] {
            let create = tokio::time::timeout(
                MCP_TIMEOUT,
                client.call_tool(
                    "bd-create".to_string(),
                    json!({ "title": title, "db": db.clone(), "json": true }),
                ),
            )
            .await
            .expect("bd-create timed out")?;
            assert!(
                !create.is_error,
                "bd-create returned error for title {title}"
            );

            let create_json = parse_tool_result_json(&create);
            let created_issue = create_json
                .get("parsedOutput")
                .and_then(Value::as_object)
                .expect("bd-create should include parsedOutput object");
            assert!(
                created_issue.get("id").and_then(Value::as_str).is_some(),
                "bd-create response missing issue id"
            );
        }

        let list_result = tokio::time::timeout(
            MCP_TIMEOUT,
            client.call_tool(
                "bd-list".to_string(),
                json!({ "db": db.clone(), "json": true }),
            ),
        )
        .await
        .expect("bd-list timed out")?;
        assert!(!list_result.is_error, "bd-list returned error");

        let list_json = parse_tool_result_json(&list_result);
        let tasks = list_json
            .get("parsedOutput")
            .and_then(Value::as_array)
            .expect("bd-list should include parsedOutput array");
        assert!(
            !tasks.is_empty(),
            "bd-list did not return any tasks: {tasks:?}"
        );

        for task in tasks {
            assert!(task.is_object(), "task entries should be objects: {task:?}");
            let id = task.get("id").and_then(Value::as_str);
            let title = task.get("title").and_then(Value::as_str);
            assert!(id.is_some(), "task missing id field: {task:?}");
            assert!(title.is_some(), "task missing title field: {task:?}");
        }

        drop(client);
        server_handle.abort();
        let _ = server_handle.await;

        Ok(())
    }

    #[tokio::test]
    async fn all_tools_execute_with_real_bd() -> Result<(), Box<dyn Error>> {
        let workspace = TestWorkspace::new().await?;
        let mut counter = 0u64;

        let init = ToolHandler::handle(
            &init_tool(),
            json!({ "prefix": "TST" }),
            next_extra(&mut counter),
        )
        .await?;
        assert_success("bd-init", &init);

        let db_path = workspace.path().join(".beads").join("TST.db");
        assert!(
            db_path.exists(),
            "bd init did not create database at {:?}",
            db_path
        );
        let db = db_path.to_string_lossy().to_string();

        let list = ToolHandler::handle(
            &list_tool(),
            json!({ "db": db.clone(), "json": true }),
            next_extra(&mut counter),
        )
        .await?;
        assert_success("bd-list", &list);

        let first_create = ToolHandler::handle(
            &create_tool(),
            json!({ "title": "First issue", "db": db.clone(), "json": true }),
            next_extra(&mut counter),
        )
        .await?;
        assert_success("bd-create-1", &first_create);
        let first_id = first_create["parsedOutput"]["id"]
            .as_str()
            .expect("first issue id")
            .to_string();

        let second_create = ToolHandler::handle(
            &create_tool(),
            json!({ "title": "Second issue", "db": db.clone(), "json": true }),
            next_extra(&mut counter),
        )
        .await?;
        assert_success("bd-create-2", &second_create);
        let second_id = second_create["parsedOutput"]["id"]
            .as_str()
            .expect("second issue id")
            .to_string();

        let show = ToolHandler::handle(
            &show_tool(),
            json!({ "id": first_id.clone(), "db": db.clone(), "json": true }),
            next_extra(&mut counter),
        )
        .await?;
        assert_success("bd-show", &show);

        let update = ToolHandler::handle(
            &update_tool(),
            json!({
                "id": first_id.clone(),
                "status": "in_progress",
                "priority": 1,
                "db": db.clone(),
                "json": true
            }),
            next_extra(&mut counter),
        )
        .await?;
        assert_success("bd-update", &update);

        let ready = ToolHandler::handle(
            &ready_tool(),
            json!({ "db": db.clone(), "json": true }),
            next_extra(&mut counter),
        )
        .await?;
        assert_success("bd-ready", &ready);

        let stats = ToolHandler::handle(
            &stats_tool(),
            json!({ "db": db.clone(), "json": true }),
            next_extra(&mut counter),
        )
        .await?;
        assert_success("bd-stats", &stats);

        let dep_add = ToolHandler::handle(
            &dep_add_tool(),
            json!({
                "issueId": second_id.clone(),
                "dependsOnId": first_id.clone(),
                "type": "blocks",
                "db": db.clone(),
                "json": true
            }),
            next_extra(&mut counter),
        )
        .await?;
        assert_success("bd-dep-add", &dep_add);

        let blocked = ToolHandler::handle(
            &blocked_tool(),
            json!({ "db": db.clone(), "json": true }),
            next_extra(&mut counter),
        )
        .await?;
        assert_success("bd-blocked", &blocked);

        let dep_tree = ToolHandler::handle(
            &dep_tree_tool(),
            json!({ "issueId": second_id.clone(), "db": db.clone(), "json": true }),
            next_extra(&mut counter),
        )
        .await?;
        assert_success("bd-dep-tree", &dep_tree);

        let dep_cycles = ToolHandler::handle(
            &dep_cycles_tool(),
            json!({ "db": db.clone(), "json": true }),
            next_extra(&mut counter),
        )
        .await?;
        assert_success("bd-dep-cycles", &dep_cycles);

        let dep_remove = ToolHandler::handle(
            &dep_remove_tool(),
            json!({
                "issueId": second_id.clone(),
                "dependsOnId": first_id.clone(),
                "db": db.clone(),
                "json": true
            }),
            next_extra(&mut counter),
        )
        .await?;
        assert_success("bd-dep-remove", &dep_remove);

        let export_path = workspace.path().join("issues.jsonl");
        let export = ToolHandler::handle(
            &export_tool(),
            json!({
                "output": export_path.to_string_lossy(),
                "status": "open",
                "db": db.clone()
            }),
            next_extra(&mut counter),
        )
        .await?;
        assert_success("bd-export", &export);
        assert!(
            export_path.exists(),
            "export did not produce file at {:?}",
            export_path
        );

        let import = ToolHandler::handle(
            &import_tool(),
            json!({
                "input": export_path.to_string_lossy(),
                "dryRun": true,
                "db": db.clone(),
                "json": true
            }),
            next_extra(&mut counter),
        )
        .await?;
        assert_success("bd-import", &import);

        let close = ToolHandler::handle(
            &close_tool(),
            json!({
                "ids": [second_id.clone()],
                "reason": "completed in tests",
                "db": db.clone(),
                "json": true
            }),
            next_extra(&mut counter),
        )
        .await?;
        assert_success("bd-close", &close);

        let list_after_close = ToolHandler::handle(
            &list_tool(),
            json!({ "db": db.clone(), "json": true }),
            next_extra(&mut counter),
        )
        .await?;
        assert_success("bd-list-after-close", &list_after_close);

        let quickstart = ToolHandler::handle(
            &quickstart_tool(),
            json!({ "db": db.clone() }),
            next_extra(&mut counter),
        )
        .await?;
        assert_success("bd-quickstart", &quickstart);

        let version = ToolHandler::handle(
            &version_tool(),
            json!({ "json": true }),
            next_extra(&mut counter),
        )
        .await?;
        assert_success("bd-version", &version);

        Ok(())
    }
}

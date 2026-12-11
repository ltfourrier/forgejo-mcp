//! MCP server: tool definitions and server metadata.

use rmcp::{
    ErrorData, ServerHandler,
    handler::server::router::tool::ToolRouter,
    model::{CallToolResult, ContentBlock, Implementation, ServerCapabilities, ServerConfig},
    tool, tool_handler, tool_router,
};

use crate::forgejo::{self, ApiError};

#[derive(Clone)]
pub struct ForgejoServer {
    client: forgejo::Client,
    tool_router: ToolRouter<Self>,
}

impl ForgejoServer {
    pub fn new(client: forgejo::Client) -> Self {
        Self {
            client,
            tool_router: Self::tool_router(),
        }
    }
}

#[tool_router]
impl ForgejoServer {
    #[tool(
        description = "Get the Forgejo user that this server is authenticated as.",
        annotations(read_only_hint = true, open_world_hint = true)
    )]
    async fn get_me(&self) -> Result<CallToolResult, ErrorData> {
        match self.client.get::<serde_json::Value>("user").await {
            Ok(user) => json_result(&user),
            Err(err) => Ok(tool_error(err)),
        }
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for ForgejoServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new(
                env!("CARGO_PKG_NAME"),
                env!("CARGO_PKG_VERSION"),
            ))
            .with_instructions("Tools for working with repositories on a Forgejo instance.")
    }
}

fn json_result(value: &serde_json::Value) -> Result<CallToolResult, ErrorData> {
    let text = serde_json::to_string_pretty(value)
        .map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
    Ok(CallToolResult::success(vec![ContentBlock::text(text)]))
}

/// Forgejo errors are reported to the model as tool errors (not protocol
/// errors) so that it can see what went wrong and react.
fn tool_error(err: ApiError) -> CallToolResult {
    tracing::warn!(error = %err, "Forgejo API call failed");
    CallToolResult::error(vec![ContentBlock::text(err.to_string())])
}

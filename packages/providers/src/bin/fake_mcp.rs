//! 集成测试用的最小 MCP server：stdio 上暴露一个 echo 工具。
//! 只在 `any2ui_providers` 的测试里作为子进程启动，不参与桌面端业务。

use rmcp::handler::server::{router::tool::ToolRouter, wrapper::Parameters};
use rmcp::model::{
    CallToolResult, ContentBlock, ErrorData, Implementation, ProtocolVersion, ServerCapabilities,
    ServerConfig,
};
use rmcp::transport::stdio;
use rmcp::{ServerHandler, ServiceExt, schemars, tool, tool_handler, tool_router};
use serde::Deserialize;

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct EchoRequest {
    /// 要原样返回的文本
    text: String,
}

#[derive(Clone)]
struct FakeServer {
    tool_router: ToolRouter<Self>,
}

#[tool_router]
impl FakeServer {
    fn new() -> Self {
        Self {
            tool_router: Self::tool_router(),
        }
    }

    #[tool(description = "把传入文本回显")]
    fn echo(
        &self,
        Parameters(EchoRequest { text }): Parameters<EchoRequest>,
    ) -> Result<CallToolResult, ErrorData> {
        Ok(CallToolResult::success(vec![ContentBlock::text(format!(
            "echo: {text}"
        ))]))
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for FakeServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_protocol_version(ProtocolVersion::LATEST_WITH_INITIALIZE)
            .with_server_info(Implementation::new("fake-mcp", "0.1.0"))
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let service = FakeServer::new().serve(stdio()).await?;
    service.waiting().await?;
    Ok(())
}

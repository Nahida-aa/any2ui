//! MCP provider：一个配置 = 一个 stdio server = 一个长连接。
//! `RunningService` 必须留在结构体里，drop 掉就等于断开；工具名原样发给 server。

use std::collections::BTreeMap;
use std::path::PathBuf;

use any2ui_contracts::{ProviderError, ProviderId, ProviderKind, ToolInfo, ToolResult};
use async_trait::async_trait;
use rmcp::model::{
    CallToolRequestParams, ClientCapabilities, ClientConfig, Implementation, ProtocolVersion,
};
use rmcp::service::{RoleClient, RunningService, ServiceExt};
use rmcp::transport::child_process::{ConfigureCommandExt, TokioChildProcess};
use serde_json::Value;
use tokio::process::Command;

pub struct McpProvider {
    id: ProviderId,
    name: String,
    service: RunningService<RoleClient, ClientConfig>,
}

impl McpProvider {
    pub async fn connect(
        id: ProviderId,
        name: String,
        command: String,
        args: Vec<String>,
        cwd: Option<PathBuf>,
        env: BTreeMap<String, String>,
    ) -> Result<Self, ProviderError> {
        let child = Command::new(&command).configure(|cmd| {
            cmd.args(&args);
            if let Some(cwd) = &cwd {
                cmd.current_dir(cwd);
            }
            cmd.envs(&env);
        });
        let transport = TokioChildProcess::new(child)
            .map_err(|e| ProviderError::Spawn(format!("启动 {command} 失败: {e}")))?;

        // 不要无条件接受 draft 版本；LATEST_WITH_INITIALIZE 兼容面更稳。
        let config = ClientConfig::new(
            ClientCapabilities::default(),
            Implementation::new("any2ui", env!("CARGO_PKG_VERSION")),
        )
        .with_protocol_version(ProtocolVersion::LATEST_WITH_INITIALIZE);

        let service = config
            .serve(transport)
            .await
            .map_err(|e| ProviderError::Connect(format!("MCP 握手失败: {e}")))?;

        Ok(Self { id, name, service })
    }
}

#[async_trait]
impl super::Provider for McpProvider {
    fn id(&self) -> &ProviderId {
        &self.id
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn kind(&self) -> ProviderKind {
        ProviderKind::Mcp
    }

    async fn list_tools(&self) -> Result<Vec<ToolInfo>, ProviderError> {
        let tools = self
            .service
            .list_all_tools()
            .await
            .map_err(|e| ProviderError::ListTools(format!("tools/list 失败: {e}")))?;

        Ok(tools
            .into_iter()
            .filter(|tool| !tool.name.is_empty())
            .map(|tool| {
                let schema = tool.schema_as_json_value();
                ToolInfo::new(
                    tool.name.into_owned(),
                    tool.description.map(|d| d.into_owned()),
                )
                .with_schema(schema)
            })
            .collect())
    }

    async fn call_tool(&self, tool: &str, arguments: Value) -> Result<ToolResult, ProviderError> {
        let arguments = match arguments {
            Value::Object(map) => Some(map),
            Value::Null => None,
            other => {
                return Err(ProviderError::CallTool(format!(
                    "参数必须是 JSON 对象，实际是 {other}"
                )));
            }
        };

        let mut params = CallToolRequestParams::new(tool.to_string());
        params.arguments = arguments;

        let result = self
            .service
            .call_tool(params)
            .await
            .map_err(|e| ProviderError::CallTool(format!("tools/call 失败: {e}")))?;
        let is_error = result.is_error.unwrap_or(false);
        let content = serde_json::to_value(&result)
            .map_err(|e| ProviderError::CallTool(format!("序列化结果失败: {e}")))?;

        Ok(ToolResult { content, is_error })
    }
}

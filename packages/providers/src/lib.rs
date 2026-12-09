//! Provider 策略层：所有工具来源都实现同一个 `Provider`，UI 不关心背后是 MCP 还是 justfile。
//!
//! 运行时连接是一个 `Arc<dyn Provider>`：MCP 持有长连接，justfile 是每次调用现起进程，
//! 两者对外都只暴露 `list_tools` / `call_tool`。

pub mod justfile;
pub mod mcp;

use std::sync::Arc;

use any2ui_contracts::{
    ProviderConfig, ProviderError, ProviderId, ProviderKind, ToolInfo, ToolResult,
};
use async_trait::async_trait;
use serde_json::Value;

#[async_trait]
pub trait Provider: Send + Sync + 'static {
    fn id(&self) -> &ProviderId;
    fn name(&self) -> &str;
    fn kind(&self) -> ProviderKind;

    async fn list_tools(&self) -> Result<Vec<ToolInfo>, ProviderError>;
    async fn call_tool(&self, tool: &str, arguments: Value) -> Result<ToolResult, ProviderError>;
}

/// 按配置里的 `kind` 分派到具体实现。新增来源 = 一个变体 + 一个分支。
pub async fn connect(
    id: ProviderId,
    config: ProviderConfig,
) -> Result<Arc<dyn Provider>, ProviderError> {
    match config {
        ProviderConfig::Mcp {
            name,
            command,
            args,
            cwd,
            env,
        } => {
            let provider = mcp::McpProvider::connect(id, name, command, args, cwd, env).await?;
            Ok(Arc::new(provider))
        }
        ProviderConfig::Justfile { name, justfile } => {
            let provider = justfile::JustfileProvider::connect(id, name, justfile)?;
            Ok(Arc::new(provider))
        }
    }
}

/// UI 侧使用的运行时条目：连接句柄 + 最近一次列出的工具。
#[derive(Clone)]
pub struct ProviderRuntime {
    pub provider: Arc<dyn Provider>,
    pub config: ProviderConfig,
    pub tools: Vec<ToolInfo>,
}

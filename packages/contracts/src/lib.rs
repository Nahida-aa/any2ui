//! 与 UI / 存储 / provider 实现共享的领域类型。
//!
//! 这里只放数据形状，不放任何 IO；provider 实现与桌面端都依赖这一层。

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// 用户在 UI 里给 provider 起的稳定标识（目录里的键）。
pub type ProviderId = String;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    Mcp,
    Justfile,
}

impl ProviderKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Mcp => "MCP",
            Self::Justfile => "justfile",
        }
    }
}

/// 一个「提供商」的持久化配置。
///
/// `kind` 决定运行时用哪个实现接管；新增一种来源 = 加一个变体 + 一个实现。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProviderConfig {
    /// 通过 stdio 启动一个 MCP server，工具由 server 的 `tools/list` 给出。
    Mcp {
        name: String,
        command: String,
        #[serde(default)]
        args: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cwd: Option<PathBuf>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        env: BTreeMap<String, String>,
    },
    /// 指向任意目录下的 justfile，recipe 即工具。
    Justfile { name: String, justfile: PathBuf },
}

impl ProviderConfig {
    pub fn kind(&self) -> ProviderKind {
        match self {
            Self::Mcp { .. } => ProviderKind::Mcp,
            Self::Justfile { .. } => ProviderKind::Justfile,
        }
    }

    pub fn name(&self) -> &str {
        match self {
            Self::Mcp { name, .. } | Self::Justfile { name, .. } => name,
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.name().trim().is_empty() {
            return Err("名称不能为空".into());
        }
        match self {
            Self::Mcp { command, .. } if command.trim().is_empty() => Err("命令不能为空".into()),
            Self::Justfile { justfile, .. } if justfile.as_os_str().is_empty() => {
                Err("justfile 路径不能为空".into())
            }
            _ => Ok(()),
        }
    }
}

/// 统一后的工具描述。MCP tool 与 just recipe 都投影成这个形状，
/// UI 只需要面对一种 `input_schema`（JSON Schema object）。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ToolInfo {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// JSON Schema object，描述参数形状；justfile 由 recipe 参数生成。
    pub input_schema: Value,
}

impl ToolInfo {
    pub fn new(name: impl Into<String>, description: Option<String>) -> Self {
        Self {
            name: name.into(),
            description,
            input_schema: serde_json::json!({ "type": "object", "properties": {} }),
        }
    }

    pub fn with_schema(mut self, schema: Value) -> Self {
        self.input_schema = schema;
        self
    }
}

/// 工具调用结果。`content` 保留来源形状：
/// MCP 是 CallToolResult 的 content 数组，justfile 是 `{stdout, stderr, code}`。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ToolResult {
    pub content: Value,
    #[serde(default)]
    pub is_error: bool,
}

/// 运行时连接状态，只用于 UI 展示；不持久化。
#[derive(Clone, Debug)]
pub enum ProviderStatus {
    Idle,
    Connecting,
    Ready { tool_count: usize },
    Error(String),
}

impl ProviderStatus {
    pub fn label(&self) -> String {
        match self {
            Self::Idle => "未连接".into(),
            Self::Connecting => "连接中…".into(),
            Self::Ready { tool_count } => format!("就绪 · {tool_count} 个工具"),
            Self::Error(e) => format!("错误: {e}"),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ProviderError {
    #[error("{0}")]
    Config(String),
    #[error("{0}")]
    Spawn(String),
    #[error("{0}")]
    Connect(String),
    #[error("{0}")]
    ListTools(String),
    #[error("{0}")]
    CallTool(String),
}

//! justfile provider：把任意目录里的 justfile 暴露成一组「MCP 风格」工具。
//!
//! `just --dump --dump-format json` 给出结构化的 recipe / 参数 / 文档，
//! 我们在这一层把它投影成统一的 `ToolInfo`（带 JSON Schema），
//! 调用时再把参数拼回 `just <recipe> ...` 的 argv，不经过 shell。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use any2ui_contracts::{ProviderError, ProviderId, ProviderKind, ToolInfo, ToolResult};
use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use tokio::process::Command;

pub struct JustfileProvider {
    id: ProviderId,
    name: String,
    justfile: PathBuf,
    working_dir: PathBuf,
}

#[derive(Debug, Deserialize)]
struct JustDump {
    #[serde(default)]
    recipes: BTreeMap<String, JustRecipe>,
}

#[derive(Debug, Deserialize)]
struct JustRecipe {
    name: String,
    #[serde(default)]
    doc: Option<String>,
    #[serde(default)]
    private: bool,
    #[serde(default)]
    parameters: Vec<JustParam>,
}

#[derive(Debug, Deserialize)]
struct JustParam {
    name: String,
    #[serde(default)]
    default: Option<Value>,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    help: Option<String>,
    #[serde(default)]
    flag: bool,
}

impl JustfileProvider {
    pub fn connect(id: ProviderId, name: String, justfile: PathBuf) -> Result<Self, ProviderError> {
        let justfile = if justfile.is_absolute() {
            justfile
        } else {
            std::env::current_dir()
                .map_err(|e| ProviderError::Config(format!("无法读取当前目录: {e}")))?
                .join(justfile)
        };
        let justfile = std::fs::canonicalize(&justfile)
            .map_err(|e| ProviderError::Config(format!("justfile 不存在或不可读: {e}")))?;
        if !justfile.is_file() {
            return Err(ProviderError::Config(format!(
                "不是文件: {}",
                justfile.display()
            )));
        }

        let version = std::process::Command::new("just")
            .arg("--version")
            .output()
            .map_err(|e| ProviderError::Config(format!("无法执行 just: {e}")))?;
        if !version.status.success() {
            return Err(ProviderError::Config("just --version 执行失败".into()));
        }

        let working_dir = justfile
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();

        Ok(Self {
            id,
            name,
            justfile,
            working_dir,
        })
    }

    pub fn justfile(&self) -> &Path {
        &self.justfile
    }

    fn command(&self) -> Command {
        let mut cmd = Command::new("just");
        cmd.arg("--justfile")
            .arg(&self.justfile)
            .arg("--working-directory")
            .arg(&self.working_dir);
        cmd
    }

    async fn dump(&self) -> Result<JustDump, ProviderError> {
        let output = self
            .command()
            .arg("--dump")
            .arg("--dump-format")
            .arg("json")
            .output()
            .await
            .map_err(|e| ProviderError::ListTools(format!("执行 just --dump 失败: {e}")))?;
        if !output.status.success() {
            return Err(ProviderError::ListTools(format!(
                "just --dump 失败: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            )));
        }
        serde_json::from_slice(&output.stdout)
            .map_err(|e| ProviderError::ListTools(format!("解析 justfile 结构失败: {e}")))
    }
}

#[async_trait]
impl super::Provider for JustfileProvider {
    fn id(&self) -> &ProviderId {
        &self.id
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn kind(&self) -> ProviderKind {
        ProviderKind::Justfile
    }

    async fn list_tools(&self) -> Result<Vec<ToolInfo>, ProviderError> {
        let dump = self.dump().await?;
        Ok(dump
            .recipes
            .into_values()
            .filter(|recipe| !recipe.private)
            .map(|recipe| {
                ToolInfo::new(recipe.name.clone(), recipe.doc.clone())
                    .with_schema(recipe_schema(&recipe))
            })
            .collect())
    }

    async fn call_tool(&self, tool: &str, arguments: Value) -> Result<ToolResult, ProviderError> {
        let dump = self.dump().await?;
        let recipe = dump
            .recipes
            .get(tool)
            .ok_or_else(|| ProviderError::CallTool(format!("justfile 中没有 recipe: {tool}")))?;

        let mut cmd = self.command();
        cmd.arg(tool);
        for param in &recipe.parameters {
            let value = match &arguments {
                Value::Object(map) => map.get(&param.name),
                Value::Null => None,
                other => {
                    return Err(ProviderError::CallTool(format!(
                        "参数必须是 JSON 对象，实际是 {other}"
                    )));
                }
            };
            cmd.args(tokens_for(param, value)?);
        }

        let output = cmd
            .output()
            .await
            .map_err(|e| ProviderError::CallTool(format!("执行 just {tool} 失败: {e}")))?;
        let content = json!({
            "stdout": String::from_utf8_lossy(&output.stdout),
            "stderr": String::from_utf8_lossy(&output.stderr),
            "code": output.status.code(),
        });
        Ok(ToolResult {
            content,
            is_error: !output.status.success(),
        })
    }
}

/// 把 recipe 参数投影成 JSON Schema object，供 UI 将来自动渲染表单。
fn recipe_schema(recipe: &JustRecipe) -> Value {
    let mut properties = Map::new();
    let mut required = Vec::new();

    for param in &recipe.parameters {
        let mut property = Map::new();
        if param.flag {
            property.insert("type".into(), json!("boolean"));
        } else if param.kind == "plus" || param.kind == "star" {
            property.insert("type".into(), json!("array"));
            property.insert("items".into(), json!({ "type": "string" }));
        } else {
            property.insert("type".into(), json!("string"));
        }

        let description = param.help.clone().unwrap_or_else(|| match &param.default {
            Some(value) => format!("默认值: {value}"),
            None => "必填".into(),
        });
        property.insert("description".into(), json!(description));
        if let Some(value) = &param.default {
            if value.is_string() && !param.flag {
                property.insert("default".into(), value.clone());
            }
        }

        if param.default.is_none() && !param.flag {
            required.push(param.name.clone());
        }
        properties.insert(param.name.clone(), Value::Object(property));
    }

    let mut schema = json!({ "type": "object", "properties": Value::Object(properties) });
    if !required.is_empty() {
        schema["required"] = json!(required);
    }
    schema
}

fn tokens_for(param: &JustParam, value: Option<&Value>) -> Result<Vec<String>, ProviderError> {
    if param.flag {
        let enabled = value
            .map(|v| match v {
                Value::Bool(b) => *b,
                Value::String(s) => s == "true" || s == "1",
                Value::Number(n) => n.as_f64().unwrap_or(0.0) != 0.0,
                _ => false,
            })
            .unwrap_or(false);
        return Ok(if enabled {
            vec![format!("--{}", param.name)]
        } else {
            Vec::new()
        });
    }

    match value {
        None => {
            if param.default.is_none() {
                Err(ProviderError::CallTool(format!("缺少参数: {}", param.name)))
            } else {
                Ok(Vec::new())
            }
        }
        Some(Value::Array(values)) => Ok(values.iter().filter_map(as_token).collect()),
        Some(value) => Ok(as_token(value).into_iter().collect()),
    }
}

fn as_token(value: &Value) -> Option<String> {
    match value {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        Value::Null => None,
        other => Some(other.to_string()),
    }
}

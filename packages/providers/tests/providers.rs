use std::collections::BTreeMap;
use std::path::PathBuf;

use any2ui_providers::Provider;
use any2ui_providers::justfile::JustfileProvider;
use any2ui_providers::mcp::McpProvider;
use serde_json::json;

fn fixture_justfile() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/demo/justfile")
}

#[tokio::test]
async fn justfile_lists_recipes_with_schema_and_calls_them() {
    let provider =
        JustfileProvider::connect("demo".into(), "Demo".into(), fixture_justfile()).unwrap();

    let tools = provider.list_tools().await.unwrap();
    assert_eq!(tools.len(), 3);

    let greet = tools.iter().find(|tool| tool.name == "greet").unwrap();
    assert_eq!(greet.description.as_deref(), Some("可选参数: who, extra"));
    assert_eq!(greet.input_schema["type"], json!("object"));
    assert!(greet.input_schema["properties"]["who"].is_object());
    assert_eq!(
        greet.input_schema["properties"]["who"]["default"],
        json!("world")
    );
    assert_eq!(
        greet.input_schema["properties"]["extra"]["type"],
        json!("array")
    );

    let required = tools.iter().find(|tool| tool.name == "required").unwrap();
    assert_eq!(required.input_schema["required"], json!(["target"]));

    let result = provider
        .call_tool("greet", json!({ "who": "any2ui", "extra": ["a", "b"] }))
        .await
        .unwrap();
    assert!(!result.is_error);
    assert!(
        result.content["stdout"]
            .as_str()
            .unwrap()
            .contains("hello any2ui a b")
    );

    let missing = provider.call_tool("required", json!({})).await;
    assert!(missing.is_err(), "缺少必填参数应当报错");
}

#[tokio::test]
async fn mcp_provider_lists_and_calls_tool_over_stdio() {
    let provider = McpProvider::connect(
        "fake".into(),
        "Fake".into(),
        env!("CARGO_BIN_EXE_fake_mcp").into(),
        vec![],
        None,
        BTreeMap::new(),
    )
    .await
    .expect("连接 fake-mcp 失败");

    let tools = provider.list_tools().await.unwrap();
    assert_eq!(tools.len(), 1);
    assert_eq!(tools[0].name, "echo");
    assert_eq!(
        tools[0].input_schema["properties"]["text"]["type"],
        json!("string")
    );

    let result = provider
        .call_tool("echo", json!({ "text": "你好" }))
        .await
        .unwrap();
    assert!(!result.is_error);
    assert!(
        serde_json::to_string(&result.content)
            .unwrap()
            .contains("echo: 你好")
    );
}

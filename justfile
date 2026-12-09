# 类型检查（最快反馈）
check:
    cargo check

# 构建桌面端
build:
    cargo build

# 启动桌面端
run:
    cargo run

# 全量测试（含 MCP / justfile 端到端）
test:
    cargo test --workspace

# 格式化
fmt:
    cargo fmt --all

# 格式检查
fmt-check:
    cargo fmt --all -- --check

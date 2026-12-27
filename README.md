# 口袋工具箱（Pocket Tools）

基于 **Rust + GPUI + gpui-component** 的离线绿色桌面小工具箱（Windows 优先，架构跨平台兼容）。

## 核心特性

- **极简无侧边栏**：打开即见工具卡片网格首页，点击进入全屏工具工作区，左上角返回首页。
- **纯离线、纯内存、零落盘**：不读写本地配置文件，不主动监听剪贴板，绿色单文件 `.exe` 随拷随用。
- **清爽浅色中文界面**：固定浅色办公风格，针对 Windows 中文字体与等宽代码字体优化。
- **内置 6 大工具**：
  1. 子网掩码换算（IPv4 网段解析、按主机数反推、掩码互转、子网划分与汇总）
  2. JSON 格式化（格式化/压缩/校验/转义/Key 排序 + 树形折叠与 JSONPath 过滤）
  3. 时间戳转换（实时时钟 + 自动精度识别 + 多格式与常用时区双向转换）
  4. 随机密码生成（固定安全规则 + 系统加密随机源 CSPRNG 批量生成）
  5. Base64 加解密（文本 Standard/URL-Safe + 本地文件/图片与 Data URI 互转）
  6. 文件哈希计算（多文件拖拽/选择队列，4 MiB 单次流式计算 MD5 / SHA-1 / SHA-256 / SHA-512，支持 TSV 复制与 UTF-8 BOM CSV 导出）

## 目录结构

- `crates/tools-core`：纯 Rust 领域算法层（零 UI 依赖，可独立运行单元测试）
- `crates/app`：GPUI 桌面应用壳、卡片首页与各工具视图层
- `docs/DESIGN.md`：完整架构与详细设计文档

## 构建与运行（Windows）

### 前置依赖
1. 安装 [Visual Studio Build Tools 2022](https://visualstudio.microsoft.com/visual-cpp-build-tools/)（勾选「使用 C++ 的桌面开发」与 Windows SDK）。
2. 安装 [rustup](https://rustup.rs/)（默认 `stable-x86_64-pc-windows-msvc` 工具链）。

### 常用命令
```powershell
# 仅测试核心业务逻辑（极速，无需编译 GPUI）
cargo test -p tools-core

# 开发模式启动桌面应用
cargo run -p pocket-tools

# 编译发布版绿色单文件 exe（产物位于 target/release/pocket-tools.exe）
cargo build --release -p pocket-tools
```

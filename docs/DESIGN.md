# 口袋工具箱（Pocket Tools）架构与详细设计文档

> **项目定位**：面向日常开发与运维场景的轻量级、纯离线、单文件绿色桌面小工具箱。  
> **技术栈**：Rust + GPUI + `gpui-component`  
> **目标平台**：Windows 优先，架构保持跨平台兼容（macOS / Linux）

---

## 1. 设计目标与核心约束

本设计严格围绕以下已确认的产品原则展开：

| 维度 | 设计决策 | 架构影响 |
| :--- | :--- | :--- |
| **运行平台** | Windows 为主，架构兼容跨平台 | 避免直接耦合 Win32 专有 API；文件选择框使用跨平台 `rfd` 或 GPUI 内置 `prompt_for_paths` |
| **窗口形态** | 标准桌面窗口，打开即用、关闭即退出 | 不引入托盘常驻、全局热键、后台守护进程；启动路径极短 |
| **UI 技术栈** | `gpui` + `gpui-component` | 复用成熟的输入框、多行编辑器、按钮、下拉框、表格、Toast 等基础控件与 IME 支持 |
| **界面导航** | **无侧边栏**：首页为工具卡片网格，点击进入全屏工具页，左上角返回首页 | 视图路由极简（`Home` / `Tool(ToolId)`），工作区利用率最大化 |
| **剪贴板策略** | **不主动读取剪贴板** | 无焦点监听、无隐私顾虑；仅提供各工具内显式的「复制」按钮 |
| **持久化策略** | **完全无状态、纯内存、零落盘文件** | 不生成任何 JSON/TOML/SQLite 配置文件；单次运行期在内存中缓存各工具视图，退出即清空 |
| **视觉与语言** | 固定浅色模式（Light Only）、全中文界面、清爽办公工具风格 | 初始化强制锁定 `ThemeMode::Light`，省去双套配色维护成本 |
| **MVP 范围** | 聚焦 5 个核心工具，预留声明式扩展注册口 | 新增第 6 个工具只需新增业务模块 + 视图模块 + 注册表追加 1 项 |

---

## 2. 总体系统架构

采用 **Cargo Workspace 双 Crate 分层架构**，将纯业务计算与 GPUI 渲染彻底解耦：

```mermaid
flowchart TB
    subgraph AppCrate["crates/app (GPUI 桌面应用层)"]
        Main["main.rs\n窗口初始化 / Light主题 / 中文字体"]
        Shell["AppShell\n路由状态机 Home <-> Tool\n内存实例缓存 HashMap<ToolId, AnyView>"]
        Registry["ToolRegistry\n声明式工具元数据与构造器"]
        Home["HomeView\n3列工具卡片网格首页"]
        SharedUI["components/\nCopyButton / ResultRow / SectionCard / ErrorBanner"]
        Views["tools/*_view.rs\n5个独立全屏工具视图"]
    end

    subgraph CoreCrate["crates/tools-core (纯 Rust 领域逻辑层，零 UI 依赖)"]
        Subnet["subnet\nIPv4 解析/容量/掩码/划分与汇总"]
        Json["json_tool\n格式化/压缩/转义/树模型/JSONPath"]
        Time["timestamp\n自动精度识别/多格式解析/时区换算"]
        Pwd["password\n固定规则 CSPRNG 批量密码生成"]
        B64["base64_tool\n文本与文件/图片 Base64 & Data URI"]
    end

    Main --> Shell
    Shell --> Registry
    Shell --> Home
    Shell --> Views
    Views --> SharedUI
    Views --> CoreCrate
```

### 为什么必须拆分为 `tools-core` + `app`？
1. **极速单元测试**：`cargo test -p tools-core` 无需链接 DirectX 12 / GPUI，毫秒级验证子网算法、密码不变量、JSON 报错行号、Base64 边界用例。
2. **UI 零业务逻辑**：视图层只负责「采集用户输入 → 调用 `tools_core` 纯函数 → 渲染结果或错误提示」，大幅降低 GPUI `Entity` 状态复杂度。
3. **易于复用**：未来如需增加 CLI 入口或迁移 GPUI 版本，核心逻辑无需改动一行。

---

## 3. 目录结构规划

```text
pocket-tools/
├── Cargo.toml                         # Workspace 根配置 + 统一依赖版本 + Release 瘦身配置
├── README.md                          # 环境准备、构建与打包说明
├── docs/
│   └── DESIGN.md                      # 本文档镜像（随代码库版本管理）
└── crates/
    ├── tools-core/                    # 纯业务计算库（零 UI 依赖）
    │   ├── Cargo.toml
    │   └── src/
    │       ├── lib.rs                 # 模块导出与公共错误类型
    │       ├── subnet.rs              # 工具1：IPv4 子网掩码/容量/划分/汇总
    │       ├── json_tool.rs           # 工具2：JSON 格式化/校验/转义/树形/JSONPath
    │       ├── timestamp.rs           # 工具3：时间戳与多格式日期/时区双向转换
    │       ├── password.rs            # 工具4：固定规则 CSPRNG 随机密码生成
    │       └── base64_tool.rs         # 工具5：文本与文件/图片 Base64 编解码
    └── app/                           # GPUI 桌面可执行程序
        ├── Cargo.toml
        └── src/
            ├── main.rs                # 入口：窗口配置、Light 主题锁定、字体初始化
            ├── theme.rs               # 清爽浅色办公风 Design Tokens（色板/圆角/间距）
            ├── registry.rs            # ToolId / ToolMeta / ToolRegistry 扩展注册中心
            ├── shell.rs               # AppShell：顶栏 + 路由切换 + 工具视图内存缓存
            ├── home.rs                # HomeView：工具卡片网格首页
            ├── components/
            │   ├── mod.rs
            │   ├── section_card.rs    # 统一白底圆角卡片容器
            │   ├── result_row.rs      # 标签 + 等宽结果值 + 一键复制按钮
            │   └── error_banner.rs    # 统一红色错误提示条
            └── tools/
                ├── mod.rs
                ├── subnet_view.rs     # 子网掩码换算视图
                ├── json_view.rs       # JSON 格式化与树形探索视图
                ├── timestamp_view.rs  # 时间戳转换视图
                ├── password_view.rs   # 随机密码生成视图
                └── base64_view.rs     # Base64 文本/文件编解码视图
```

---

## 4. 核心框架与交互设计

### 4.1 路由与内存态生命周期

```mermaid
stateDiagram-v2
    [*] --> Home: 启动应用（零磁盘IO）
    Home --> ToolView: 点击工具卡片
    ToolView --> Home: 点击左上角「返回首页」或按 Esc
    ToolView --> [*]: 关闭窗口（内存释放，零残留）
    Home --> [*]: 关闭窗口
```

- **惰性创建 + 运行期缓存**：`AppShell` 维护 `active_route: Route` 与 `cached_views: HashMap<ToolId, AnyView>`。
  - 用户首次点击某个工具卡片时，按需创建该工具的 GPUI `Entity` 并缓存到 `cached_views`。
  - 返回首页后再次进入同一工具，用户本次会话内输入的内容和状态仍保持在内存中，不丢失上下文。
  - 每个工具顶部右侧提供「清空 / 重置」按钮，随时手动恢复初始状态；关闭窗口后内存全部回收，绝不写盘。

### 4.2 可扩展工具注册机制（`registry.rs`）

为后续平滑扩展工具，使用强类型枚举 + 静态描述符表，而非硬编码分支：

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ToolId {
    Subnet,
    Json,
    Timestamp,
    Password,
    Base64,
}

#[derive(Debug, Clone, Copy)]
pub struct ToolMeta {
    pub id: ToolId,
    pub name: &'static str,        // 如 "子网掩码换算"
    pub summary: &'static str,     // 卡片一句话简介
    pub tags: &'static [&'static str], // 能力标签，如 &["CIDR", "划分", "汇总"]
    pub accent_hex: u32,           // 卡片图标徽章柔和主题色
}
```

后续新增工具（例如 URL 编解码、Hash 计算）仅需 3 步：
1. 在 `tools-core` 新增纯算法模块；
2. 在 `app/src/tools/` 实现对应 `Render` 视图；
3. 在 `ToolId`、`ALL_TOOLS` 与 `create_tool_view()` 中登记。

### 4.3 视觉规范（清爽浅色办公风）

| Token | 色值 / 规范 | 用途 |
| :--- | :--- | :--- |
| `bg_canvas` | `#F6F7F9` | 主画布底色（柔和浅灰，护眼不刺白） |
| `bg_surface` | `#FFFFFF` | 工具卡片、结果面板、输入框底色 |
| `bg_subtle` | `#F1F5F9` | 区块表头、分段切换底槽、代码块底色 |
| `border_default` | `#E2E8F0` | 1px 细描边 |
| `border_hover` | `#94A3B8` | 卡片悬浮强调边框 |
| `text_primary` | `#0F172A` | 标题、正文、等宽输出结果 |
| `text_secondary` | `#475569` | 说明文字、表单标签 |
| `text_muted` | `#94A3B8` | 占位提示、次要辅助信息 |
| `accent_primary` | `#2563EB`（Hover `#1D4ED8`） | 主按钮、激活态分段控件 |
| `error_bg / text` | `#FEF2F2` / `#DC2626` | 校验错误横幅（如 JSON 语法错、非法 CIDR） |
| `success_bg / text` | `#F0FDF4` / `#15803D` | 复制成功 Toast、校验通过徽标 |
| **UI 字体** | `Microsoft YaHei UI`（Windows）/ `PingFang SC`（macOS） | 中文清晰锐利 |
| **等宽字体** | `Cascadia Mono` / `Consolas` / `JetBrains Mono` | IP、二进制、JSON、时间戳、密码、Base64 |
| **窗口尺寸** | 默认 `1080 × 720`，最小 `840 × 560` | 保证双栏编辑器与子网表格舒适展示 |

### 4.4 首页布局草图（`HomeView`）

```text
┌─────────────────────────────────────────────────────────────────────────┐
│  口袋工具箱                                          纯离线 · 5 个工具  │
├─────────────────────────────────────────────────────────────────────────┤
│                                                                         │
│   ┌─────────────────────┐  ┌─────────────────────┐  ┌─────────────────┐ │
│   │ [🌐] 子网掩码换算   │  │ [{ }] JSON 格式化   │  │ [🕒] 时间戳转换 │ │
│   │ IPv4 网段解析、容量 │  │ 格式化、压缩、树形  │  │ 实时时钟与多格  │ │
│   │ 反推、划分与汇总    │  │ 折叠与 JSONPath     │  │ 式/多时区互转   │ │
│   │ [CIDR] [划分] [汇总]│  │ [树形] [JSONPath]   │  │ [秒/毫秒] [UTC] │ │
│   └─────────────────────┘  └─────────────────────┘  └─────────────────┘ │
│                                                                         │
│   ┌─────────────────────┐  ┌─────────────────────┐                      │
│   │ [🔑] 随机密码生成   │  │ [📦] Base64 加解密  │                      │
│   │ 固定安全规则与加密  │  │ 文本、图片与本地文  │                      │
│   │ 随机源批量生成      │  │ 件双向编解码        │                      │
│   │ [CSPRNG] [批量]     │  │ [URL-Safe] [文件]   │                      │
│   └─────────────────────┘  └─────────────────────┘                      │
│                                                                         │
└─────────────────────────────────────────────────────────────────────────┘
```

进入任意工具后的统一顶栏：

```text
┌─────────────────────────────────────────────────────────────────────────┐
│  [ ← 返回首页 ]   |   子网掩码换算  —  IPv4 网段解析、划分与汇总  [清空] │
├─────────────────────────────────────────────────────────────────────────┤
│                            全屏工具工作区                                │
└─────────────────────────────────────────────────────────────────────────┘
```

---

## 5. 五大核心工具详细规格

### 5.1 工具一：子网掩码换算（`subnet`）

#### 功能定位与语义
严格沿用你日常习惯的 IPv4 规则，并扩展**子网划分与汇总**能力：
- **4 个清晰子模式（顶部分段切换 Tab）**：
  1. **网段解析（Info）**：支持 `192.168.1.2/24` 或 `192.168.1.2 255.255.255.0` 两种写法。
     - 输出：标准化网段（如 `192.168.1.0/24`）、网络地址、广播地址、首/尾可用主机地址、总地址数、可用主机数、点分掩码、反掩码（Wildcard）、IP 类别/是否私网、**32 位二进制对照（IP / 掩码 / 网络位高亮）**。
     - 严格遵循 **RFC 3021**：`/31` 为点对点链路（2 个可用地址、无广播地址）；`/32` 为单主机地址（1 个可用地址、无广播地址）。
  2. **按主机数反推掩码（Capacity）**：输入所需可用主机数（如 `50`）。
     - 返回满足容量的最小标准 IPv4 子网（扣除网络地址与广播地址，1–2 → `/30`，3–6 → `/29`，50 → `/26`），同时给出点分掩码、反掩码、总地址数、可用主机数与冗余地址数。
  3. **掩码互转（Mask）**：输入 CIDR 前缀（如 `24` 或 `/24`）或点分十进制连续掩码（如 `255.255.255.0`）。
     - 校验掩码位是否连续（拒绝非法掩码如 `255.0.255.0` 并给出明确错误），双向输出 CIDR、点分掩码、反掩码、二进制、总地址数、可用主机数、保留地址数。
  4. **子网划分 / 汇总（Split & Summarize）**：
     - **划分**：输入父网段（如 `192.168.1.0/24`），按「目标前缀（如 `/26`）」或「等分数量（如 `4` 份，自动向上取 2 的幂）」生成子网明细表（序号、CIDR、网络地址、可用范围、广播地址、可用主机数），使用虚拟化列表渲染（支持导出/复制全部结果，并设定安全展示上限如 4096 条避免误填 `/8 → /30` 内存暴涨）。
     - **汇总（Supernet / Aggregate）**：多行输入多个 CIDR 或单个 IP，自动合并重叠/相邻网段，输出最小无损汇总 CIDR 列表（以及可选的「最小包围单 CIDR」）。

#### 核心数据模型（`tools-core/src/subnet.rs`）
```rust
pub struct SubnetInfo {
    pub input_ip: Ipv4Addr,
    pub prefix: u8,
    pub network: Ipv4Addr,
    pub mask: Ipv4Addr,
    pub wildcard: Ipv4Addr,
    pub broadcast: Option<Ipv4Addr>,   // /31, /32 为 None
    pub first_usable: Ipv4Addr,
    pub last_usable: Ipv4Addr,
    pub total_addresses: u64,
    pub usable_hosts: u64,
    pub is_private: bool,
}
```

---

### 5.2 工具二：JSON 格式化（`json_tool`）

#### 功能定位
覆盖日常 JSON 清理、排错、结构探索与字段抽取：
- **顶部工具栏**：
  - 操作按钮：`格式化`、`压缩`、`转义`、`去转义`、`Key 排序`（开关）、缩进选择（`2 空格` / `4 空格` / `Tab`）、`复制结果`、`清空`。
  - 右侧视图切换：`文本视图` | `树形视图`。
- **主体双栏布局（可拖拽调整左右宽度）**：
  - **左栏（原始 JSON 输入）**：等宽多行输入区，底部状态栏实时显示字节数、行数、合法状态徽标；若语法有误，显示精确的 `第 X 行 第 Y 列` 错误信息。
  - **右栏 - 文本视图**：格式化/压缩/转义后的等宽输出（带语法高亮），保留原 Key 顺序（通过 `serde_json` 的 `preserve_order` 特性），仅当开启「Key 排序」时递归按字典序重排。
  - **右栏 - 树形视图 + 过滤栏**：
    - 顶部提供过滤输入框，支持 **JSONPath 查询**（以 `$` 开头，如 `$.data.items[*].name`，使用 `serde_json_path`）以及 **普通关键词模糊匹配**（匹配 Key 或 Value），附带「全部展开 / 全部折叠」按钮。
    - 树形渲染采用 **扁平化可见节点列表 + GPUI 虚拟滚动（`uniform_list`）**，即使数万行大 JSON 也能保持 60fps 流畅滚动；每行支持点击复制当前节点的 JSONPath 或值。

---

### 5.3 工具三：时间戳转换（`timestamp`）

#### 功能定位
- **顶部实时时钟卡片**：
  - 每秒刷新当前本地时间（`YYYY-MM-DD HH:mm:ss`）、当前 Unix 秒级时间戳、毫秒级时间戳，分别配「一键复制」按钮与「暂停/继续」开关（方便随时定格抄录）。
- **下方左右双卡片双向转换**：
  - **公共时区选择器**：默认 `本地时区`，下拉快速切换 `UTC`、`Asia/Shanghai (UTC+8)`、`Asia/Tokyo (UTC+9)`、`America/New_York`、`Europe/London` 等常用 IANA 时区（基于 `chrono` + `chrono-tz`，离线内置完整时区数据库）。
  - **左卡：时间戳 → 日期时间**：
    - 输入任意整数时间戳，**自动识别精度**（支持手动覆写：自动 / 秒 10位 / 毫秒 13位 / 微秒 16位 / 纳秒 19位，含负数表示 1970 年前）。
    - 输出选定时区时间、本地时间、UTC 时间、ISO 8601 / RFC 3339、星期几、相对当前时间差（如「3 天前」）。
  - **右卡：日期时间 → 时间戳**：
    - 自动兼容多种常见格式：`YYYY-MM-DD HH:mm:ss`、`YYYY-MM-DD HH:mm:ss.SSS`、`YYYY/MM/DD HH:mm:ss`、`YYYY-MM-DD`、ISO 8601、RFC 3339、RFC 2822。
    - 同时输出秒、毫秒、微秒、纳秒 4 种精度，每行自带「一键复制」。

---

### 5.4 工具四：随机密码生成（`password`）

#### 功能定位（极简固定规则）
严格执行你常用的安全密码规范，界面零冗余开关：
- **输入控制栏（单行紧凑排列）**：
  - `生成数量 n`：数字输入（默认 `10`，范围 `1..=1000`）
  - `密码长度 x`：数字输入（默认 `16`，最小 `6`，上限 `256`）
  - 主按钮：`生成密码` + 次按钮：`复制全部`
- **结果列表区**：
  - 纯等宽字体展示，每行一个密码，**右侧自带「复制单行」按钮**；点击「复制全部」时按纯文本每行一个密码写入剪贴板（不带序号、不带额外字符）。
  - 底部以极淡的灰色小字标注内置规则说明，方便确认：
    `规则：首尾为字母 · 中间至少含大写/小写/数字/下划线 · 已排除 0 O o 1 I l · 系统加密随机源`
- **密码生成算法与不变量保证（`tools-core/src/password.rs`）**：
  - 字符集定义（严格剔除 `0`, `O`, `o`, `1`, `I`, `l`）：
    - `UPPER`: `ABCDEFGHJKLMNPQRSTUVWXYZ`（24 个）
    - `LOWER`: `abcdefghijkmnpqrstuvwxyz`（23 个）
    - `DIGIT`: `23456789`（8 个）
    - `UNDERSCORE`: `_`
    - `LETTER`: `UPPER + LOWER`（47 个）
    - `MIDDLE_ALL`: `UPPER + LOWER + DIGIT + _`（56 个）
  - 构造步骤（完全使用 `rand::rngs::OsRng` 系统加密随机源，绝不使用伪随机，也不靠"碰运气重试"）：
    1. 随机选取首字符 `first ∈ LETTER` 与末字符 `last ∈ LETTER`；
    2. 构造长度为 `x - 2` 的中间字符向量：先强制放入 1 个随机 `UPPER`、1 个随机 `LOWER`、1 个随机 `DIGIT`、1 个 `_`；
    3. 剩余 `(x - 6)` 位从 `MIDDLE_ALL` 中均匀随机抽取；
    4. 使用 `OsRng` 对中间向量执行 Fisher-Yates 洗牌；
    5. 拼接 `[first] + middle + [last]`，100% 确定性满足所有规则且分布均匀。

---

### 5.5 工具五：Base64 加解密（`base64_tool`）

#### 功能定位
顶部提供 2 个清晰模式切换：`文本编解码` | `文件 / 图片编解码`。

1. **文本编解码模式**：
   - 顶部轻量选项条：字符表（`Standard (+/)` / `URL-Safe (-_)`）、`包含 = 填充`（开关）、`解码时忽略空白换行`（开关）。
   - 左右双栏：左栏明文 UTF-8、右栏 Base64 密文，中间或顶部提供 `编码 →` 与 `← 解码`（并支持单向实时预览）。
   - 解码失败时明确区分「非法 Base64 字符/长度错误」与「解码成功但字节非合法 UTF-8（提示可切换至文件模式保存原始二进制）」。
2. **文件 / 图片编解码模式**：
   - **文件 → Base64**：支持**拖拽文件到虚线区**或点击「选择文件」打开系统文件对话框；
     - 自动通过文件魔数（`infer`）识别 MIME 类型，提供「纯 Base64」与「Data URI（`data:image/png;base64,...`）」两种输出格式切换，以及字节大小/编码后长度统计与一键复制（超大文件如 > 2MB 时预览区截断展示前 4KB，但复制/导出保持完整内容，避免文本框卡顿）。
   - **Base64 → 文件**：粘贴纯 Base64 或 `data:...;base64,...` 字符串，自动剥离 Data URI 头、检测文件类型（如 PNG/JPEG/PDF/ZIP）；若为常见图片格式（PNG/JPG/WebP/GIF），直接展示缩略图预览；点击「保存为文件」弹出系统保存框落盘。

---

### 5.6 工具六：文件哈希计算（`hash_tool`）

#### 功能定位
面向大文件与多文件批量校验和计算的极简高效工具：
- **单次流式 4 合 1 计算**：
  - 后台独立 OS 线程采用固定 **4 MiB** 分块流式读取（几十 GB 的 ISO / 视频文件也仅占约 4 MiB 恒定内存），单次顺序读盘同步更新 `MD5`、`SHA-1`、`SHA-256`、`SHA-512` 全部 4 种摘要器。
  - 顶部的 4 个算法勾选框与「小写 / 大写」开关仅作为**零延迟视图与导出列过滤器**，切换永不重新读盘。
- **多文件队列与拖拽体验**：
  - 整个工具区域均支持直接拖入单个或多个文件，也支持点击「选择文件（可多选）」追加到现有队列。
  - 自动按路径去重；若误拖入文件夹则安全跳过并提示，不递归扫描避免卡死。
  - 队列顺序逐个计算（防止机械硬盘/SSD 多文件并发随机读抖动），计算中每 80ms 刷新一次进度条、已读/总大小、吞吐速率（MB/s）与剩余时间（ETA），并支持随时通过 `AtomicBool` 取消当前任务或重试/移除单条。
- **表格化复制与导出**：
  - 每条结果的各算法行均支持单独一键复制；
  - 顶部「复制表格 (TSV)」生成制表符分隔文本（`文件名\t文件大小(字节)\t已勾选算法列...`），可直接粘贴进 Excel 自动分列；
  - 「导出 CSV」写出带 UTF-8 BOM 的 RFC 4180 标准 CSV，确保 Windows Excel 双击打开中文文件名无乱码。

---

## 6. 核心 Crate 依赖选型

| 依赖 Crate | 用途 | 选型理由 |
| :--- | :--- | :--- |
| `gpui-kit` (`1.x`) | GPU 加速 UI 框架与组件库统一包 | 单一依赖自动锁定匹配的 `gpui`、`gpui-base`、`gpui-component` 与 Lucide 图标集，杜绝版本冲突 |
| `thiserror` | 领域错误定义 | `tools-core` 零样板结构化错误，便于 UI 友好展示中文提示 |
| `serde` + `serde_json` (`preserve_order`) | JSON 解析/格式化/压缩 | Rust 事实标准，开启 `preserve_order` 保留原始字段顺序 |
| `serde_json_path` | JSONPath 查询 | 完整遵循 RFC 9535 标准，离线轻量 |
| `chrono` + `chrono-tz` | 日期时间与时区换算 | 成熟稳定，`chrono-tz` 将完整 IANA 时区库静态编译进二进制 |
| `getrandom` | 系统加密随机源 | 密码生成直接调用操作系统 CSPRNG（Windows `BCryptGenRandom`）+ 拒绝采样无偏随机 |
| `base64` | Base64 编解码 | 高性能、原生支持 Standard / URL-Safe 与 Padding 变体 |
| `infer` | 文件魔数 MIME 检测 | 零依赖纯 Rust，通过文件头识别图片/PDF/压缩包等类型 |
| `md-5` + `sha1` + `sha2` | 文件哈希摘要计算 | RustCrypto 官方纯 Rust 实现，统一基于 `digest 0.11`，支持大文件单次流式 4 合 1 更新 |
| `rfd` | 跨平台系统文件对话框 | Base64 文件模式与文件哈希工具的多选/保存对话框，Windows 原生 Win32 体验 |

> [!IMPORTANT]
> **关于 `gpui-kit = "1"` 的说明**  
> 本项目直接依赖 Longbridge 官方发布的统一包 `gpui-kit = "1"`，内部自动绑定兼容版本的 `gpui`（`0.3.0`）、`gpui-base`、`gpui-component` 与 `gpui-kit-assets`，避免手配多 crate 版本冲突。同时仓库内置 `.github/workflows/build.yml`，推送到 GitHub 后可自动在 `windows-latest` 运行单元测试并构建单文件 `pocket-tools.exe`。

---

## 7. Windows 构建、瘦身与交付方案

### 7.1 开发环境前提（当前机器检测结果）
已检查本机环境，目前尚未安装 Rust 工具链（`rustc` / `cargo` 未找到）。开始编译前需准备：
1. 安装 **Visual Studio Build Tools 2022**（勾选「使用 C++ 的桌面开发」与 Windows 10/11 SDK，提供 MSVC 链接器与 DirectX 12 / DirectWrite 头文件）。
2. 安装 **rustup**（默认 `stable-x86_64-pc-windows-msvc` 工具链）。

### 7.2 绿色单文件 Release 配置
在根目录 `Cargo.toml` 中启用发布优化：
```toml
[profile.release]
opt-level = "z"       # 优先优化体积（如更看重 JSON 解析极限速度可改为 3）
lto = "thin"          # 跨 crate 链接时优化，兼顾编译速度与体积
codegen-units = 1
strip = true          # 移除调试符号
panic = "abort"       # 移除栈展开表，进一步缩小单 exe 体积
```
并在 `crates/app/src/main.rs` 顶部加入：
```rust
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
```
确保双击 `pocket-tools.exe` 直接弹出干净桌面窗口，不闪现黑色命令行控制台。

---

## 8. 推荐迭代实施路线

1. **阶段 1（当前已完成骨架）**：Workspace 初始化 + `AppShell` 路由与首页卡片网格 + `tools-core` 接口定义。
2. **阶段 2（核心算法与单测先行）**：优先写完 `tools-core` 的 5 个模块及完整单元测试（可直接用 `cargo test -p tools-core` 100% 验收所有边界逻辑，如 RFC 3021、密码不变量、JSONPath）。
3. **阶段 3（逐个接入 GPUI 视图）**：按由简到繁顺序接入 UI：`密码生成` → `时间戳` → `Base64` → `子网掩码` → `JSON 格式化与树形视图`。
4. **阶段 4（打磨与打包）**：Windows 字体微调、快捷键（`Esc` 返回首页）、大输入性能测试、`cargo build --release` 产出绿色单文件 `.exe`。

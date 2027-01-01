<p align="center">
  <img src="./docs/screenshots/icon.png" alt="Pulse Logo" width="88" />
</p>

<h1 align="center">Pulse — 本地 API 调试与自测报告工作台</h1>

<p align="center">
  交互对标 Apifox · 纯本地离线 · 内置 SQLite · 零额外运行依赖 · 用例即接口 Tab · 一键生成代码评审友好的自测报告
</p>

<p align="center">
  <a href="https://github.com/hfyang2001/pulse/releases/latest"><img alt="GitHub Release" src="https://img.shields.io/github/v/release/hfyang2001/pulse?label=Release&color=4f46e5" /></a>
  <img alt="Platform" src="https://img.shields.io/badge/Platform-Windows%2010%2F11%20x64-0078D6" />
  <a href="./LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/License-MIT-green.svg" /></a>
</p>

<p align="center">
  <a href="https://github.com/hfyang2001/pulse/releases/latest"><strong>前往 Releases 下载</strong></a> ·
  <a href="https://github.com/hfyang2001/pulse/releases/latest/download/Pulse_0.1.1_x64-setup.exe">直接下载安装包 (.exe)</a> ·
  <a href="https://github.com/hfyang2001/pulse/releases/latest/download/Pulse_0.1.1_x64-portable.zip">直接下载免安装版 (.zip)</a>
</p>

基于 **Tauri v2 + Rust + Svelte 5** 的纯本地桌面 API 客户端：没有云端账号体系，数据全部保存在本机 SQLite，无遥测上报。适合需要**内网离线调试接口**、**微服务多环境/多端口切换**、**接口用例沉淀**与**提测自测报告交付评审**的研发团队。

## 界面预览

[![Pulse 主工作台](./docs/screenshots/01-workspace.png)](./docs/screenshots/01-workspace.png)

> 上图：接口与测试用例在同一 Tab 栏并列（紫色烧瓶为用例），左侧目录树在接口下挂载用例并支持展开；URL 左侧为可点击搜索的前缀标签；下半区展示真实请求后的状态码、耗时、响应头与按需懒加载的 JSON 树。**点击任意图片可查看原尺寸大图。**

---

## 下载与安装

请到 **[Releases 最新版页面](https://github.com/hfyang2001/pulse/releases/latest)** 获取 Windows x64 版本（当前 `v0.1.1`（新增 20 个纯本地开发者工具箱））：

| 文件 | 适用场景 | 说明 |
| --- | --- | --- |
| **`Pulse_0.1.1_x64-setup.exe`**（约 4.2 MB） | 日常使用（推荐） | NSIS 安装包，默认安装到当前用户目录，**不需要管理员权限** |
| **`Pulse_0.1.1_x64-portable.zip`**（约 5.4 MB） | 绿色免安装 / 拷到内网机 | 解压后双击 `pulse.exe` 即可运行 |
| **`SHA256SUMS.txt`** | 完整性校验 | 可用 `certutil -hashfile 文件名 SHA256` 核对哈希 |

## 内网使用说明（不需要额外装环境）

| 依赖 | 是否需要额外安装 | 说明 |
| --- | --- | --- |
| **WebView2** | **一般不用** | Win11 自带，绝大多数 Win10 已预装。安装器先查注册表自动识别，**已安装则直接跳过、不联网下载** |
| **数据库** | **不需要** | 内置 SQLite（bundled 静态编译进程序），数据在 `%APPDATA%\dev.pulse.client\`，升级前自动备份 `pulse.db.bak` |
| **VC++ 运行库 / OpenSSL** | **不需要** | TLS 走 Windows 原生 Schannel，不依赖第三方 DLL |
| **Node.js** | **仅跑脚本时需要** | **接口调试、环境变量、断言、数据模型、Mock、自测报告全部不需要 Node**。只有前置/后置脚本与公共脚本库用 Node 沙箱；缺 Node 时软件内自动弹出安装引导，支持直接指定本地绿色版 `node.exe`（免安装、免改 PATH） |

- **内网同事共享接口**：通过顶栏「导入 / 导出」导出 `.pulse` 项目包或 OpenAPI 文件发给同事导入；也支持导入 Postman、Apifox、YApi、cURL。数据默认存在各自电脑本机，不做强制云同步。

---

## 核心功能与界面

### 1. 用例即「带模板的接口 Tab」

- 接口一键「存为用例」（命名弹窗建议后缀、分组、多标签、保存参考响应），用例与接口在**同一个主 Tab 栏**打开并行调试，左树在接口下直接挂载用例（紫烧瓶图标）。
- 已保存用例点「保存」**直接落库不弹窗**，只有「另存为 / 重命名」才弹命名框；接口参数变更可一键同步到用例并保留已填值。
- 分组（正向 / 负向 / 边界值等）与自定义多标签正交组织，支持参数变体（不同渠道、变量、Body 覆盖）与批量运行。

### 2. 可视化断言、变量提取与结果闭环

[![用例断言与提取](./docs/screenshots/05-case-assert.png)](./docs/screenshots/05-case-assert.png)

- 断言类型覆盖状态码、范围、JSONPath、响应头、Cookie、响应 Schema 契约、耗时、文本与正则；支持多值比较（如「业务成功码 ∈ 集合」）与快捷添加栏。
- **断言在 Rust 原生侧执行，跑断言本身不依赖 Node.js**。
- 运行后在同页顶部显示「用例通过 / 未通过」卡片与逐条断言明细、变量提取结果（如 `createdOrderId = ...` 写回环境变量），可直接用于后续接口串联。

### 3. 「IP 即环境 + 服务端口表」极简切换

针对典型微服务痛点：SIT / UAT / DEV 往往只差一个 IP，网关端口固定（如 8912），但直连时订单、库存、会员、支付各用各的端口。

[![环境与端口配置](./docs/screenshots/03-env-ports.png)](./docs/screenshots/03-env-ports.png)

- **加一行 IP 就是加一个环境**：环境只维护 IP，端口统一维护在一张表里：网关端口、边车地址、直连兜底端口，以及各业务服务的匹配规则。
- **多关键词 + 限定 IP 匹配**：服务规则支持空格/逗号分隔多个匹配词（如 `order, 订单`），还可选填「限定 IP」只对特定环境生效；服务名本身也能兜底匹配，URL 自带端口与关键词按分数综合匹配。
- **一键切通道**：左上角只需在 `默认 | 走网关 | 直连服务 | 走边车` 四键之间切换，当前 IP 自动与各通道/服务端口拼成最终地址（写死完整 URL 的 origin 也会替换，保留路径与 Query）。预览区实时展示各通道拼出的完整地址，限定 IP 不适用的规则会灰显注明。
- 顶部「关键词试搜地址」输入 `uat 库存` 立即验证规则并给出匹配地址，可一键只应用到当前接口。

### 4. 点前缀 URL：多关键词搜索指定地址

[![前缀 URL 搜索](./docs/screenshots/02-prefix-search.png)](./docs/screenshots/02-prefix-search.png)

- 点击 Method 旁的前置 URL 标签弹出搜索框，支持**空格 / 逗号分隔多关键词 AND 匹配**：输入 `sit 订单`、`uat, 8918`、`库存` 等即可在「环境名 / IP / 中文服务名 / 端口 / 网关直连边车标签」中组合过滤；中文服务名支持模糊匹配，端口数字精确匹配（不会把 8918 误中成 18918）。
- 候选卡片同时列出环境默认地址、网关、各服务直连、兜底直连、边车等多种来源；默认点选**只覆盖当前接口的前缀**（前缀出现图钉，可随时一键「恢复跟随环境」），点每行右侧「全局」才会切换整个项目环境。

### 5. 可视化数据模型与 `$ref` 引用级联

[![数据模型与引用](./docs/screenshots/04-data-model.png)](./docs/screenshots/04-data-model.png)

- 字段树支持嵌套对象 / 数组元素结构、中文名、类型、必填红星、Mock/示例值、说明与实时 Schema/示例预览，也可粘贴 JSON 一键生成字段结构（智能合并保留已写说明）。
- 模型以 `$ref` 绑定到接口 Body 或参考响应后，接口侧字段树只读防误改；**修改模型并保存会自动级联同步所有引用方**（接口运行 Body 只补齐新增字段，不覆盖已填值）。
- 顶部显示标准引用 URI（`#/components/schemas/...`）与「引用与自动同步」面板，列出全部引用位置（请求 Body、参考响应）并支持点击跳转；删除模型时引用方自动转为本地快照不丢字段。

### 6. 面向开发者与代码评审的自测报告

[![自测报告工作台](./docs/screenshots/06-selftest-report.png)](./docs/screenshots/06-selftest-report.png)

- **从用例/接口一键生成场景**：断言自动翻译成人话「预期结果」；支持圈选本次变更涉及的接口，自动计算覆盖度并一键补齐未覆盖接口。
- **一键实测，拒绝假通过**：关联用例按完整断言判定——即使返回 HTTP 200，只要业务码或字段断言不符（如库存不足返回 `code: 50001`）就判为**不通过**并记录失败明细。
- **区分「实测通过」与「手工标记」**：自动实测写入实际请求地址、HTTP 状态、耗时、断言通过与失败原因及完整证据；手工核对项明确标注「手工标记」，评审一眼分清哪些是真跑过的。
- 一键读取 Git 分支 / Commit，顶部结论灯自动判定（可提测 / 有条件提测 / 不建议提测），风险与遗留问题专区置顶提示评审。

[![导出的 HTML 评审报告](./docs/screenshots/07-selftest-html-export.png)](./docs/screenshots/07-selftest-html-export.png)

- **一键导出单文件评审版 HTML**：包含 KPI 卡片、置顶「风险与未通过项」专区、变更接口覆盖明细表、分类通过率汇总和可展开的逐条证据明细，截图以 base64 内嵌，单文件直接发给评审或浏览器 `Ctrl+P` 另存为 PDF，无需任何账号或平台权限。
- 也支持**复制 PR 评审 Markdown**（结论摘要 + `<details>` 折叠详情，直接贴进 GitHub / GitLab PR 描述）、表格视图 Excel 双向粘贴/导入、Ctrl+V 行内贴图与 CSV 导出。

---

## 开发者工具箱（20 个纯本地工具）

针对**后端、前端、运维**三类角色的日常高频场景内置了 20 个工具，所有计算全部在本机引擎内完成（哈希、HMAC、AES 均为内置纯算法实现，无需 Node.js 或联网），粘贴 Token、密码、报文不外传。左侧导航支持关键词搜索（中文 / 英文 / 缩写）、按「后端 / 前端 / 运维」角色一键筛选，并自动记忆上次打开的工具与各工具未完成的草稿输入。

[![开发者工具箱 — JWT 解析与验签](./docs/screenshots/08-toolkit-jwt.png)](./docs/screenshots/08-toolkit-jwt.png)

| 分类 | 包含工具 | 典型使用场景 |
| --- | --- | --- |
| **编码与解码**（6） | Base64（图片预览）、URL 循环解码、Hex、Unicode 转义、HTML 实体、Gzip 压缩解压 | 解析接口图片返回、日志里多层编码的回调 URL 一键还原、解压 HTTP 压缩报文、解码 `\uXXXX` 中文日志 |
| **加密与身份认证**（4） | 哈希与 HMAC（MD5/SHA1/256/384/512）、JWT 解析与验签、AES 加解密（ECB/CBC/GCM + PKCS7）、UUID 与随机密码 | 粘贴 JWT 自动判断 exp 过期时间、填密钥实时验签是否被篡改、联调 SpringBoot AES 报文、批量生成 ID 与高强度密码 |
| **时间与任务调度**（2） | 时间戳与日期转换、Cron 表达式解析 | 排查日志时间范围（支持 ±N 分钟/小时/天偏移、北京时间与 UTC 对照）、定时任务中文释义与未来 5 次触发时间预览 |
| **文本与数据转换**（5） | 文本 / JSON Diff、正则测试、Query 与 Header 互转、Properties ↔ YAML、JSON 容错处理 | 对比两份配置改动、从混杂日志提取数据（正则高亮 + 捕获分组 + 替换预览）、原始请求头转 cURL / Markdown 文档表格、SpringBoot 配置文件互转 |
| **网络与后端运维**（3） | IPv4 子网计算、MyBatis SQL 还原、XML 处理 | CIDR 掩码/反掩码与可用主机范围计算、检测 IP 是否属于某网段（ACL 配置核对）、把 MyBatis `Preparing/Parameters` 日志还原成可直接执行的 SQL |

## 更多内置能力

- **接口调试**：无限层级目录树与拖拽排序、`Ctrl+K` 全局搜索、Auth（Bearer / Basic / API Key / Digest / OAuth 2.0 / HMAC）、全部 Body 格式（form-data 文件 / urlencoded / raw / binary / GraphQL）、Header 智能补全、Cookie 管理、响应 Schema 校验、历史重发、代码生成（cURL / fetch / axios / Python）。
- **脚本沙箱与 SpringBoot 模板**：`pm.*` API、`crypto`（MD5/HMAC/AES 等）、`pm.test` / `pm.expect`；内置 Bearer、Sa-Token、多租户头、HMAC 签名、AES 加密、统一业务码断言等前后置模板与公共脚本库。
- **测试中心**：测试计划（并发、循环、间隔、失败即停、变体展开）、场景编排、CSV 数据集驱动、定时任务、测试报告（JSON / JUnit XML），并提供无界面 CI 入口：
  ```bash
  pulse.exe run --scenario <场景ID> [--env <环境ID>] [--dataset <数据集ID>] [--junit out.xml]
  ```
- **离线 Mock 服务**：仅监听 `127.0.0.1` 的内置 HTTP Mock（支持路径/查询/Header 匹配、延迟与模板变量），外网接口不可用时也能离线联调。
- **导入导出**：cURL、Postman v2.1、OpenAPI 2.0/3.0、Apifox、YApi 导入，导出 OpenAPI 3、Postman、Markdown、HTML 与 `.pulse` 项目包。
- **外观与个性化**：亮 / 暗 / 跟随系统主题、5 种主题色、3 档字号、请求/响应上下或左右分屏（也可单面板切换请求/响应）。

## 性能与内存设计

- **低内存友好**：脚本采用按需常驻 Node worker 池（最多 4 个，带任务隔离与异常回退），**空闲 90 秒自动退出**，不用脚本时后台 0 个 Node 进程；窗口失焦 10s / 最小化 3s 自动通知 WebView2 进入 Low Memory 模式（可在「设置 → 内存」开关），回前台立即恢复。
- **批量执行连接复用**：测试计划共享 HTTP 客户端连接池（并发上限 32），减少重复握手开销与 CPU 占用。
- **大 JSON 不卡顿**：响应体先做 `IgnoredAny` 零 DOM 建树语法校验，JSON 树按节点懒解析并限制缓存数，超 256 KB 响应异步落盘按需读取；release 开启 `opt-level=3`、LTO 与 strip。

## 快捷键

| 快捷键 | 作用 |
| --- | --- |
| `Ctrl + Enter` | 发送当前请求 / 运行用例 |
| `Ctrl + S` | 保存当前接口或用例（已保存用例直接落库） |
| `Ctrl + K` | 全局搜索（命令面板） |
| `Ctrl + Tab` | 切换下一个标签 |
| `Ctrl + F` | 代码编辑器内搜索 |
| `Ctrl + Space` | 代码编辑器内关键字 / 变量补全 |
| `Esc` | 关闭弹层 / 退出编辑器全屏 / 关闭搜索 |

## 本地数据与边界说明

- **本地存储**：数据保存在 `%APPDATA%\dev.pulse.client\`——`pulse.db`（SQLite，schema 升级前自动备份 `pulse.db.bak`）、`pulse.db.auto.bak`（开启启动自动备份时的快照）、`blobs/`（超大响应体文件）与 `selftest-images/`（报告截图）。**无任何遥测、联网上报或云端同步**，只有主动发送的请求会访问目标地址。
- **当前边界**：定位为纯本地 HTTP/REST 调试（暂不含 WebSocket / gRPC / Dubbo 等协议与云协作团队同步）；前后置脚本沙箱依赖本机 Node.js（已支持指定绿色 `node.exe`）；中英文界面切换暂在路线图中。详细规划见 [ROADMAP.md](./ROADMAP.md)。

## 本地开发与构建

| 层 | 技术选型 |
| --- | --- |
| 桌面壳 | Tauri v2（Windows 使用系统 WebView2） |
| 后端 | Rust：`reqwest`（连接池 / Schannel）、`rusqlite`（bundled SQLite，WAL）、`simd-json`、`tokio`、`hmac` / `md-5` / `sha1` / `sha2` |
| 前端 | Svelte 5（runes）+ TypeScript + Vite，原生 CSS 设计令牌，按需懒加载 CodeMirror 6 |

前置要求：Node.js 20+、pnpm、Rust（stable）及 Windows MSVC 生成工具（Visual Studio Build Tools）。

```bash
pnpm install                          # 安装前端依赖
pnpm tauri dev                        # 开发模式（Vite + Tauri 热更新）
pnpm check                            # Svelte / TypeScript 类型检查
cargo test --manifest-path src-tauri/Cargo.toml --lib   # Rust 单元测试
node --experimental-strip-types --test scripts/toolkit.test.mjs   # 工具箱纯函数单测（密码学与 Node 标准库对拍）
pnpm tauri build                      # 发布构建并生成 NSIS 安装包
```

调试可执行文件位于 `src-tauri/target/debug/pulse.exe`。仅 debug 构建下设置环境变量 `PULSE_CDP_PORT=9223` 可开启 WebView2 远程调试端口，便于 UI 自动化与 DevTools 联调。

## License

本项目基于 [MIT](./LICENSE) 协议开源。

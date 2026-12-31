# Pulse — 本地 API 调试与测试工作台

[![GitHub Release](https://img.shields.io/github/v/release/hfyang2001/pulse?label=Release&color=4f46e5)](https://github.com/hfyang2001/pulse/releases/latest)
[![License: MIT](https://img.shields.io/badge/License-MIT-green.svg)](LICENSE)

基于 **Tauri v2 + Rust + Svelte 5** 的纯本地桌面 API 调试与测试客户端：内置 SQLite 数据库、无需外部服务、离线可用、无遥测上报。界面交互对标 Apifox，适合日常接口调试、测试用例沉淀与开发提测自测报告。

## 下载安装（直接可用）

请到 [**Releases 最新版页面**](https://github.com/hfyang2001/pulse/releases/latest) 下载：

- **`Pulse_0.1.0_x64-setup.exe`**：Windows x64 NSIS 安装包（默认安装到当前用户目录，**不需要管理员权限**）
- **`Pulse_0.1.0_x64-portable.zip`**：免安装绿色压缩包，解压后双击 `pulse.exe` 即可运行

## 环境要求与内网说明

| 依赖 | 是否需要额外安装 | 说明 |
| --- | --- | --- |
| **WebView2** | 一般不用 | Win11 系统自带；大多数 Win10 也已预装。安装器会先查注册表自动识别，**已装则直接跳过不联网下载** |
| **数据库** | **不需要** | 内置 SQLite（静态编译进程序），数据保存在本机 `%APPDATA%\dev.pulse.client\` |
| **VC++ 运行库 / OpenSSL** | **不需要** | TLS 走 Windows 原生 Schannel，不依赖额外 DLL |
| **Node.js** | 仅脚本功能需要 | **普通接口调试、环境变量、断言、数据模型、Mock、自测报告都不需要 Node.js**。前置/后置脚本与公共脚本库缺 Node 时软件内会提示安装指引，并支持直接选择本地绿色版 `node.exe`（免安装、免改 PATH） |

### 内网同事快速上手
1. 机器上已有 WebView2 时直接安装即可离线使用。
2. 如需多人共享接口：使用顶栏「导入 / 导出」导出项目包或 OpenAPI 文件发给同事导入（本地数据默认存在各自电脑本机，不自动跨机同步）。

## 核心亮点

- **接口调试与资产闭环**：目录树/拖拽/全局搜索（`Ctrl+K`）、多 Tab 工作区、环境变量与公共参数、Cookie 管理、前后置脚本（内置 SpringBoot 常用模板与 MD5/HMAC/AES `crypto`）、生成 cURL/fetch/axios/Python 代码、OpenAPI / `.pulse` 导入导出。
- **用例即「带模板的接口 Tab」**：接口一键「存为用例」弹命名框（后缀建议、分组、多标签、保存参考响应），左树挂载与多 Tab 并行；已保存用例点保存直接落库、「另存为」才弹命名框；断言支持 JSONPath/Header/Cookie/契约 Schema 等，支持批量参数表格与断言测试计划。
- **可视化数据模型与 `$ref` 级联**：主 Tab 字段树编辑器（中文名/说明/Mock/必填红星/JSON 一键生成），绑定到接口 Body 或参考响应后字段树只读保护、模型改动自动级联同步到所有引用方、可查看引用清单并跳转。
- **「IP 即环境 + 服务端口表」极简切换**：环境只管 IP，端口表里按服务名/多关键词/IP 过滤/原端口匹配服务端口；一键在 `默认 / 走网关 / 直连服务 / 走边车` 间切换，订单与库存等不同端口服务在同一直连模式下各自走各自端口。
- **点前缀 URL 多关键词搜索指定地址**：点击只读前缀标签弹出搜索框，输入 `sit 库存` 或 `uat, 8918`（空格/逗号分隔 AND 匹配环境/IP/中文服务名/端口）选中 URL 即可让当前接口单独走该地址，不影响全局设置。
- **面向开发者与代码评审的自测报告**：从接口/用例一键生成场景（断言自动转预期）、一键实测（HTTP 200 但断言失败判不通过）、区分「实测通过 vs 手工标记通过」、绑定 Git 分支/Commit 与变更接口覆盖度一键补齐，一键复制折叠格式的 PR 评审 Markdown 或导出带风险专区与证据的单文件 HTML。
- **全本地与性能优化**：自带离线 Mock 服务、工具箱（JSON/XML/MyBatis 日志解析）、自测/场景/数据集/定时任务/CLI JUnit 报告；脚本采用常驻 Node worker 池（空闲自动退出）、批量测试复用 HTTP 连接池、JSON 树懒解析。



---

<details>
<summary><strong>展开查看详细开发里程碑与文件结构记录（历史开发笔记）</strong></summary>

## 技术栈

| 层 | 选型 |
| --- | --- |
| 桌面壳 | Tauri v2（Windows 使用 WebView2，无 Electron 体积） |
| 后端 | Rust：`reqwest`（连接池 / 自动解压，按请求设置重建客户端）、`simd-json`（SIMD JSON 解析）、`rusqlite`（bundled SQLite，WAL）、`tokio`（异步任务 / 并发控制）、`tokio-util`（取消令牌）、`hmac` + `md-5` / `sha1` / `sha2`（HMAC 与 Digest 摘要） |
| 前端 | Svelte 5（runes）+ TypeScript + Vite，无重型组件库，液态玻璃样式全部由原生 CSS 实现；代码编辑按需懒加载 CodeMirror 6（JSON / XML / JavaScript / HTML 高亮、搜索面板、变量补全、多光标、全屏） |

## 已实现（MVP + M1–M2 + Phase A+B+C+D）

- **项目 / 接口管理**：项目切换、新建、删除；接口的增删改查与自动保存；接口搜索。
- **目录树数据层（M1 W1）**：`folders` 无限层级目录表与接口 `folderId`；命令 `list_tree` / `save_folder` / `delete_folder` / `reorder_nodes` / `move_interface` / `duplicate_interface` / `update_project`；数据库 `PRAGMA user_version` 顺序迁移（升级前 `VACUUM INTO` 备份为 `pulse.db.bak`）；`.pulse` 导出包升到 v2（含目录树与项目图标）并兼容导入 v1。
- **目录树侧栏与全局搜索（M1 W2）**：树形虚拟列表（单节点 / 全部展开折叠、层级缩进与引导线、折叠状态按项目记忆）、目录与接口统一搜索过滤并高亮（名称 / URL / 方法 / 目录名）；按住拖拽排序与跨目录移动（落点指示线、乐观更新失败回滚）；右键菜单（目录：新建接口 / 新建子目录 / 重命名 / 移动到 / 删除；接口：打开 / 复制接口 / 移动到 / 删除接口）；删除目录弹窗可选「移回根目录」或「一并删除接口」；顶栏项目设置（名称 / 图标 / 描述）；`Ctrl+K` 命令面板（Rust 内存索引，按名称 / URL / 方法 / 描述 / 参数 / Header 命中并高亮片段，回车跳转）。
- **多标签工作区与快捷请求（Phase B）**：`TabBar` 支持接口标签 / 快捷请求标签 / 文档与设计页签，标签按项目持久化并在重启后恢复，关闭确认（快捷标签有内容时）、`Ctrl+Tab` 循环切换、右键「关闭其他 / 关闭右侧」；快捷请求为不进入目录树的临时页签，可「另存为接口」（`SaveAsModal` 选目录与名称并转为接口标签）；接口标签发送时静默自动保存草稿。
- **布局与外观（Phase A+B）**：响应区三布局（上下 `rows` / 左右 `cols` / 不分屏 `none`），请求与响应之间、编辑区与右侧栏之间可拖拽分隔条并持久化（localStorage）；`AppearanceMenu` 外观弹层——主题（系统 / 亮色 / 暗色）、5 种主题色（鸢尾蓝 / 青蓝 / 翡翠绿 / 琥珀金 / 玫瑰粉）、3 档字号（小 / 标准 / 大），通过 `html[data-theme/accent/font]` + CSS 变量全组件生效，遵循 `prefers-reduced-motion`。
- **工作台视觉体系（2026-12-29 重构）**：对齐 Apifox / 专业 IDE 的一体成型工作台风格——去除极光光斑、`backdrop-filter` 毛玻璃与彩色渐变发光，顶栏、模块栏、侧栏、标签栏、请求/响应区、右侧栏与状态栏以实心面板 + 1px 发线无缝拼接；主按钮为纯色 `--accent`（琥珀色主题自动切换 `--accent-contrast` 深文字保证对比度），所有激活态统一消费 `--accent` / `--accent-soft` 消除跨主题色串色；IDE 式贯通标签栏（顶部 2px 激活线）+ 纯彩色等宽 HTTP 方法文字；Method + URL 一体输入容器，复制 cURL / URL / 生成代码收纳至页签工具栏；请求页签通过 CSS 容器查询自适应左右分屏窄窗；概览页改为统计横条 + 发线列表。真实截图见 [docs/ui-refine/](./docs/ui-refine/)，对标与诊断记录见 [docs/APIFOX_GAP.md](./docs/APIFOX_GAP.md) 第 8 节。
- **界面基础组件（2026-12-28 精修）**：`app.css` 提供统一的设计令牌（字号 / 行高 / 间距 / 圆角 / 阴影 / 动效 / 层级）与基础控件（按钮、输入框、复选框、分段控件、标签、浮层）；所有原生下拉替换为自定义 `Select`（键盘导航、搜索、分组、勾选、视口翻转）；全局悬浮提示自动接管 `title`；数字统一等宽，交互态（悬停 / 聚焦 / 激活 / 禁用）齐全。
- **模块化导航（2026-12-29 更新）**：左侧模块栏提供 概览 / 接口 / 测试 / 自测报告 / Mock / 模型 / 工具 / 设置 八个一级模块；测试中心、本地 Mock、设置中心、自测报告与工具箱均为整页模块；另有项目概览页与数据模型 / 公共响应管理页。
- **接口资产闭环（2026-12-29）**：响应示例编辑器支持「从数据模型生成」（按 JSON Schema 生成示例 JSON）与「从公共响应导入」；「模型」模块的公共响应可批量挂载为所选接口的响应示例；响应面板新增「校验」页签，用数据模型的 JSON Schema 校验当前响应（Rust 侧子集校验：type / required / properties / items / enum / const / 数值与长度边界 / pattern / additionalProperties / `$ref` / allOf·anyOf·oneOf，最多列出 200 条不匹配）。
- **调试效率（2026-12-29）**：请求面板新增「生成代码」（cURL / fetch / axios / Python，变量、公共参数与 Cookie 已解析，不执行前后置脚本）与「保存为用例」；响应面板新增「Console」页签（展示前后置脚本输出）与连接耗时拆解（DNS / TCP / TLS 预探测，仅在未使用代理时提供）。
- **测试深度（2026-12-29 第 4 步）**：测试中心升级为 7 页签（用例 / 场景 / 计划 / 数据 / 定时 / 脚本库 / 报告），数据库升至 **schema v5**（新增 `test_datasets`、`scenarios`、`schedules`、`common_scripts` 四张表，共 21 张表、96 个 Tauri 命令）：
  - **场景编排**：步骤引用用例或接口基础请求（最多 200 步，启用开关、顺序编排），支持绑定默认环境与数据集、「失败即停」；步骤间共享临时变量（前序提取或脚本 `pm.variables.set` 可被后续步骤直接引用）。
  - **测试数据集与数据驱动**：表格化列 / 行编辑（上限 100 列 × 5000 行），自研 RFC 4180 CSV 解析与序列化（`csv.ts`，支持 BOM、引号内逗号/换行/`""` 转义），支持粘贴导入 CSV 与复制 CSV；场景运行时按数据行逐行迭代，列名即临时变量名（`{{col}}`），失败即停时跳过当前行剩余步骤并继续下一行。
  - **定时调度**：支持固定间隔（分钟）或每天固定时间（`HH:MM`）运行指定场景（可指定环境 / 数据集）；内置调度器每 15 秒检查到期任务并顺序执行，应用运行期间生效，运行结果实时入库并推送 `pulse://schedule-ran` 事件。
  - **公共脚本库**：项目级公共脚本 CRUD、启用开关与排序；启用的公共脚本按顺序拼接到接口前置 / 后置脚本之前，在同一 Node.js `vm` 沙箱内执行（共享 `pm.*` API 与上下文）。
  - **JUnit 与无界面 CLI**：测试报告支持导出 **JUnit XML**（`export_run_junit`）与 JSON；提供无界面运行入口 `pulse.exe run --scenario <场景ID> [--env <环境ID>] [--dataset <数据集ID>] [--junit out.xml] [--json out.json] [--data-dir <目录>]`，供 CI 集成，退出码 `0` 全部通过 / `1` 存在失败 / `2` 执行出错（「定时」页签内附可复制的命令预览）。
- **SpringBoot 实战、多维环境叠加与多渠道/参数变体（2026-12-29 第 5 步）**：数据库升至 **schema v6**（`environments` 新增 `kind`、`cases` 新增 `channel` 与 `variants` 三列，共 21 张表、**99 个 Tauri 命令**），Rust 单测 157 项通过：
  - **内置 SpringBoot 脚本模板库**：接口「脚本」页签的前置 / 后置编辑器升级为 CodeMirror，并提供「内置模板」面板（分类筛选、搜索、代码预览、追加插入）——前置含 Bearer Token 注入、Sa-Token / JeecgBoot Token 头、多租户 `tenant-id`、渠道 `X-Channel` 与链路追踪头、HMAC-SHA256 时间戳签名、MD5 参数排序签名、AES/ECB/PKCS7 加密请求体；后置含登录 Token 多格式提取（自动剥离 Bearer 前缀）、统一业务码断言（兼容 `code=200/0` 及 `successCodes` 自定义）、分页 `records/content/list/rows` 解析与首条 ID 提取、JSON 路径主键提取、`JSESSIONID` Cookie 会话提取。「脚本库」页签可一键导入公共工具函数库 `SpringHttp`（`bearer / tenant / channel / md5 / hmacSha256 / aesEncrypt / aesDecrypt / unwrap / assertCode`）。
  - **脚本沙箱增强（`script.rs`）**：新增 `pm.request.setHeader(k, v)`、`pm.request.headers.upsert / set / add / remove / get`、`pm.request.updateBody(objOrStr)`（对象自动 JSON 序列化并补 Content-Type）与 `pm.request.body / url` 赋值修改，直接作用于真实发出的请求；沙箱暴露 Node `crypto`（MD5 / SHA 系列 / HMAC / AES 加解密 / `randomUUID`）、`Buffer`、`btoa` / `atob` 与受限 `require('crypto')`；新增 `pm.test(name, fn)` 与 `pm.expect(actual)`（`toBe / toEqual / toContain / toBeTruthy / toExist / toBeGreaterThan`），断言失败汇总进脚本错误并标记请求/用例失败；`pm.response.getHeader('set-cookie')` 合并多个同名响应头；修复单次发送未拼接项目公共脚本库的问题（现与批量运行一致）。所有内置模板已逐个在真实 Node 沙箱跑通（15/15 含工具库组合与 AES 加解密往返）。
  - **请求头 Key / Value 智能提示**：`KVEditor` 新增可选 `presets` 与 `variables` 属性，Headers 表格输入名称时弹出匹配候选（内置 35+ 通用 / SpringBoot / Sa-Token / JeecgBoot / SpringBlade / 多租户 / 网关 / 渠道常用头及中文说明，自动过滤当前表格已存在的头），回车选中后自动填入默认值（空值时）、聚焦 Value 输入框并展示该键全部推荐值（如 `Content-Type` 的 JSON/form 候选、`Authorization` 的 `Bearer {{token}}` 等）与 `{{变量}}` 候选；支持在输入中途用 `{{` 触发变量补全，键盘 `↑↓` / `Enter` / `Esc` 导航；下拉菜单通过 `{@attach portal}` 挂载到 `document.body` 按视口定位并自动翻转，不被滚动面板裁切。用例请求覆盖与变体 Header 同样享受该提示。
  - **请求体编辑器细节修复**：`CodeEditor` 补齐 `closeBrackets()` 与 `closeBracketsKeymap`（输入 `{` / `"` 自动配对、紧接着敲闭合引号直接跳过不重复插入、选中内容按引号自动包裹、Backspace 成对删除、回车展开并缩进）、`indentUnit("  ")` 与 `indentWithTab`；修复 `{{变量}}` 补全覆盖 JSON 语言默认补全的问题（改为挂载到语言 autocomplete 数据源，与默认补全共存）；所有 `raw` 子格式（含 plain / html）及 GraphQL Query 均统一使用 CodeMirror；修复请求体 `.tab-body` 非 flex 容器导致 CodeMirror 高度循环撑开（曾高达 1000+ px）溢出面板的布局缺陷，实测编辑器高度受控且支持一键格式化。
  - **复杂微服务环境三维正交模型（解决 SIT/UAT × SIT1–SITxx 几十个 IP × 网关/业务/边车切换）**：
    1. **主环境（阶段基线）**：如 `SIT`、`UAT`，存阶段公共账号、token 等；仍是 `pm.environment.set` 回写目标与顶栏环境下拉。
    2. **叠加变量层（节点差异覆盖）**：`environments.kind = 'overlay'`，只存某节点差异的少数变量（如 `gatewayUrl`、`directUrl` 或 `tenantId`）。可为 `SIT-01`…`SIT-xx` 建几十个轻量节点层（支持克隆为副本、按 `SIT-{n}` 模板批量生成 1–50 个），多选叠加时按顺序后者覆盖前者，支持上移/下移调整优先级。
    3. **访问通道路由（网关 / 业务直连 / 边车 / 自定义）**：切换 `routeId` 即把 `baseUrl`（或自定义目标变量）映射为 `{{gatewayUrl}}` / `{{directUrl}}` / `{{sidecarUrl}}`（支持嵌套 `{{}}` 展开），所有使用 `{{baseUrl}}/api/...` 的接口瞬间整项目切换入口，无需逐个改 URL；也可自定义路由名称、目标变量名与任意表达式。
    - 变量优先级统一为 **`临时 > 目录 > 路由通道 > 叠加层（越靠后越高） > 主环境 > 全局`**；顶栏提供「叠加 / 路由」快捷弹层（节点搜索多选 + 通道一键切换，按钮实时显示如 `SIT-07 · 网关入口`）与「环境组合与路由」管理弹窗（`EnvStackModal`：三栏分层管理 + **当前组合最终生效变量与来源预览表**，直观看到每个 key 被哪一层覆盖）。组合状态持久化在 SQLite `settings` 表，对单次调试、测试计划批量运行、场景运行、CLI 以及脚本内 `pm.environment.get`（`merged_env_vars`）同时生效。
  - **用例分渠道与参数变体（`CaseVariant`）**：用例支持业务渠道标识 `channel`（编辑器内一键填入 wechat / app / h5 / pc / openapi，列表显示渠道徽标并可按渠道筛选）与参数变体列表 `variants`（每组含名称、变体级渠道、启用开关、**临时变量覆盖**（最高优先级注入，直接驱动请求里的 `{{变量}}`）、Query 同名替换合并、Header 忽略大小写增量合并（不丢弃其他请求头）、Body 整体覆盖与备注）。在测试计划批量运行与用例页「运行全部变体」中，有启用变体的用例自动按变体展开为独立测试项（报告与 JUnit 中命名为 `用例名 · 参数组名`），断言与提取规则全部共用；渠道过滤同时匹配用例 `channel` 与变体 `channel`（如只跑 `app` 渠道的所有参数组）。大规模渠道 × 参数矩阵也可与 CSV 数据集搭配（CSV 列放 `channel` 及参数列）。
  - **相对路径自动补前置 URL 与真实地址预览**：新建接口 URL 默认为空并自动聚焦，直接输入或粘贴以 `/` 开头的路径（如 `/api/buzz/getxxx`）会自动补为 `{{baseUrl}}/api/buzz/getxxx`（前置变量名默认 `baseUrl`，与主环境、叠加层及网关/业务直连/边车通道路由联动，光标保持在路径后继续输入），输入完整 `http(s)://` 地址不会重复添加；URL 行下方新增「实际地址」实时预览栏，按后端优先级合并变量并嵌套展开显示最终真实 IP+端口+路径（含 Query），支持一键复制，未定义变量红字提示直达变量管理（替代原先重复的变量名 chips）；后端 `http::build_request` 对 `/` 开头的相对路径同样自动拼接环境 `baseUrl` 兜底（未配置时给出中文提示，不再错误拼成 `http:///...`）。「实际地址」栏左侧常驻**只读环境与服务标签**（纯 `span` 不可点击、鼠标悬停查看完整来源）：环境标签智能合并主环境与叠加层名（如 `SIT-07`，按 SIT 蓝 / UAT 橙 / 生产红语义配色），服务标签显示当前入口（`网关` / `业务直连` / `边车` / `默认入口` 或自定义路由名，如 `业务-订单系统`）。截图见 `docs/ui-refine/11`–`13`。

  - **真实运行验收**：自动化 E2E 在隔离临时项目中完成 22 项断言并全数通过（测试后自动删除临时项目并恢复原项目与主题）：网关/直连/边车三端口真实路由切换请求命中不同实例、登录 Token 写回环境、Bearer/叠加 `tenantId`/HMAC 签名到达后端、公共脚本函数单次发送可用、4 变体展开 3 通过 1 业务断言失败、`channels=['app']` 只跑 2 项 App 变体、UI 点击运行变体渲染结果表、真实键盘输入 `{` 配对 `{}` 与回车 2 空格缩进、双引号一次成对且闭合不重复、JSON 格式化 13 行无报错。新增截图见 `docs/ui-refine/` 下 `06`–`10` 号。

- **自测报告与 Tools 工具箱两个一级模块（2026-12-29 第 6 步）**：数据库升至 **schema v7**（新增 `selftest_reports`、`selftest_items` 两张表，共 **23 张表**），Tauri 命令增至 **110 个**，Rust 单测 160 项全部通过：
  - **自测报告模块（`selftest.rs` + `SelfTestPage.svelte`）**：按项目组织多份自测报告（名称、版本、测试环境描述、负责人、报告状态与总体备注）；左侧按**分类**分组展示场景，支持**分类下拉过滤 + 优先级 P0/P1/P2/P3 筛选 chips + 关键词搜索**，顶部实时显示场景数、通过/失败/阻塞与通过率统计。每个场景包含优先级、场景结论（未执行/通过/部分通过/不通过/阻塞，支持**按步骤状态一键自动汇总**）、前置条件、备注与有序步骤（支持增删、上下移动）；每个步骤记录操作步骤、预期结果、实际结果、状态与步骤备注。**步骤不依赖接口也能完整使用**：「粘贴剪贴板文本」一键把剪贴板验证结果追加到实际结果，支持在步骤卡片上 **Ctrl+V 直接粘贴截图** 或点「选择图片」上传本地图片（经 `save_selftest_image` 以 UUID 文件名存入应用数据目录 `selftest-images/`，`get_selftest_image` 返回 data URL 显示缩略图），点击缩略图全屏大图预览（Esc 关闭）。**涉及接口的步骤**可在卡片底部下拉选择项目接口并点「执行接口并回填结果」，自动携带当前环境变量、叠加层、通道路由与前后置脚本发起真实请求，把请求地址、HTTP 状态码、耗时与响应摘要回填到「实际结果」并联动步骤状态（完整响应同时存历史便于回看）。导出能力：**导出单文件 HTML 报告**（自动先保存当前未落库内容；内嵌 base64 截图、KPI 统计卡片与分类汇总表、按分类分节展示场景与步骤表，区分「接口步骤/手工步骤」标签，HTML 全量转义防注入，带打印样式可直接转发分享或用浏览器 Ctrl+P 另存为 PDF）；另支持**复制 Markdown 自测摘要**到剪贴板，便于直接粘贴到飞书 / 企微 / 钉钉。
  - **自测报告「表格视图」（2026-12-29 增补，`SelfTestTable.svelte`）**：针对单需求有 10–30+ 条自测案例的场景，自测报告默认采用**全宽表格视图**（顶部可一键切换「表格视图 / 卡片详情」两种模式，数据模型完全共用，HTML 与 Markdown 导出无需改动）：
    - **一屏展示与直接编辑**：一行对应一条案例，列含勾选、序号、分类（带已有分类联想 datalist）、优先级（P0–P3 彩色下拉）、场景/用例名称、测试步骤、预期结果、实际结果（悬停可一键「贴文本」）、截图缩略图与贴图按钮、执行结果（绿通过/红不通过/紫部分通过/橙阻塞/灰未执行彩色下拉）、备注与操作（详情/删除）；表头吸顶冻结，横向可滚动。测试步骤/预期/实际支持**多行文本与有序步骤双向映射**（每行对应一步，保留原步骤截图与接口绑定）。
    - **自动保存与键盘流**：单元格编辑停止 0.75 秒自动落库（替换新建草稿行时自动保持输入焦点与光标位置，不跳行不丢字），也可关闭自动保存手动点「保存全部」或按 `Ctrl+S`；`Tab` 在单元格间顺序切换，`Ctrl+Enter` 新增一行并聚焦标题；底部「新增一行」「+5 行」快速搭表。
    - **行内粘贴截图与 Excel 数据**：在任意行内按 **`Ctrl+V`** 即可把剪贴板截图贴到该行并立即保存（缩略图点击看大图，支持选图/减图）；在任意行粘贴**多行多列 Excel 数据（含 Tab 与换行）**会自动识别并批量导入为新案例行而不挤进单个文本框。
    - **Excel 双向互通**：「Excel 导入」弹窗支持粘贴 Excel/飞书表格（自动识别表头列名映射，无表头按标准列序映射）或纯文本每行一条标题（自动去 `1. ` 序号），带实时预览与默认分类/优先级设置；「复制到 Excel」按 RFC 4180 引号规则复制当前筛选行（可直接 Ctrl+V 进 Excel/飞书且保留单元格内换行）；「导出 CSV」由后端生成带 UTF-8 BOM 的 CSV（Excel 双击无乱码，多步内容按编号合并到单元格）。
    - **批量操作与筛选**：分类下拉、P0–P3 优先级 chips、执行结果下拉与全文搜索组合筛选；勾选任意多行后可**批量设为通过/不通过/阻塞/未执行**（同步步骤状态与顶部通过率统计）或批量删除。点行尾「详情」自动冲刷表格未保存内容并切换到原卡片视图进行接口执行回填与分步编排。
    - 纯函数解析单测（TSV 往返、多行引号单元格、表头智能映射、换行对齐拆分与纯文本标题清洗）通过；真实客户端 E2E 验证 22 行导入、自动落库、行内贴图、批量标通过、复制 TSV、CSV/HTML 导出与视图切换全部通过。截图见 `docs/ui-refine/17-selftest-table-view.png` 与 `18-selftest-excel-import.png`。

  - **Tools 工具模块（`ToolsPage.svelte` + 纯 TS 工具库）**：
    - **JSON 处理（`jsonFix.ts`）**：核心是**容错解析器而非正则硬替换**——支持从混杂中文日志、HTTP 请求行、URL 或 cURL 文本中自动提取平衡 JSON 片段（结合引号感知与纯括号平衡双扫描，兼容漏引号导致的错位；过滤 `[http-nio-8080-exec-5]` 这类日志线程名方括号；识别多段独立 JSON 时提供下拉切换且去重包含子集）；支持**缺少字符**（缺右双引号/单引号、缺 `}` `]` 闭合括号、缺逗号、缺冒号、缺失值置 null）、单引号、未加引号的 key 与裸中文/英文值、尾逗号与多余逗号、JS 单行/块注释、弯引号、**全角冒号/逗号仅在字符串外按结构符识别**（字符串值里的中文全角逗号/冒号原样保留）、Python `True/False/None` 与 `undefined/NaN`（置 null）；输出由原生 `JSON.stringify` 生成保证 100% 合法，并实时展示中文修复动作说明（如补全几处右引号、去除几处尾逗号、提取片段位置等）。另提供「压缩（同样容错）/ 字符串转义 / 字符串去转义」模式，支持一键粘贴剪贴板、载入混杂示例、复制格式化版或压缩版。
    - **XML 处理（`xmlTools.ts`，基于内置 DOMParser）**：格式化（2 空格缩进）、压缩、合法性校验（解析失败给出原因，多根节点 XML 片段自动包裹 `<root>` 并提示）、`XML → JSON`（约定属性 `@key`、混合文本 `#text`、同名子节点合并数组）、`JSON → XML`（可指定根标签名，也经容错 JSON 解析器接受非严格 JSON；数组自动展开同名项；非法 XML 标签名自动规范化）、XML 特殊字符转义/去转义，支持「送回输入」在格式化与互转之间连续处理。
    - **MyBatis 日志解析（`mybatis.ts`）**：输入即实时解析，自动识别 `==> Preparing`（含多行 SQL 拼接）与 `==> Parameters` 及 `<== Total / Updates` 返回统计配对，兼容 SpringBoot logback 时间戳/线程/Mapper 全限定语句名前缀；参数切分以类型括号 `(Type)` 后缀为锚点，准确处理 `O'Reilly` 撇号、值内英文逗号 `x,y(String)`、括号 `李四(测试)`、空字符串参数 `(String)` 与 `(null)`；按类型回填为**可直接执行 SQL**（数值不加引号、布尔原样、null→`NULL`、字符串单引号包裹且内部 `'` 转义为 `''`，并跳过 SQL 字符串字面量内的 `?`）；结果展示 Mapper 语句名、Total/Updates 徽标、美化多行或紧凑单行可切换的可执行 SQL、逐参数值与类型标签 chips，支持复制单条或**一键复制全部可执行 SQL（自动补分号）**直接粘贴到数据库客户端执行。
  - **验收**：纯函数单测（Node 直接导入 TS）26/26 通过；客户端内真实 E2E 12/12 通过（模拟 `ClipboardEvent('paste')` 粘贴 Canvas 生成的 PNG 截图并上传持久化、缩略图大图预览与 Esc 关闭、接口真实执行回填响应、重开场景截图仍在、导出 HTML 落盘校验含内嵌 base64 截图与预期/实际结果、JSON 混杂示例容错修复并保留中文全角标点、XML 格式化与转 JSON、MyBatis 复杂参数解析）。截图见 `docs/ui-refine/` 下 `14`–`16`。

- **前置 URL 只读前缀、接口级用例层级与 Apifox 式接口设计（2026-12-29 第 7 步）**：数据库升至 **schema v8**（表数 23 不变，`interfaces` 新增 `design_params` JSON 列、`response_examples` 新增 `schema_json` 列），Tauri 命令 **110 个**（新增 `resolve_request_url`），Rust 单测 **163 项**全部通过：
  - **前置 URL 只读前缀与路径分离**：请求 URL 行改为 `Method Select + 只读前置前缀 + 路径输入框`（对标 Apifox）。当输入以单个 `/` 开头（含刚敲下第一个 `/`）时，输入框左侧立即显示**只读的前置 URL 标签**（显示解析后的真实 IP:端口，如 `http://127.0.0.1:18081`，带小锁图标，不可在输入框内编辑或删除，点击可打开环境变量设置，悬停说明来源为变量 `{{baseUrl}}`）；输入框内只放纯路径 `/api/buzz/getxxx`，不再塞入 `{{baseUrl}}` 字符。一旦不是 `/` 开头（如输入 `http://...` 完整地址或域名），前缀自动隐藏、原样发送不拼接。后端新增 `http::resolve_url_with_vars` 与 `resolve_request_url` 命令，「实际地址」预览、复制 URL、复制 cURL 与发送请求统一解析相对路径；旧版已存为 `{{baseUrl}}/xxx` 的接口自动拆成前缀标签 + 路径显示，兼容无损。
  - **左侧接口树展开用例（接口像目录）**：左侧接口行新增展开箭头与**用例数徽标**（右侧悬停出现 `+` 快捷新建用例按钮，接口右键菜单也可「新建测试用例」）。展开后在该接口下方逐条显示**用例子节点**（flask 图标 + 自定义用例名 + 参数组数/停用标记）与「新建用例」子行，支持右键打开/运行/删除；点击用例自动跳转测试中心「用例」页并精确定位选中该条用例。侧栏搜索框同时支持按用例名/标签搜索（命中用例自动带出其父接口）。左侧树接口展开状态按项目持久化在 localStorage。
  - **用例名称与渠道标签完全自定义**：用例名称就是独立字段（如「比亚迪成功」「吉利成功」「长城汽车成功」），不再绑定固定渠道枚举。「业务渠道 / 自定义标签」改为纯自定义文本（快捷 chips 动态取自当前接口已有标签而非写死 wechat/app/h5），测试中心顶部新增 **「批量新建」** 面板：输入每行一条或逗号分隔的名称列表（自动忽略 `1.` 序号前缀）一键创建多条命名用例，带实时名称预览；「参数变体」的硬编码「微信/App/H5 生成」按钮替换为 **「自定义逗号分隔标签 → 按标签生成参数组」**。
  - **接口设计补齐请求参数与参考响应（`InterfaceDesign.svelte` 重构 + `SchemaTreeEditor.svelte` + `schemaTree.ts`）**：
    - **设计页三段页签**：`请求参数`（默认）/ `返回响应`（带计数角标）/ `基础与说明`（原基础信息与 Markdown 说明）。顶部「保存」按钮一次保存接口设计（`draft.designParams` 纳入脏检查与保存负载）及全部未落库的参考响应。
    - **请求参数设计**：子分区 `Query 参数 / Path 参数 / Header 参数 / Body 结构`。Query 与 Header 表格列含参数名（Header 带常用头 datalist 联想）、类型（string/integer/number/boolean/array/object）、必填、示例值、参数说明与启用开关；支持**从运行 Params/Headers 导入**（同名保留已写的说明与必填）和**同步到运行 Params/Headers**（Query 同步回 URL 查询串）。Path 参数支持从 URL 的 `{param}` 占位符一键提取（避免误识别 `{{变量}}`）并维护类型、必填与示例。Body 支持 raw 子格式（JSON/XML/Text/JS/HTML）、urlencoded 与 form-data 字段编辑；JSON Body 提供**可视化字段结构树**（对象嵌套子字段、数组元素类型与数组元素对象子字段、展开折叠、增删同级/子字段、重命名同步 required 数组）与 **Schema JSON 源码 / 实时示例预览** 三种视图；支持从「数据模型」导入结构、**由运行 Body 示例 JSON 反推字段结构**（容错解析）与**由结构生成示例填入运行 Body**。
    - **返回响应（参考响应 + 数据结构）**：管理多组参考响应（内置 `+200 成功`、`+400 参数错`、`+500 异常` 快捷预设），左侧列表显示状态码色标与未保存点。选中响应可编辑名称、HTTP 状态码与 Content-Type；主区**左右双栏联动**——左栏为「参考响应示例报文」（CodeMirror 编辑 + 美化 JSON），右栏为「数据结构（字段类型定义）」（`SchemaTreeEditor`），中间提供**「由报文生成结构」**与**「由结构生成报文」**一键互转；支持按数据模型生成、导入公共响应、**从当前运行真实响应一键抓取**（自动填状态码/Content-Type/报文并推断 Schema）与「保存全部」。所有参考响应持久化在 `response_examples` 表，与「文档」页共享（`InterfaceDoc` 保存示例时已同步透传 `schemaJson` 防止互清）。
    - **文档页同步增强**：`InterfaceDoc` 的 Query/Header 参数显示类型与必填徽标，新增「Path 参数」区块、「请求体数据结构」字段树表，响应示例显示「含字段结构」标签并支持展开查看字段结构表。
  - **验收截图**：`docs/ui-refine/19-baseurl-readonly-prefix.png`（只读前置前缀 + 路径输入）、`20-sidebar-cases-hierarchy.png`（左树接口下挂比亚迪/吉利/长城汽车成功用例）、`21-custom-case-batch-and-editor.png`（批量自定义命名用例预览）、`22-interface-design-body-schema.png`（Body 字段结构树）、`23-interface-design-response-schema.png`（参考响应示例报文与字段结构双栏联动）。

- **Apifox 式用例体系升级：分组、多标签、同步、断言契约与表格参数组（2026-12-29 第 8 步）**：数据库升至 **schema v9**（表数 23 不变，`cases` 新增 `category` 与 `tags` 两列，迁移自动把旧 `group_name` 迁入 `category`、旧 `channel` 迁入 `tags` 数组，原列保留兼容），Tauri 命令增至 **111 个**（新增 `sync_case_from_interface`），Rust 单测 **171 项**全部通过（0 warning），`pnpm check` 0/0、`pnpm build` 通过，真实客户端 WebView2 CDP 全链路 E2E 11 组场景验证通过：
  - **自由名称 + 分组（单选）+ 多标签（正交组织，单接口用例不引入优先级）**：分组内置 `正向 / 负向 / 边界值 / 安全性 / 其他`（默认「正向」）并支持输入自定义分组文本（带 datalist 联想）；多标签 `tags` 用芯片式输入框（回车/逗号/失焦提交，Backspace 删尾标签，支持项目级常用标签快捷添加，后端自动去重并以 `tags[0]` 派生兼容字段 `channel`）。左侧用例列表顶部新增**带计数的分组筛选页签**（`全部 (N)` + 内置与自定义分组，横向滚轮滑动、隐藏滚动条）与**标签下拉筛选**；左树搜索同步支持按用例 `category` / `tags` 匹配，侧栏用例提示展示完整标签列表。
  - **多选勾选与批量运行结果回显**：用例列表每行带勾选框与全选，支持「运行选中(N)」或「全部运行」（走 `run_test_plan` 按变体展开）；`RunPlanPayload` 新增 `categories` 分类过滤，`channels` 标签过滤升级为同时匹配用例 `tags`（测试计划页筛选器同步升级）。列表行内展示分组彩色徽标、多标签徽标、参数组数与**最近一次运行结果徽标（通过/未通过）**，行悬停可单条立即运行。
  - **页签化用例编辑 + 底部「返回响应 + 校验结果」双栏 Dock**：右侧编辑器拆为 `请求参数`（方法/URL/Params/Headers/Body 覆盖，支持「填充接口 Body 模板」按接口设计 Schema 生成示例）/ `参数组 N` / `断言与提取 N` 三页签，名称直接放在顶部工具栏编辑，第二行固定分组与多标签；底部固定可折叠 Dock：左栏 `返回响应`（格式化响应体、响应头列表、`实际请求` 报文视图、一键复制），右栏逐条展示 `断言`（通过数/总数、失败原因与期望/实际值）、`提取`（变量名、值与写回作用域）、`日志`（脚本输出）。支持**「存为参考响应」**一键把本次运行响应写入接口参考响应并用 `schemaTree` 自动反推字段 Schema。
  - **可视化断言与变量提取增强（Rust 原生引擎扩展，不依赖额外运行时）**：
    - 新增断言类型：`cookie`（从响应 `Set-Cookie` 解析指定 Cookie，支持合并头）与 `schema` **契约校验**（下拉选择接口参考响应或「自动匹配状态码」，通过 `schema_check::validate_text` 校验返回 JSON Schema 并核对期望状态码，未显式存 Schema 时由参考报文自动反推）。
    - 新增比较符：`notIn`（不属于集合）、`isEmpty` / `isNotEmpty`（空值判断，JSON 路径支持识别 null / 空串 / 空数组 / 空对象）、`notMatch`（正则不匹配）；`in` / `notIn` **多值标签输入**（独立 `SetTagsInput` 组件回车添加多元素芯片，兼容粘贴 JSON 数组或逗号分隔文本）；修复耗时 `ne` 运算符前端可选但后端未支持的问题；`eq` 支持带引号 JSON 字符串期望自动去引号；JSON 路径支持下标负数倒数取值（`$.list[-1].id`）；新增快捷添加栏（状态码 200、业务成功码 ∈ 集合、耗时、契约校验、Cookie 存在）。所有请求参数覆盖合并改为按同名 key 替换（`merge_url_query_params`），不再出现重复 query 参数。
    - 变量提取：新增 `cookie` 来源；`ExtractRule` 新增 `template` 字段——正则支持替换模板（如 `$1`、`$2:$1`），JSON 路径当命中数组时可按下标继续取元素（支持负数下标）；新建提取默认写入 `temp` 临时变量避免未选环境时报错，作用域下拉文案中文化。
  - **「同步」接口定义到用例（`sync_case_from_interface`）**：弹层默认勾选 Params、Headers、Body、URL 四项（Method 默认不勾），默认启用「移除接口中已删除的参数名与字段」（可关）；合并时**同步参数 key 与新增字段、保留用例已填参数值**——Query 参数以用例当前生效值优先，新参数取接口 URL/Params/`designParams.query` 示例值；Headers 保留用例已填值并按接口补齐；JSON Body 递归按字段合并保留值，并自动结合接口 `designParams.bodySchema` 生成缺失字段骨架（若用例 Body 非法 JSON 则明确报错拒绝覆盖），同步结果先回显到编辑区由用户确认保存。同时后端直接支持传 `interfaceSpec` 传入未保存接口草稿进行预览合并。
  - **参数组（variants）表格批量模式**：新增 `VariantTableEditor` 与纯函数库 `src/lib/variantTable.ts`（Node 原生类型剥离单测通过），支持 `表格批量` / `卡片详情` 双视图；表格自动汇总所有参数组的 `vars` 键为动态变量列（可新增/移除变量列），单元格支持 **Excel 多行多列直接 Ctrl+V 粘贴**（自动扩展行数）、回车跳下一行同列；提供「导入 / 粘贴表格」弹窗（粘贴 TSV/CSV 或上传本地 CSV 文件、表头自动识别中文别名与变量列、追加/替换模式）及 **导出 UTF-8 BOM CSV**（Excel 直接打开中文不乱码）与「复制表格」到剪贴板。
  - **调试与修复记录**：debug 构建 `additional_browser_args` 同时追加 `--remote-allow-origins=*`（仅 debug 生效），解决新版 WebView2 DevTools 拒绝 CDP WebSocket Origin 的问题；修复了「同一 tick 内输入并回车清空草稿时 Svelte 跳过 DOM value 回写导致残留文本、后续失焦重复加标签」的细节 bug（`bind:value` + 显式清空 DOM 值，并以 E2E 断言 `input.value === ""` 与芯片数组精确相等回归验证）。
  - **验收截图**：`docs/ui-refine/24-case-category-tags-list.png`（分组页签 + 多标签 + 左列表）、`25-sync-popover-defaults.png`（同步弹层默认勾选）、`25b-sync-merged-params-kept-values.png`（同步后保留已填值）、`26-case-assertions-multivalue-editor.png`（多值标签、Cookie 断言与提取编辑器）、`27-case-run-dock-pass.png`（运行通过双栏 Dock 与提取结果）、`28-case-contract-and-fail-detail.png`（契约校验与失败明细）、`29a-variant-table-imported.png` / `29b-variant-table-run-results.png`（参数组表格导入与批量运行结果）、`30-sidebar-case-tree-hierarchy.png`（左树接口下用例层级）、`31-sidebar-case-jump-to-editor.png`（侧栏点用例跳转选中）。


- **用例主 Tab 化（带模板的接口）与可视化数据模型编辑器（2026-12-29 第 9 步）**：沿用第 8 步 schema v9（23 张表、111 个 Tauri 命令、Rust 单测 **171/171** 通过 0 warning），`pnpm check` 0/0、`pnpm build` 通过，真实 WebView2 客户端 CDP 全流程 E2E 6 组大场景验证通过（基于对 Apifox Web 版「建模型→建接口→存用例→多用例 Tab 并行→执行用例」全流程实机调研，参考截图存于 `docs/ui-refine/apifox-flow/`）：
  - **用例像接口一样在主标签栏打开（复刻 Apifox `apiCase` 工作流）**：左树「接口管理」下展开的用例子节点（烧瓶图标）点击后**在顶部主 TabBar 打开独立的用例 Tab**（紫色烧瓶图标 + 标题 `接口短名 (用例名)`），与接口 Tab（Method 徽标）、快捷请求 Tab、数据模型 Tab 并排切换；左树重复点击同一已打开用例只激活已有 Tab（按 key 去重不重复开）。接口原有的「测试中心」仍可通过用例右键「在测试中心编辑」进入。
  - **用例 Tab = 一套带模板的接口调试工作台（`CaseRequestPanel` 包装 `RequestPanel mode="case"`）**：打开用例时把接口基础请求与 `requestOverride` 合并成完整 `Draft`，Params/Headers/Body/Auth 直接显示该用例**实际生效的参数值**（而非空白覆盖框），改参数即改模板；URL 行保留只读前置 URL 前缀、环境/路由标签与真实地址解析预览。内层页签为 `Params / Headers / Auth / Body / 断言与提取 N / 参数组 N / 设置`（不再误展示接口全局脚本页签）：「断言与提取」支持可视化规则编辑与「保存并运行断言」直接查看后端逐条校验与提取结果；「参数组」内嵌第 8 步表格批量模式与全部运行。响应区直接复用接口的 `ResponsePanel` 与上下/左右分屏拖拽。
  - **保存与命名弹窗（`SaveCaseModal`，保存交互已于第 10 步按 Apifox 原生习惯优化）**：从接口 Tab 点「存为用例」、用例首次保存（未命名落库）或点 URL 行「另存为」（以及标题旁的重命名铅笔按钮）会弹出命名弹窗：预填名称 + **建议后缀 chips**（成功 / 失败 / 参数有误 / 缺少必填参数 / 记录不存在 / 数据为空 / 没有权限）+ 分组（内置 5 类 + 自定义联想）+ 多标签（TagInput）+ **同时保存响应** 勾选（把最近一次响应自动保存为接口参考响应并反推 Schema）+ 备注；支持「保存」覆盖当前用例（改名同步 Tab 标题与左树）与「另存为新用例」新开独立用例 Tab。已落库的用例 Tab 点「保存」或 `Ctrl+S` **直接静默写库不弹窗**（与 Apifox 用例 Tab 原生行为一致）。从接口 Tab 首次保存为用例时**保留接口 Tab 不动，额外自动新开烧瓶用例 Tab**。用例 URL 行另配紧凑「存响应」开关与「删除」按钮（二次确认后同步关闭已开 Tab）。
  - **左树下新增「数据模型」入口与可视化模型主 Tab（`ModelTabEditor` + `SchemaTreeEditor variant="model"`）**：左树底部固定可折叠「数据模型」分组（数量徽标 + 悬停 `+` 按钮 + 模型节点列表 + 「新建数据模型」行，支持右键打开/新建/删除）。新建或点击模型均在顶部主 TabBar 打开 `新建数据模型` / 模型名 Tab（保存前带脏检查蓝点，空白未命名草稿重复点新建会复用激活而非连开多个空 Tab）。模型 Tab 含大号名称输入（占位「数据模型名称，建议使用代码模型名称或同义词」）、「项目内共享」标识、说明输入、显式「保 存」与「删除模型」按钮，以及可视化字段表格：根节点条、嵌套对象/数组展开、字段名增改、类型下拉（透明无边框）、**红星 `*` 必填点击切换**、Mock / 示例值、`中文名`（存入 Schema `title`）、`说明`（`description`）、添加子字段/同级/删除；自带「字段结构 / Schema JSON / 示例预览」三视图切换。
  - **「通过 JSON 生成」弹窗与智能合并**：支持粘贴或一键读取剪贴板 JSON 报文（自动截取 `{...}` 容错）或 JSON Schema，提供「智能合并（保留已写中文名、说明、示例/Mock 与已勾必填）/ 覆盖全部字段」两种写入方式（`schemaTree.ts` 新增 `mergeSchemaWithExistingMeta` 纯函数）；保存后写入 `data_models` 表并立即在左树数据模型分组显示，接口设计 `SchemaTreeEditor` 的「数据模型」导入处可直接使用。
  - **Tab 持久化与快捷键**：用例 Tab（含未保存草稿的完整参数、`caseMeta` 与基线签名）和数据模型 Tab 随项目写入 `localStorage` 并在恢复项目时还原（已删除的所属接口自动过滤跳过）；非接口 Tab 修改后关闭弹未保存确认框；`Ctrl+S` 在用例 Tab 上直接保存当前用例（未命名新用例先弹命名框），`Ctrl+Enter` 直接发送当前用例请求（后端自动继承所属接口的前后置脚本与公共参数）。
  - **验收截图**：`docs/ui-refine/32-save-case-naming-modal.png`（保存为用例命名弹窗与后缀建议）、`33-case-tabs-parallel-sidebar.png`（接口 Tab + 多用例 Tab 并行与左树用例挂载）、`34-case-tab-send-response-200.png`（用例 Tab 改参发送与真实响应）、`35-case-tab-assert-panel-pass.png`（用例内断言执行 1/1 通过）、`36-data-model-fields-from-json.png`（模型字段树与中文名填写）、`37-data-model-saved-tab.png`（智能合并新增字段保留中文名并保存挂载到左树）。

- **WebView2 界面内存优化（后台低内存 + 手动回收，2026-12-31）**：schema 仍为 v10，Tauri 命令 **118 个**（新增 `get_background_low_memory`、`set_background_low_memory`、`release_ui_memory`），新增 `src-tauri/src/mem_opt.rs` 通过 WebView2 官方 `ICoreWebView2_19::SetMemoryUsageTargetLevel`（Runtime 114+）调整内存目标级别（Low/Normal），不刷新页面、不销毁 DOM、不影响后端 Mock/定时任务。切后台失焦 10 秒（最小化 3 秒）自动进入 Low，回前台立即恢复 Normal；「设置 → 内存」页签提供开关与「立即释放界面内存」按钮（Low 1.5s 后自动回 Normal）。实测最小化 12 秒物理工作集（Working Set）从 **505.7 → 411.8 MB（少占约 94 MB）**、私有提交内存 **388.1 → 372.9 MB**，切回前台 4ms 响应、无刷新；手动释放后工作集一度降至 **373 MB**。注意该机制主要是让内核把冷页换出/回收缓存以降低物理内存占用，并非全部永久释放提交配额。截图 `docs/ui-refine/65-memory-settings-tab.png`。

- **内网开箱适配、Node 引导与面向 50–120 常用接口的 CPU/内存性能优化（2026-12-30）**：schema 保持 **v10**（23 张表，`AppSettings` 新增 `node_path` 存于 settings KV），Tauri 命令 **115 个**（新增 `get_node_status`、`set_node_executable_path`），Rust 单测 **179/179** 通过（0 warning），`pnpm check` 0/0、`pnpm build` 通过，真实客户端黑盒 E2E 与性能复测全过。
  - **WebView2 内网免装确认**：核对 Tauri 2.13 NSIS 模板源码——安装器先查 `HKLM`（WOW6432Node / 64位）与 `HKCU` 注册表 `EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}` 的 `pv` 版本值，**已安装 WebView2 则整段跳过安装与下载**（`Check if Webview2 is already installed and skip this section`），运行时同样自动识别系统 WebView2，因此 `tauri.conf.json` 保持默认配置即可。
  - **Node.js 检测、缺失提示与自定义路径**：脚本查找优先级为 `settings.node_path`（持久化设置）> 环境变量 `PULSE_NODE_PATH` > 系统 PATH；启动 `node` 统一剥离 `ELECTRON_RUN_AS_NODE` / `NODE_OPTIONS` 环境变量防宿主污染。`ScriptPanel` 与公共「脚本库」在检测不到 Node.js 时显示非阻塞引导条；发送/执行带脚本请求报「未找到 Node.js」时（`send()` 响应错误与 `toast` 统一钩子）自动弹出 `NodeSetupModal` 安装引导（明确提示纯接口调试/断言不需要 Node，支持复制官网地址、选择本地 `node.exe`、输入路径校验 `node --version` 通过后保存立即生效，也支持一键清除自定义路径）。
  - **常驻 Node worker 池（`script.rs`）**：由每次执行新起 2 个 `node -e` 进程（每个冷启动 ~125ms）改为最多 **4 个**按需常驻 worker 进程复用，stdin/stdout 逐行 NDJSON 通信；每个任务仍新建独立 `vm` 上下文（脚本间全局/变量零串扰），自动清理脚本残留 `setTimeout/setInterval`、捕获 `unhandledRejection` 防误杀 worker；空闲 **90 秒 worker 自动退出**（闲置内存回落为 0）；自定义路径变更时按 generation 自动退役旧 worker；worker 管道异常自动重建或回退单次执行，脚本超时只杀本 worker 不盲目重跑慢脚本。
  - **测试计划 HTTP 连接池复用**：`runner.rs` `execute_target` 由每条请求 `netclient::create_client` 新建 `reqwest::Client` 改为 `state.client_for_settings` 复用连接池（`load_ext_settings` 后即释放 DB 锁），并发上限由 16 放宽至 32（默认仍为 4）。
  - **JSON 树懒解析与内存收敛**：响应到达时仅做 `serde::de::IgnoredAny` **零 DOM 分配**的流式语法校验（非法 JSON 提示逻辑不变），原文存入 `JsonDocStore.pending`（上限 8 份），仅在用户展开树（`json_root`/`json_children`）或搜索（`search_json_doc`）时才 `parse_doc`；已解析节点树缓存上限由 12 降为 6；超 256KB 的响应落盘 blob 改 `tokio::fs::write` 异步写；`Cargo.toml` release `opt-level` 由 `"s"` 改为 `3`（保留 `lto=true`/`codegen-units=1`/`strip=true`）。
  - **实测对比（同一台机器 Debug 包、本机回环 HTTP）**：带前置+后置脚本顺序请求平均 **318.2ms → 7.3ms（快约 44 倍）**，10 并发跑 40 条墙钟 **5.69s → 50ms（快约 114 倍）**，脚本 worker 进程数峰值封顶 4 个（旧版每次请求 2 个瞬时进程）；测试计划 240 请求并发 4 吞吐 **353 → 1218 req/s**、并发 16 **309 → 1262 req/s**（均 0 错误）；509KB JSON 10 次发送平均 **83.5 → 29.1ms**。验证截图 `docs/ui-refine/63-node-missing-guide-modal.png`、`64-script-library-node-missing-banner.png`。

- **自测报告开发者自测与代码评审视角深度打磨（2026-12-30）**：数据库升级至 **schema v10**（`selftest_reports` 新增 `meta_json` 列存分支/Commit/改动说明/遗留风险/提测结论/变更接口范围，仍为 **23 张表**；`SelfTestStep` 新增 `caseId`、`execSource`、`lastRunAt`、`httpStatus`、`durationMs`、`assertTotal`、`assertPass`、`assertFailMsg`、`finalUrl`、`envSnapshot`、`evidence` 均带 `serde default` 向后兼容），Tauri 命令 **113 个**（新增 `read_selftest_git_info` 读取本地仓库分支/短 Commit/未提交文件数，Windows 下 `CREATE_NO_WINDOW` 不闪黑窗；项目用例列表复用已有 `list_project_cases`）。Rust 单测 **176/176** 通过（0 warning），`pnpm check` 0/0、`pnpm build` 通过。
  - **解决的开发者痛点**：
    - **不再从零誊写**：新增「从接口/用例生成场景」（`SelftestGenerateModal.svelte`），支持按测试用例（默认，带断言）或按接口批量勾选，自动以接口目录名做分类、自动把用例断言翻译成人话预期结果（`expectedFromAssertions`，如 `HTTP 200；JSON 路径 $.code 等于 0`），自动去重报告中已存在的用例/裸接口场景，可「仅生成」或「生成并立即实测」。
    - **一键真跑实测、不再只看 HTTP 200**：表格视图工具栏新增「一键实测 / 实测所选」与顶部「一键实测全部 / 重跑未通过 / 实测此场景」（`store.runSelftestItems` 顺序执行、实时进度计数、支持「停止」取消）。绑定测试用例（`caseId`）的步骤调用 `api.runCase` 执行参数覆盖、前后置脚本与断言，**按断言结果而非裸 HTTP 200 判定通过/失败**（实测验证 HTTP 200 但 `code=500` 会被判为不通过）；未绑定用例仅关联接口的步骤走裸接口直跑并如实标注「仅按状态码判定」。场景状态自动按步骤汇总并落库保存（draft 报告自动转 active）。
    - **结果不堆叠、证据可复查、失败能直达调试**：重跑直接刷新简明 `actual` 结论（如 `HTTP 200 · 2ms · 断言 2/2 通过`），不再无限 `\n\n` 追加；完整证据（请求方式与实际 URL、环境入口快照、逐条 `[PASS]/[FAIL]` 断言明细、预期/实际值、响应片段）存入 `s.evidence`，详情页显示证据徽章与 `<details>` 折叠证据块，表格状态列下方显示「实测·断言 x/y / 直跑 HTTP / 手工标记」小徽标。绑定选择器统一列出「用例（带断言）/ 接口（仅状态码）」，用例步骤旁提供「打开用例调试」直接跳转 `openCaseTabById`。纯手测场景继续支持 Ctrl+V 截图与文本。
  - **解决的代码评审痛点**：
    - **识别「真跑 vs 手点全绿」**：顶部「评审看板」（`review-board`）区分**实测自动通过**（有执行证据）与**手工标记通过**（无接口执行证据），列出 P0 核心通过率、失败/阻塞、未执行/部分通过数；HTML 导出同样为每个场景与步骤打上 `用例实测 / 接口直跑 / 手工确认` 徽章（手工通过步骤明确提示「手工填写结果（无接口执行证据）」），CSV 导出也追加「证据方式 / 断言情况 / 最近实测时间」三列。
    - **变更范围可追溯与漏测自检**：报告支持填写分支与 Commit（一键「读取 Git」自动拉取分支、短 SHA 并提醒未提交文件数，本地路径记忆在 `pulse.st.gitRepo`）、「本次改动说明」、「遗留风险与规避」；「圈选变更接口」（`SelftestScopeModal.svelte`）圈定本次涉及的接口范围后自动计算覆盖度 `c/n`，未覆盖接口标红并可一键「补齐并实测 N 个未覆盖接口」（优先用其测试用例，无用例则裸接口生成并实测）。
    - **明确提测结论灯**：自动给出 `可提测 / 有条件提测（含未执行或部分通过）/ 不建议提测（含失败或阻塞）` 结论，也允许负责人手动覆盖（`meta.verdict`）。
    - **PR 友好的输出**：「复制 PR 摘要」（`buildPrMarkdown` 纯函数）输出一屏精简 Markdown——结论置顶、分支/Commit/环境、改动说明、统计表、风险与未通过项清单、遗留风险、变更接口覆盖表，完整步骤与实测摘要放进 `<details>` 折叠块（实测验证约 1.5 KB，不再把几千字响应报文铺进 PR）；「导出评审版 HTML」（`build_selftest_html_with_scope`）在头部增加结论横幅、风险与未通过项专区表格、变更覆盖表（未覆盖行红底高亮）以及可展开的断言明细 `<details class="ev-det">`，全量 HTML 转义防 XSS。
  - **纯函数与文件**：`src/lib/selftestReview.ts`（统计/覆盖度/PR Markdown/预期生成/批量场景构造，Node `--experimental-strip-types` 单测通过）；新增组件 `SelftestGenerateModal.svelte`、`SelftestScopeModal.svelte`；验证截图 `docs/ui-refine/59`–`61`。

- **左上角环境切换与配置页统一到「IP 即环境 + 端口表」极简模型（2026-12-30 第二轮简化）**：schema 仍为 **v9**、命令 **112 个**、Rust **176/176** 通过，`pnpm check` 0/0、`pnpm build` 通过，真实客户端黑盒 E2E 全过（截图 `docs/ui-refine/56`–`58`）。
  - **左上角下拉只剩两步（`TopBar.svelte`）**：① **环境 IP**：每行直接显示名称 + IP 单选切换，底部常驻一行「IP + 名称(如 SIT)」输入框回车即新增环境；② **请求怎么走**：`默认 | 走网关 | 直连服务 | 走边车` 四格分段按钮一键切（点网关/直连/边车经 `store.selectChannelQuick` **自动开启 `hostCompose`**，主界面不再出现该复选框），下方一行实时地址预览 + 直达「改端口表 →」。差异覆盖、多选、`hostCompose` 回退开关与自定义入口全部收进**默认折叠**的「高级」区。顶栏按钮也直接带上当前 IP 小字与通道胶囊。
  - **配置页与下拉对齐同一思路（`EnvStackModal.svelte` 单页重构）**：去掉原「当前生效一览 / 编辑环境与变量」两个割裂页签，打开即是同一页——顶部心智条（1 环境=IP → 2 端口=服务表 → 3 自动拼地址）+ **关键词试搜地址框**（输入 `sit 8918` 等空格/逗号关键词实时列出拼好的真实 URL，点主区域全局切到对应环境与通道，或点「仅此接口用」只覆盖当前接口前缀）。主体左右两栏：**左栏「1. 环境 IP」**（名称 + IP 无边框行内直改，失焦/`change` 经 `store.updateBaseEnvIpName` 自动同步写回 `host` 与 `scheme://IP` 的 `baseUrl` 并保留其他变量；底部行内新增；删除二次点击确认经 `store.removeEnvironmentById` 并自动清理 `overlayIds` 引用）；**右栏「2. 端口与服务匹配表」**（网关端口、边车端口/地址、兜底端口三格 + 服务名/多关键词/端口/限定IP 表格直改，预览实时联动、失焦自动保存 + 底部三通道实时地址预览与网关/直连/边车快捷切换胶囊）。高级差异覆盖（新建/克隆/批量生成/排序/编辑）与原始 KV 变量、静态 `gatewayUrl/directUrl/sidecarUrl`、自定义路由收在底部两个默认折叠面板，能力零丢失。`store.openEnvConfig("main" | "ports" | "vars")` 统一各入口并支持定位到端口表或展开原始变量区。

- **点击前缀 URL 多关键词搜索并指定前置地址（2026-12-30）**：schema 仍为 **v9**（覆盖字段存于 `interfaces.design_params` JSON 与用例 `request_override` JSON，零数据库迁移），Tauri 命令 **112 个**（`resolve_request_url` 增加可选 `baseUrlOverride` 参数），Rust 单测 **176/176** 通过（0 warning），`pnpm check` 0/0、`pnpm build` 通过。
  - **交互**：点击 URL 行左侧前置地址标签（`data-testid="url-prefix-btn"`，图标为放大镜，单独指定后变图钉+绿色左边条）弹出 `PrefixSearchModal`。输入框支持**空格、英文/中文逗号、顿号、分号分隔多个关键词（AND 同时满足）**，候选来源为项目内所有基础环境的「环境默认地址 + 网关 + 各业务服务直连规则（含中文名、多关键词、限定 IP 过滤）+ 直连兜底 + 边车 + 自定义路由」，标签也支持输入 IP（环境未配 `host` 变量时自动从 `baseUrl` 提取 IP）、中文服务名（支持「库存B」模糊匹配「库存服务B」）、精确端口（纯数字词不误匹配更长端口串如 18912）、通道名（网关/直连/边车）。下方提供快捷关键词 chips（点选切换加入搜索串）、匹配结果列表（显示环境胶囊、通道类型、服务名、加粗前置 URL + 淡色当前接口路径预览、命中详情）、键盘 `↑/↓` 选择 + `Enter` 应用 + `Esc` 关闭，以及底部「手动输入/粘贴任意前置 URL」兜底输入框。
  - **生效语义（重要）**：点选某条 URL 默认将该地址作为**当前接口/用例的前置地址覆盖**（`designParams.baseUrlOverride` / `RequestOverride.baseUrlOverride`），**立即落库保存**并优先于环境 `baseUrl` 与组合通道端口规则（后端 `http::build_request` 统一注入 `baseUrl` 与 `__pulseChannelBase`，相对路径和写死的完整 URL 的 origin 都换成该地址，接口路径与 Query 不变），**不改动全局环境或请求入口**（可在顶栏看到全局仍是原网关/直连配置）；下方作用域标签同步显示「已指定前缀」。弹窗顶部提供「恢复跟随环境/通道」一键清除覆盖；每行右侧「全局」按钮则用于把整个项目全局环境与请求入口切到该候选（并清除当前覆盖使其跟随）。
  - **验证与截图**：纯函数 `src/lib/prefixSearch.ts` Node 单测通过；真实 8 个本地 HTTP 服务器（SIT `127.0.0.1` 与 UAT `127.0.0.2` 同端口多服务拓扑）+ 桌面客户端黑盒 E2E 全过（含库存接口搜索指定订单端口后真实发到订单服务器、清除覆盖回到网关、`127.0.0.2 库存B` 键盘回车落到 UAT 库存服务器、自定义地址发到边车）。截图 `docs/ui-refine/52`–`55`。

- **环境与路由直观化、用例直接保存与模型 `$ref` 级联同步（2026-12-29 第 10 步）**：沿用 schema v9（23 张表），Tauri 命令 **112 个**，Rust 单测 **175/175** 通过（0 warning），`pnpm check` 0/0、`pnpm build` 通过，真实 WebView2 客户端 CDP 黑盒 E2E 全过：
  - **顶栏统一环境切换器（替代原先「环境下拉 + 叠加/路由按钮 + 滑块设置」三个并列入口）**：现在只有一个醒目的环境切换按钮（显示当前环境名，叠加差异或切换入口时带 `+SIT-07` 绿标 / `网关` 黄标小胶囊）加一个编辑变量齿轮。点击展开**三段式面板**：① `环境（选一套基础配置）` 单选列表；② `请求发到哪？（替换前置地址 {{baseUrl}}）` 选项直接列出**实际 URL**（`用环境自己的地址` / `走网关` / `直连服务` / `走边车 Sidecar`），选中入口下方直接内嵌地址输入框，**填完失焦自动写入当前环境对应变量**，再也不需要先点「补齐路由变量骨架」；③ `差异覆盖（可选，只改几台机器的变量）` **默认单选**（挑一个节点差异就盖一个，再点另一个自动替换，高级用户可勾「多选」保留多层有序叠加能力），每条差异直接显示 `baseUrl → http://…` 改动摘要。底部常驻 `实际 baseUrl` 与一键「恢复环境默认」。
  - **合并环境两个弹窗为一个「环境与运行配置」（`EnvStackModal`，原 `EnvModal.svelte` 已移除）**：分 `当前生效一览（切换与对比）` 和 `编辑环境与变量` 两页（`app.modal = "env"` 打开编辑页，`"envStack"` 打开一览页）。一览页顶部是可视化生效公式条 `[环境 SIT] + [差异 SIT-08] = 实际 baseUrl http://…`，中部两栏为「环境 + 请求入口」与「差异覆盖」（内嵌改变量、克隆、批量生成 SIT），底部升级为**最终变量对照表**：标明每个变量来自哪里、相比环境原值是否有改动（原值删除线对比 + `只看被改动的` 开关）。编辑页清晰区分「环境（完整配置）」与「差异覆盖（只写改动的项）」，支持一键设为当前环境/应用差异，并把误置在环境弹窗里的「删除当前项目」按钮移除（防误删）。
  - **用例 Tab 普通保存直接存、另存为/首次弹窗（对齐 Apifox 原生）**：store 新增 `saveCaseTabDirect(tabKey)`——已落库用例点「保存」或 `Ctrl+S` 直接写入当前用例不弹命名框；URL 行新增 `另存为` 按钮与标题旁重命名按钮打开命名弹窗（重命名当前 / 另存为新用例）；未落库的新用例首次保存仍先弹命名框。参数组批量运行、断言保存并运行复用统一入口。
  - **数据模型 `$ref` 引用绑定与自动级联同步（替代纯快照导入）**：接口设计 Body 结构的下拉由「从数据模型导入」升级为 `引用数据模型（联动更新）`；参考响应同样支持绑定引用。绑定在 Schema 根写入标准扩展标记 `x-pulse-model-ref`（模型 id）并生成 `$ref` URI `#/components/schemas/<模型名>`（JSON Pointer 转义，模型重命名后自动更新且 id 绑定不断链），字段树进入**只读保护**（`.ste.ro` 防单边手改失步），顶部引用条提供 `编辑模型` / `立即同步` / `转为本地快照`（解除引用保留字段）。后端在 `docs_c::save_data_model` 内对所有绑定该模型的 `interfaces.design_params.body_schema` 与 `response_examples.schema_json`（及示例报文）执行**级联同步**：模型新增字段会自动补齐进接口运行 Body（只补缺失字段示例值，**不覆盖用户已填的报文值**），本地额外补充且模型未填的字段说明予以保留。`ModelTabEditor` 新增 `$ref` 复制芯片与「引用与自动同步」面板（列出引用它的接口 Body 与参考响应数量，点击条目直接跳回对应接口设计区块）；**删除模型自动把所有引用方解除标记转为本地快照**，不留悬空引用。
  - **「IP 即环境 + 一张端口表」组合模式（`EnvStack.hostCompose` 等扩展字段，存 `settings` 表零数据库迁移，默认关闭不影响旧行为）**：按用户提出的极简模型落地——「增加一个 IP 就表示它是 SIT/UAT；统一声明网关、边车、服务A、服务B 的端口；用关键词、IP、端口做多条件匹配」。开启后**每个请求按自身 URL 与接口/目录上下文现场计算 `baseUrl`**：`走网关` = `当前环境IP:网关端口`；`直连服务` = `当前环境IP:该接口命中的业务服务端口`；`走边车` = 边车地址（只填纯数字端口如 `15001` 时自动用当前环境 IP，也可写 `127.0.0.1:15001` 或 `{{host}}:15001`）。
    - **加 IP 就是建环境**：顶栏「+ 新建环境」直接填 IP（可附名称如 SIT，不填则用 IP 作名）即创建含 `host` 变量的 IP 环境并自动开启组合模式，环境列表每行右侧直接显示对应 IP。IP 来源优先取 `host` 变量，没写则自动取原 `baseUrl` 的主机部分。
    - **多关键词 + IP + 原端口匹配（`ServicePortRule`：`matchText` 多关键词、`ipFilter` 限定 IP、`port` 端口、`label` 服务名）**：关键词支持逗号/顿号/空格分隔多个（在接口 URL、接口名、目录名中命中任一即可，多个命中取更长者）；填了 `ipFilter` 时须当前 IP 也包含该关键字（「关键词 + IP」AND 关系，且带 IP 限定的规则比普通关键词规则更优先）；关键词没中时按**接口 URL 原有显式端口**识别对应端口的服务（支持空关键词纯端口规则）；都没中走 `defaultDirectPort` 兜底。空端口草稿行保留可编辑（后端不再过滤，匹配自动跳过），`setEnvStack` 加单调序号防并发保存乱序回包覆盖。
    - **写死的完整 URL 也整体换 origin**：组合模式下注入内部标记 `__pulseChannelBase`，`http::resolve_url_with_vars` 会把所有相对路径与 `http(s)://IP:端口/路径` 完整 URL 的协议+主机+端口统一换成通道组合地址并保留路径与 Query（相对/`{{baseUrl}}` 与写死全 URL 都能一键切网关/直连/边车）。接入调试发送、带脚本请求、批量集合运行、`runner.rs` 测试运行与 `resolve_request_url` 全链路，前端 `channelCompose.ts` + `routeVars` + 真实地址预览同步显示实际端口。
    - **配置入口**：顶栏可开关组合模式、改网关端口/边车地址并查看服务端口摘要；完整端口表（网关端口、边车端口或地址、兜底端口、服务名 + 多关键词 + 可选限定 IP + 直连端口四列表格、一键示例填充「网关8912 / 边车15001 / 服务A(order,订单)8912 / 服务B(stock,库存)8918」与三通道实时预览）在「环境与运行配置 → 当前生效一览」顶部卡片。验证截图 `docs/ui-refine/49`–`51`。
  - **验收截图**：`docs/ui-refine/38`–`44`（第 10 步基础 4 组），以及 `45-host-compose-rules-live.png`（IP+端口规则表与三通道实时预览）、`46-gateway-order-send.png`（网关模式下真实请求命中网关端口 200）、`47-direct-order-vs-stock-ports.png`（同一「直连服务」模式下订单A 自动走自身端口且响应来自订单服务）、`48-uat-stock-keep-port.png`（切到 UAT 后 IP 变 UAT、库存端口不变）。


- **请求面板**：Method、URL（一键清空 + 历史 URL 联想下拉）、Params（含 Path 参数表，与 URL 查询串双向同步）、Headers（预设 Header 下拉、KV 描述列、批量编辑）、Body（无 / form-data / urlencoded / raw / binary / GraphQL）、Auth 全量（见下）。
- **请求设置与辅助（Phase A）**：每请求三态覆盖（跟随全局 / 开启 / 关闭；超时 0 = 不限）与全局请求设置（超时、跟随重定向、SSL 校验）——全局项存 SQLite `settings` 表（命令 `get_settings` / `save_settings`），Rust 侧按配置缓存并重建 reqwest 客户端；超时返回中文「请求超时」（`PulseError::Timeout`）；「复制 cURL」（Rust `build_curl`，解析环境变量并带 `-L` / `--max-time`）与「复制完整 URL」；变量 chips 展示 URL / Body 中 `{{变量}}` 的已定义 / 未定义状态；CodeMirror 编辑器支持 `Ctrl+F` 搜索面板（`@codemirror/search`）、全屏（Esc 退出）、`Ctrl+Space` 关键字补全与 `{{` 变量补全（`@codemirror/autocomplete`，内置 `{{$randomInt}}` 等动态变量 + 环境变量，`}}` 自动补齐）、多光标；未解析变量在发送前给出 warn-bar。
- **Body 全格式、Cookies 与请求辅助（M2 W4）**：Body 六类——`none`、`form-data`（文本字段 + 文件字段多选，同 key 多文件多 part；手写 RFC 7578 multipart）、`urlencoded`、`raw`（JSON / XML / HTML / Plain / JavaScript 子格式，Rust 侧按子格式补齐默认 Content-Type）、`binary`（单文件，Rust 读取原始字节并按扩展名推断类型）、`graphql`（Query + Variables JSON，非法变量给出中文错误）；XML 提供一键格式化按钮。Cookies：响应 `Set-Cookie` 自动入库（按项目 + 域 + 路径，`Max-Age=0` / 过期删除），请求与集合运行自动携带（域名 / 路径 / Secure / 过期匹配，同名取更具体路径，手动 Cookie 头保留并追加）；顶栏 Cookie 按钮带数量角标，弹窗支持域筛选、添加、删除该域全部、启用/禁用、过期时间与 HttpOnly/Secure 编辑。Path 参数识别 `{param}` / `:param`（忽略 `{{变量}}`），输入值 URL 编码写回 URL 且跨页签保留表格。接口旧 `json` / `text` Body 自动归一为 `raw` + 子格式。
- **Auth 全量与请求预处理（M2 W3）**：None / Bearer / Basic / API Key（Header 或 Query）/ Digest（401 挑战自动按 MD5 / SHA-256 + `qop=auth` 摘要并重试一次）/ HMAC 模板签名（SHA-256 · SHA-1 · SHA-512 · MD5，hex 或 base64，模板支持 `{{method}}` `{{url}}` `{{path}}` `{{query}}` `{{host}}` `{{body}}` `{{timestamp}}` `{{timestampMs}}` `{{date}}` 与环境变量，请求头值模板支持 `{signature}` `{timestamp}` `{algorithm}`）/ OAuth 2.0（`client_credentials`、`authorization_code + PKCE` 本地回环回调并打开系统浏览器、`refresh_token`；access token 按环境缓存在内存、过期自动刷新，可选回写环境变量，支持「清除令牌缓存」）。所有 Auth 字段支持 `{{变量}}` 替换，未解析变量在响应区提示。
- **响应面板（Phase A+B）**：状态码、TTFB、总耗时、大小、HTTP 版本、请求大小指标（请求体 / 请求头 / 响应头 / 响应体 / 压缩前大小）；六个页签——Body（JSON 树：虚拟列表 + 按需向 Rust 请求子节点，节点支持复制值 / 复制路径如 `$.data.items[0].id` / 展开全部（≤800 节点）/ 定位展开；XML / HTML 格式化高亮）、预览（图片直接展示、HTML 沙箱 iframe 禁用脚本、SVG / PDF / 二进制 / 文本提示与另存为入口）、原始（超大响应分块加载、文本搜索 `<mark>` 高亮并计数）、响应头、Cookies（本次 `Set-Cookie` 及入库 / 会话 / 已过期状态）、实际请求（实际 URL、请求头与 Body）；JSON 搜索通过 Rust `search_json_doc` 返回命中路径下拉（最多 200 条），点击命中逐级展开祖先节点并定位高亮；复制响应体与「保存响应体」到文件（原生保存对话框，Rust 写入并记录 blob）；请求中可随时取消。
- **Rust 侧重活**：请求发送与计时、`{{变量}}` 替换（含内置 `{{$timestamp}}` / `{{$uuid}}` / `{{$randomInt}}`）、`simd-json` 解析并展平为节点表（上限 60,000 节点 / 96 层）、JSON 格式化（Rust 端）、`search_json_doc` 路径搜索、`build_curl` 生成 cURL、按六类 Body 组装请求体（multipart / urlencoded / GraphQL / binary）、Cookie 候选匹配与 Set-Cookie 回写。
- **大响应体落盘**：超过 256 KB 的响应体写入 `blobs/<uuid>.bin`，数据库只存索引，前端默认只拿 256 KB 预览；`blob_base64` 命令按需读取用于图片预览 / 另存。
- **环境变量**：环境增删改、变量表；按环境选择后随请求下发并持久化选择。
- **请求历史**：SQLite 记录（保留最近 2,000 条），虚拟列表展示；支持关键字 / 方法 / 状态筛选（客户端筛选 + `VirtualList`）；点击可将历史请求恢复为快捷请求标签；每条历史可一键重发、复制 cURL、另存为接口、删除；可单删 / 清空。
- **接口文档与设计（Phase B 骨架 + Phase C 扩展）**：每接口提供「运行 / 文档 / 设计」页签；文档页签用自研安全 Markdown 渲染（原始 HTML 转义，支持标题 / 列表 / 代码块 / 引用 / 粗体 / 链接 / 表格），展示并编辑描述、状态（中文标签）、tags（去重）、责任人，以及请求参数 / Body / 响应说明与 `{{变量}}` 的只读整理；设计页签编辑接口元数据（状态 / tags / 负责人等）；数据库 schema v3 为 `interfaces` 新增 `req_timeout_ms` / `req_follow_redirects` / `req_ssl_verify` / `status` / `tags` / `owner` 六列并新增 `settings` 表，旧字段规范化为签名比较避免初始 dirty 误报。Phase C 在文档页签新增接口**响应示例**（名称 / 状态码 / Content-Type / Body 增删改，按接口隔离并随接口级联删除）、项目级**数据模型**（JSON Schema 名称 / 说明 / 内容 CRUD）与**公共响应**（名称 / 状态码 / Content-Type / Body CRUD）。
- **变量与公共参数（Phase C）**：顶栏「变量与公共参数」弹层分全局变量 / 目录变量 / 临时变量 / 公共参数四个页签。变量统一存 `variables` 表（`scope=global|folder`），优先级为临时 > 目录（就近目录）> 环境 > 全局 > 内置动态变量；变量值支持嵌套 `{{other}}` 递归展开（最大 10 层，循环引用检测并给出中文提示）；临时变量仅保留在会话内存并在每次请求最高优先级参与替换；内置动态变量包括 `$timestamp`、`$timestampMs`、`$uuid`、`$randomInt`、`$date`、`$isoDate`、`$randomString`、`$randomFloat`、`$randomBool`、`$randomColor`。项目级公共 Query / Header / Cookie 参数存 `project_common_params` 表，发送时自动附加，同名 Header / Query 以请求自身为准，公共 Cookie 合并到 Cookie 头。请求面板变量 chips 同时识别环境 / 全局 / 目录（祖先链）/ 临时变量；`run_request`、`build_curl`、批量运行与测试计划均接入统一变量解析。
- **设置中心（Phase C）**：`SettingsModal` 三页签——请求（默认超时 0–600000、跟随重定向、SSL 校验）、网络与代理（代理模式 `system / none / custom` HTTP/HTTPS 代理、代理地址与绕过列表、连接超时、自定义 CA（PEM）、PKCS#12 客户端证书与密码）、数据与备份（启动自动备份、历史保留条数 50–100000、数据库 / Blob / 数据目录信息、立即备份数据库到文件）。网络设置以 `ext.*` 键持久化到 `settings` 表，HTTP 客户端按配置缓存并重建（最多 16 个）；启动时若开启自动备份则生成 `pulse.db.auto.bak`，历史写入后按保留条数裁剪。
- **导入 / 导出（Phase C）**：顶栏「导入 / 导出」弹层含导入 / 导出 / .pulse 项目包三个页签。导入支持 cURL（粘贴命令解析后直接打开为快捷请求，支持方法 / URL / 查询参数 / Header / 各类 Body / Basic 头 / 多行与常见 shell 引号）、Postman Collection v2.1、OpenAPI 2.0 / 3.0（含 Swagger）、Apifox、YApi JSON，冲突策略「跳过 / 覆盖 / 新建副本」（匹配键方法 + 路径，目录按父级 + 名称复用），OpenAPI 2xx 响应自动生成响应示例、servers 写入全局变量 `baseUrl`。导出支持 OpenAPI 3.0.3、Postman Collection v2.1、Markdown 文档与 HTML 静态单文件（内联样式、内容转义、无外部资源），经原生保存对话框写出；`.pulse` 项目包 v2 支持导出 / 导入。
- **测试中心（Phase D 基础三页签，现扩展为 7 页签见上）**：用例 / 测试计划 / 报告三个基础页签。用例按接口管理（名称、分组、备注、启用、请求覆盖），断言引擎支持状态码 / 状态码范围 / 响应头 / JSON 路径（`$.a.b[0]`、`['k']`、`[*]`）/ 耗时 / 文本 / 正则，比较方式含等于、不等于、大小比较与属于集合；变量提取支持 JSON 路径 / 正则 / 响应头 / 状态码，写入环境 / 全局 / 临时变量并回写，按用例顺序传递。测试计划可选择接口（可同时运行接口下的用例）、并发 1–16、循环 1–100、请求间隔 0–60000 ms、失败即停，实时进度事件 `pulse://run-progress`；报告入库 `runs` / `run_items`，支持列表 / 详情（每条请求摘要、断言明细、提取结果）/ 删除 / 导出 JSON。
- **前后置脚本（Phase D）**：接口「脚本」页签保存前置 / 后置脚本至 `interface_scripts` 表，在请求发送前 / 响应返回后经本机 Node.js `vm` 沙箱执行（优先 `PULSE_NODE_PATH`，否则 PATH 中的 `node`；单次 8 秒超时；缺失 Node.js 时给出中文错误）。提供 `pm.variables / pm.environment / pm.globals / pm.request / pm.response` 与 `console.log` 日志（≤200 条），前置脚本可写临时变量参与本次请求模板替换，前后置脚本均可写回环境 / 全局变量，脚本抛错会使本次请求失败；测试计划执行同样运行脚本。
- **本地 Mock 服务（Phase D）**：顶栏「本地 Mock 服务」弹层可配置监听端口（默认 3000），启动 / 停止仅监听 `127.0.0.1` 的 Rust 原生 HTTP/1.1 Mock 服务。规则支持名称、匹配方法（含 ANY）、路径精确 / 末尾 `*` / glob 通配、期望查询串（顺序无关、支持 URL 解码）与期望请求头（全部匹配）、响应状态码、延迟 0–60000 ms、自定义响应头与响应体模板（`{{request.method}}` / `{{request.path}}` / `{{request.query.<key>}}` 与内置动态变量）。未命中返回 404 JSON `{matched:false,message}`；响应带 CORS、Content-Length 与 `Connection: close`；规则修改自动同步运行中服务；请求日志（时间 / 方法 / 路径 / 状态 / 命中规则 / 耗时，最多 200 条）每 1.5 秒自动刷新并同步已处理请求数。
- **批量运行**：按当前环境并发（最多 4 个）运行项目内全部已保存接口，实时进度条 + 结果表。
- **`.pulse` 项目包**：导出 / 导入（JSON 单文件，含接口、环境），导入时重新生成 ID。
- **精密工作台 UI**：深 / 亮双主题 + 5 套主题色 / 3 档字号变量；实心中性色阶面板、细发线分隔、小圆角（3–8px）、纯色主按钮与纯文字状态/方法标签；无背景光斑与毛玻璃模糊开销；动画遵循 `prefers-reduced-motion`。

## 目录结构

```
src/                        Svelte 5 前端
  App.svelte                布局：顶栏 / 侧栏 / 标签栏 / 请求+响应 / 右侧面板 / 状态栏，三布局与拖拽分隔条
  app.css                   深 / 亮主题令牌、主题色与字号变量、工作台基础样式
  lib/
    types.ts                与 Rust `models.rs` 对齐的 camelCase 类型（含 ApiSpec / AppSettings / JsonSearchHit 等）
    api.ts                  Tauri invoke 封装（含 getSettings / saveSettings / buildCurl / saveResponseBody 等）
    format.ts               字节/耗时/时间格式化、URL 查询串同步、XML 格式化与高亮、接口状态标签、剪贴板降级
    markdown.ts             自研安全 Markdown 只读渲染（HTML 转义）
    tooltip.ts              全局悬浮提示（事件委托，自动把 title 升级为统一样式的提示）
    schemaExample.ts        由 JSON Schema 生成示例 JSON（用于「从数据模型生成」响应示例）
    pathParams.ts           Path 占位符（{param} / :param）识别、跳过 {{变量}}、URL 编码回写
    csv.ts                  RFC 4180 CSV 解析与序列化（测试数据集导入 / 导出）
    tree.ts                 侧栏目录树行模型：展开/折叠、搜索过滤、移动目标
    store.svelte.ts         全局状态（多标签、当前草稿/已保存、外观、布局、请求设置、项目、目录树、环境、历史、Cookies、发送/取消、导入导出、命令面板）
    components/             TabBar / TopBar / Sidebar / RequestPanel / ResponsePanel / ResponsePreview /
                            JsonTree / RawView / RightPanel / VirtualList / KVEditor / CodeEditor /
                            BodyFieldsEditor / PathParamsEditor / AppearanceMenu / SettingsModal /
                            SaveAsModal / ConfirmModal / InterfaceDoc / InterfaceDesign /
                            CookiesModal / RunModal / ContextMenu / CommandPalette /
                            Highlight / ProjectSettingsModal / NamePromptModal / FolderDeleteModal /
                            VariablesModal / ImportExportModal / TestCenterModal / TestCaseEditor /
                            TestPlanPanel / TestReportsPanel / MockModal / MockRuleEditor /
                            AssertionList / ScriptPanel / Select / ModuleRail / OverviewPage / ModelsPage / CodeModal /
                            ScenarioPanel / DatasetPanel / SchedulePanel / ScriptLibraryPanel / EnvStackModal /
                            SelfTestPage / ToolsPage ...
  lib/jsonFix.ts              容错 JSON 解析器与混杂文本片段提取（纯 TS）
  lib/schemaTree.ts           JSON Schema 字段树增删改/反推纯函数（纯 TS）
  lib/selftestReview.ts       自测评审统计、变更覆盖度、PR Markdown 与预期/场景生成纯函数（纯 TS）
                            SchemaTreeEditor 组件位于 components/SchemaTreeEditor.svelte
  lib/modelRef.ts             数据模型引用绑定（x-pulse-model-ref）读写、本地说明保留合并与 $ref URI 生成（纯 TS）
  lib/channelCompose.ts       IP+端口分离组合路由纯函数（网关/按服务规则直连/边车 URL 计算）
  lib/prefixSearch.ts         前缀 URL 候选生成与空格/逗号多关键词 AND 搜索纯函数（纯 TS）
  lib/xmlTools.ts             XML 格式化 / 压缩 / XML↔JSON / 转义工具
  lib/mybatis.ts              MyBatis 日志参数切分与可执行 SQL 生成（纯 TS）
src-tauri/src/              Rust 后端
  lib.rs                    Tauri 启动、插件、112 个命令注册、无界面 CLI 分流与定时调度器挂载
  state.rs                  AppState（DB、按网络设置缓存的 HTTP Client、取消表、JSON 文档缓存、blob 目录）
  db.rs                     SQLite 建表、v0→v8 顺序迁移与 CRUD（接口 / 环境 / 历史 / Cookies / settings 等，含单元测试）
  http.rs                   请求构建（六类 Body / Auth 注入 / 重定向 / TLS）、cURL 生成、执行与计时（含本地 TCP 集成测试）
  vars.rs                   变量 CRUD、多级合并（全局/主环境/叠加层/路由/目录/临时）与嵌套展开、环境组合与路由持久化与来源预览、动态变量、公共参数合并（含单元测试）
  netclient.rs              Phase C 扩展网络设置（代理 / CA / 客户端证书 / 超时）、客户端构建、数据库备份与数据信息（含单元测试）
  docs_c.rs                 Phase C 响应示例、数据模型、公共响应 CRUD（含单元测试）
  schema_check.rs           响应 Schema 校验（JSON Schema 常用子集，含单元测试）
  codegen.rs                由已构建请求生成 cURL / fetch / axios / Python 代码（含单元测试）
  selftest.rs               自测报告与场景/步骤 CRUD、截图文件存取与内嵌截图单文件 HTML 导出（含单元测试）
  timing.rs                 连接预探测：DNS / TCP / TLS 分阶段耗时（含单元测试）
  importexport.rs           Phase C cURL 解析、Postman / OpenAPI / Apifox / YApi 导入与 OpenAPI / Postman / Markdown / HTML 导出（含单元测试）
  commands_c.rs / commands_d.rs  Phase C / Phase D 命令层
  cases.rs                  用例 CRUD、分类与多标签、断言引擎（含 Cookie/契约 Schema/集合）、变量提取与同步合并引擎（含单元测试）
  runner.rs                 Phase D 用例 / 测试计划执行与报告存取、进度事件、JSON 导出（含单元测试）
  script.rs                 Phase D 前后置脚本存储与 Node.js vm 沙箱执行（含单元测试）
  mock.rs                   Phase D 本地 Mock 规则、HTTP/1.1 服务、模板渲染与请求日志（含单元测试与 TCP 端到端测试）
  cookies.rs                Set-Cookie 解析、Cookie 头匹配（域/路径/Secure/过期）、Content-Type 猜测（含单元测试）
  auth.rs                   OAuth 2.0 令牌获取、内存缓存、PKCE 授权码本地回环回调（含单元测试）
  search.rs                 接口全局搜索内存索引与命中片段（含单元测试）
  package.rs                .pulse 项目包 v1/v2 导出导入与目录 id 重映射
  json_engine.rs            simd-json 解析 -> 连续子节点表、格式化、路径搜索（含单元测试）
  commands.rs               #[tauri::command] 命令层与发送流水线（接入变量 / 公共参数 / 网络设置 / 脚本）
  testing.rs / commands_e.rs 第 4 步模型与存储（场景 / 数据集 / 定时 / 公共脚本）及命令层（含单测）
  scheduler.rs              本地定时调度循环（每 15 秒扫描到期任务并执行场景，推送完成事件）
  cli.rs                    无界面 CLI（`pulse.exe run --scenario ...`，JUnit / JSON 输出与退出码）
  models.rs / error.rs      数据模型与统一错误（`PulseError::Timeout` 超时中文提示）
scripts/gen-icon.mjs        应用图标生成脚本
scripts/inspect-db.cjs      只读检查本地数据库结构、迁移版本与内容
docs/phase-a-b/             Phase A+B 真实 UI 验收截图（干净示例库状态）
docs/phase-c-d/             Phase C+D 真实 UI 验收截图（变量 / 设置 / 导入导出 / 文档 / 测试中心 / 脚本 / Mock）
docs/ui-polish/             早期界面精修截图存档（旧版视觉）
docs/ui-refine/             工作台与实战功能真实截图（01–05 工作台；06–10 脚本模板/Header提示/环境叠加/参数变体/编辑器；11–13 前置URL预览与只读环境标签；14 自测报告卡片、15–16 工具箱、17–18 自测表格视图/导入；19–23 只读前置前缀、左树用例层级与接口设计字段结构；24–31 第 8 步分组多标签用例列表、同步弹层、契约断言、双栏响应 Dock、参数组表格与左树跳转；32–37 第 9 步用例主 Tab 与命名弹窗、多用例 Tab 并行、可视化数据模型编辑器；38–44 第 10 步统一环境切换器、环境配置两页合并弹窗、用例直接保存与模型 $ref 引用级联同步；45–51 IP+端口组合与多关键词路由；52–55 前缀 URL 搜索；56–58 极简环境下拉与单页配置；59–61 自测报告评审看板、生成场景弹窗与 HTTP200 断言失败证据）
apifox-flow/                 Apifox Web 版第 9 步实机调研参考截图（模型字段树、Mock 规则下拉、新建接口、保存接口弹窗、保存为用例弹窗、用例主 Tab 与响应区）
```

## 尚未包含（后续迭代）

- 历史表服务端过滤分页与时间范围筛选、收藏夹、万级历史验证
- 语言切换（中英）/ 数据目录自定义迁移与从备份恢复 / 每日定时备份与保留 N 份 / SOCKS5 代理与代理认证 / 各类请求默认项（自动编码 URL、无缓存头、HTTP 版本偏好、BigInt 兼容等）
- 文档与鉴权剩余项：JWT 鉴权、目录级 Auth 继承、公共响应引用复用、数据模型跨接口引用、接口变更记录、文档单独导出
- 导入导出剩余项：Insomnia / JMeter / JSON Schema / Proto 导入、流式进度与前端进度条、选择性导出（单接口 / 单目录）、PDF / Word / OpenAPI 3.1；OpenAPI 导出暂未展开请求 Header 与多响应示例
- 测试与 Mock 剩余项：场景循环 / ForEach / 条件分支控制器与拖拽步骤排序、场景步骤内精确绑定指定变体 ID（当前变体在测试计划、批量运行与用例页展开，场景步骤仍执行用例基础覆盖）、定时任务失败通知与并发策略、脱离本机 Node.js 的内置 JS 运行时（当前沙箱依赖本机 Node.js，已内置 crypto / Buffer 加解密）、Mock HTTPS / WebSocket / 有状态场景 / Faker 智能 Mock 扩展 / 规则导入导出
- 高级协议（WebSocket / SSE / Socket.IO / gRPC / Dubbo 等）、压测、数据库直连、代码生成、收藏夹、项目文件加密
- 与 Apifox 2.8.59 的完整差距与优先级见 [docs/APIFOX_GAP.md](./docs/APIFOX_GAP.md)

</details>

---

## 从源码构建

开发环境需要：Rust（rustup）、Node.js 20+、pnpm；Windows 下需 MSVC 生成工具（Visual Studio Build Tools）与 WebView2（Win10/11 一般已自带）。

```bash
pnpm install                 # 安装前端依赖
pnpm tauri dev               # 开发模式（Vite + Tauri 热更新）
pnpm tauri build             # 发布构建（NSIS 安装包）
pnpm tauri build --debug --no-bundle   # 仅生成调试可执行文件
pnpm check                   # svelte-check 类型检查
cargo test --manifest-path src-tauri/Cargo.toml --lib --offline   # Rust 核心单元测试
```

调试可执行文件位于 `src-tauri/target/debug/pulse.exe`。仅在 debug 构建下，可设置环境变量 `PULSE_CDP_PORT`（如 `PULSE_CDP_PORT=9223`）开启 WebView2 远程调试端口（`http://127.0.0.1:9223/json`），便于 UI 自动化截图与 DevTools 联调；普通启动不受影响。

无界面运行测试场景（CI 集成，退出码 `0` 通过 / `1` 失败 / `2` 执行错误）：

```bash
src-tauri/target/debug/pulse.exe run --scenario <场景ID> --env <环境ID> \
  --dataset <数据集ID> --junit report.xml --json report.json
# 不传 --data-dir 时默认读取 %APPDATA%\dev.pulse.client
```

## 本地数据

运行时数据全部保存在本机应用数据目录（Windows 下为 `%APPDATA%\dev.pulse.client\`）：

- `pulse.db`：SQLite（当前 schema v10，共 23 张表：projects / folders / interfaces / environments / history / cookies / settings、Phase C/D 的 variables / project_common_params / data_models / common_responses / response_examples / interface_scripts / cases / runs / run_items / mock_rules，以及第 4 步的 test_datasets / scenarios / schedules / common_scripts；第 5 步以 ALTER TABLE 为 environments 增加 kind、为 cases 增加 channel / variants 列，环境组合与路由状态存 settings 表；第 6 步新增 selftest_reports 与 selftest_items 两张自测报告表，截图存于数据目录 `selftest-images/`；第 7 步为 interfaces 增加 design_params 列、为 response_examples 增加 schema_json 列；第 8 步为 cases 增加 category 与 tags 列；第 10 步为 selftest_reports 增加 meta_json 列）；升级前自动生成 `pulse.db.bak`
- `pulse.db.auto.bak`：开启「自动备份」时每次启动生成的数据库快照（可在「设置中心 → 数据与备份」手动另行备份）
- `blobs/`：超大响应体文件

无任何遥测、联网上报或云端同步；只有你在界面里主动发送的请求会访问目标地址。

## 快捷键

| 快捷键 | 作用 |
| --- | --- |
| `Ctrl + Enter` | 发送当前请求 |
| `Ctrl + S` | 保存当前接口 |
| `Ctrl + K` | 全局搜索（命令面板） |
| `Ctrl + Tab` | 切换下一个标签 |
| `Ctrl + F` | 代码编辑器内搜索（CodeMirror 搜索面板） |
| `Ctrl + Space` | 代码编辑器内关键字 / 变量补全 |
| `Esc` | 关闭弹层 / 退出编辑器全屏 / 关闭搜索 |

## License

本项目基于 [MIT License](LICENSE) 开源。

# Pulse 1.0 路线图与按周里程碑

- 基线：v0.1.0 MVP（2026-12-28）。Rust 单测 10/10 通过，`pnpm check` 0 error 0 warning，调试构建 `pulse.exe` 在本机后台桌面完成 GUI 冒烟（发送 / 批量运行 / 环境 / 历史持久化）。
- 输入：Apifox 对标功能清单（P0 / P1 / P2）。清单中云端协作、团队同步、在线分享、在线 Mock、在线压测、AI 与第三方平台集成等与「纯本地离线」定位冲突，**明确不做**。
- **1.0 范围**：清单 **P0 全部**（一、二、五、八、九、十二、十三）+ 将 P1「四、测试用例与自动化执行」提前纳入 1.0（MVP 已有批量运行，用例 / 断言 / 变量提取是调试闭环的自然延伸）。
- **1.1+ 范围**：其余 P1（三、接口文档化；六、前后置脚本；七、本地 Mock 服务）与全部 P2（协议、压测、扩展能力）。
- 估算假设：1 名全职开发、每周 5 个工作日、不含休假；合计 **12 周（W1–W12）**。每个里程碑结束都可运行、可演示，沿用 MVP 的验证流程（`pnpm check` → `cargo test` → `pnpm tauri build --debug --no-bundle` → GUI 冒烟）。
- **2026-12-28 对标审计**：对本机安装的 Apifox 2.8.59（11,076 条中文词条）做了功能与页面对标，完整评分、逐项对比与分阶段路线见 [docs/APIFOX_GAP.md](./docs/APIFOX_GAP.md)。结论：单接口调试核心约 80%–85%，响应/历史/工作区约 35%–55%，测试/文档/数据模型/Mock/导入导出/设置约 0%–15%。本轮起把多标签工作区、快捷请求、分屏布局与主题设置提前到 W5–W7，并增补请求设置、响应保存/搜索等条目；云协作/团队/在线分享/云 Mock 等继续明确不做。
- **Phase A+B 已完成（2026-12-28）**：对标审计后的第一阶段（Phase A 快速止血 + Phase B 页面框架）已全部落地并完成真实 UI 验收（WebView2 CDP + 本地 mock）。包括：多标签工作区（接口/快捷请求、持久化恢复、关闭确认、Ctrl+Tab、右键关闭其他/关闭右侧）、快捷请求与另存为接口、三布局（rows/cols/none）拖拽分隔条持久化、复制 cURL/完整 URL、每请求三态覆盖 + 全局请求设置（超时/跟随重定向/SSL 校验，SQLite `settings` 表 + 客户端缓存重建）、亮/暗主题 + 5 主题色 + 3 字号（`html[data-theme/accent/font]` + CSS 变量、localStorage）、响应六页签（Body/预览/原始/响应头/Cookies/实际请求）、Preview（图片/HTML 沙箱 iframe/PDF/二进制/SVG）、响应复制与保存响应体、请求与响应大小明细、JSON 搜索命中下拉点击定位高亮、Raw 文本搜索高亮、JSON 节点复制值/路径/展开定位、XML 格式化高亮、KV 描述与批量编辑、CodeMirror 搜索/全屏/变量补全（含 `{{$randomInt}}` 等动态变量与 `}}` 自动补齐）、历史筛选（关键字/方法/状态）+ 重发/复制 cURL/另存为接口/删除、接口「文档/设计」页签（自研安全 Markdown 只读渲染、状态/tags/owner 元数据持久化）。验证：`cargo test --lib --offline` 68 passed / 0 failed，`pnpm check` 0 error 0 warning，`pnpm build` 与 `pnpm tauri build --debug --no-bundle` 成功；真实 UI 截图见 [docs/phase-a-b/](./docs/phase-a-b/)。未做部分保留在 W5/W6/W7b 未勾选条目中（耗时拆解 D1、历史服务端分页与时间范围/收藏夹/万级验证、代理/CA/语言/备份等设置）。
- **Phase C+D 已完成（2026-12-28）**：变量/设置/文档/导入导出与测试/脚本/本地 Mock 并行落地，数据库升至 **schema v4**（新增 `variables`、`project_common_params`、`data_models`、`common_responses`、`response_examples`、`interface_scripts`、`cases`、`runs`、`run_items`、`mock_rules`）。Phase C：全局/目录/临时四级变量与嵌套展开（深度 10 + 环检测）、动态变量扩充、项目级公共 Query/Header/Cookie 参数；设置中心（请求 / 网络与代理 / 数据与备份：HTTP/HTTPS 代理、超时、PEM CA、PKCS#12 客户端证书、历史保留条数、启动自动备份、手动备份与数据信息）；接口文档新增响应示例、项目级数据模型 JSON Schema、公共响应 CRUD；cURL 导入为快捷请求及 Postman / OpenAPI 2.0·3.0 / Apifox / YApi 导入（跳过 / 覆盖 / 新建副本）与 OpenAPI 3.0.3 / Postman v2.1 / Markdown / HTML 导出。Phase D：用例管理、断言引擎（状态码 / 范围 / 响应头 / JSON 路径 / 耗时 / 文本 / 正则）、变量提取（写入环境 / 全局 / 临时并回写）、测试计划（接口 + 用例、并发 1–16、循环、间隔、失败即停、`pulse://run-progress` 进度）与测试报告（列表 / 详情 / 导出 JSON / 删除）；接口前后置脚本（Node.js `vm` 沙箱，8 秒超时，`PULSE_NODE_PATH` 可覆盖；支持 `pm.variables/environment/globals/request/response`）；本地 Mock 服务（仅 `127.0.0.1`，规则 CRUD、路径 / 查询串 / 请求头匹配、延迟、模板变量、请求日志）。验证：`cargo test --lib --offline` **130 passed / 0 failed**，`cargo check --tests` 无告警，`pnpm check` 0 error 0 warning，`pnpm build` 与 `pnpm tauri build --debug --no-bundle` 通过；WebView2 CDP + 本地 Node 回显服务完成真实 UI 验收（变量层级与公共参数、cURL/OpenAPI 导入、四格式导出、文档 CRUD、用例运行、8 项测试计划、报告导出、前后置脚本写回、Mock 命中/延迟/404/日志/停止、数据库备份），截图见 [docs/phase-c-d/](./docs/phase-c-d/)。未做与限制见 W7–W10 未勾选项及 README「尚未包含」。

## 0. 里程碑总览

| 里程碑 | 周次 | 对应清单 | 核心交付 | 退出标准（可演示） |
| --- | --- | --- | --- | --- |
| M1 导航地基与项目管理 | W1–W2 | 一、十二(项目) | 迁移机制、目录树（无限层级）、拖拽排序、右键菜单、项目编辑、全局搜索（Ctrl+K 雏形） | 千级接口下树滚动 / 搜索流畅；旧库升级不丢数据；重启后拖拽顺序保留 |
| M2 请求编辑补齐 | W3–W4 | 二 2.1–2.3 | Auth 全量（API Key / Digest / OAuth 2.0 / HMAC）、Body 全格式（form-data 多文件 / urlencoded / raw 子格式 / binary / GraphQL）、Cookie 面板、Path 参数、预设 Header、语法高亮 | 8 种 Body 与全部 Auth 类型对本地测试服务实测通过 |
| M3 响应与历史 | W5–W6 | 二 2.4、八 | 耗时拆解、Preview（图片 / 二进制保存）、响应 Cookies、响应搜索、JSON 节点路径复制；历史筛选分页、重发、复制 cURL、另存为接口；收藏夹 | 10 MB JSON 浏览不卡；1 万条历史筛选分页流畅；复制的 cURL 可直接执行 |
| M4 变量层级与系统设置 | W7 | 五、十二 | 全局 / 目录（集合） / 环境 / 临时四级变量与优先级、嵌套引用、更多动态变量；设置弹窗（主题、代理、SSL、超时、存储、备份恢复、历史保留条数） | 切换主题即时生效并持久化；忽略 SSL 对自签 HTTPS 生效；备份 / 恢复往返一致 |
| M5 导入导出 | W8 | 九 | cURL / Postman v2.1 / OpenAPI 2.0 · 3.0 / Apifox / YApi 导入（合并 / 覆盖 / 副本）与进度；导出 OpenAPI 3 / Postman / Markdown / HTML / .pulse | 每种格式用真实样例往返导入导出，不丢目录与环境变量 |
| M6 用例与测试执行 | W9–W10 | 四（P1 提前） | 接口用例管理、Rust 侧断言引擎、变量提取与接口间传递、可配置批量执行（顺序 / 并发 / 循环 / 间隔）、测试报告 | 含断言的用例与集合执行结果正确；失败原因可定位；报告可查历史 |
| M7 收尾与发布 1.0 | W11–W12 | 十二(语言 / 安全)、十三 | 中英文 i18n、可选项目文件加密、浅色 / 跟随系统主题回归、响应区布局切换与分栏拖拽、快捷键自定义、性能专项、NSIS 安装包、文档 | 安装包在干净环境安装可用；中英文切换完整；性能指标达标 |

## 每个里程碑的统一完成定义（DoD）

1. `pnpm check` 0 error 0 warning；`pnpm build` 通过。
2. `cargo test --manifest-path src-tauri/Cargo.toml --lib` 全绿，新增功能有对应单测或本地 TCP 集成测试。
3. `pnpm tauri build --debug --no-bundle` 成功并在后台桌面完成 GUI 冒烟。
4. 数据库结构变更有版本号迁移脚本与单测；升级前自动备份 `pulse.db`。
5. README / ROADMAP 勾选状态同步更新。

---

## M1 导航地基与项目管理（W1–W2）

> 本里程碑是全清单里依赖最多的地基：目录树改动 `interfaces` 表、侧栏、搜索、批量运行、导入导出格式。先做完它，后续所有功能挂到树上。

### W1 数据层与目录树模型（已完成 2026-12-28）

- [x] 引入迁移机制：`PRAGMA user_version` + 顺序迁移函数（`db::migrate`，当前 `SCHEMA_VERSION = 1`）；升级前用 `VACUUM INTO` 备份为 `pulse.db.bak`（`db.rs`、`state.rs`）。
- [x] 新增 `folders` 表：`id, project_id, parent_id, name, sort_order, created_at, updated_at`；`interfaces` 增加 `folder_id`（可空 = 根）；`projects` 增加 `icon`。无限层级用邻接表。
- [x] 侧栏树查询：`list_tree(project_id)` 一次返回 `ProjectTree { folders, interfaces }`。
- [x] 目录命令：`save_folder`（新建 / 重命名 / 移动父级，含跨项目与环校验）、`delete_folder(id, delete_interfaces)`（级联子目录；接口移回根或一并删除）、`reorder_nodes(project_id, parent_id, folders, interfaces)`（批量写 parent 与 sort_order，拒绝成环）。
- [x] 接口命令：`move_interface`、`duplicate_interface`、`save_interface` 支持 `folderId`（冲突更新不覆盖既有 `folder_id`，避免旧编辑器副本把接口移出目录）。
- [x] 项目命令：`update_project`（名称、描述、`icon`，图标最多 8 字符）。
- [x] 导出包格式升到 v2（含 folders、接口 folderId、项目 icon，`package.rs`）；导入兼容 v1（扁平导入）并处理前置子目录、孤儿与环。
- [x] 单测：目录树 CRUD 与级联、跨项目/成环校验、移动与排序、复制、迁移 v0→v1 与备份校验、项目包 v1 导入 / v2 往返 / 异常目录处理（Rust 共 18 个测试全部通过）。
- [x] 真实库验证：旧版 `pulse.db`（user_version 0）升级后数据完整（1 项目 / 2 接口 / 2 环境 / 3 历史），生成 `pulse.db.bak`，GUI 启动与发送请求回归通过。
- 备注：W1 仅数据层与命令；侧栏树界面仍在 W2，前端 `types.ts` / `api.ts` / `store.svelte.ts` 已携带 `folderId` 并预留新命令封装。

### W2 侧栏树、项目编辑与全局搜索

- [x] `Sidebar.svelte` 改造为树形虚拟列表：展开 / 折叠（单节点 + 全部展开 / 全部折叠）、层级缩进与引导线、接口与目录统一搜索过滤（名称 / URL / 方法 / 目录名）并高亮命中。（`tree.ts` 生成行模型，折叠状态按项目存 localStorage。）
- [x] 拖拽排序与跨目录移动（按住拖动，落点指示线；Pointer Events 实现，文件夹行上 / 中 / 下三段落点）；乐观更新，调用失败时回滚并 Toast。
- [x] 通用右键菜单组件 `ContextMenu.svelte`：目录（新建接口 / 新建子目录 / 重命名 / 移动到 / 删除）、接口（打开 / 复制 / 移动到 / 删除）。目录复制与接口「另存」顺延到后续迭代。
- [x] 顶栏项目下拉补充「项目设置」入口：编辑名称、描述、图标（`ProjectSettingsModal.svelte`）。
- [x] 全局搜索命令（Ctrl+K 雏形，演进为 M7 的完整命令面板）：Rust 侧 `search_interfaces(query)` 返回命中字段与片段（名称、URL、方法、描述、参数 / Header 键），前端高亮并回车跳转。
- [x] 搜索索引：内存 `SearchIndex`（`search.rs`），11 个写命令成功后失效重建，未引入 FTS5；千级接口目标 < 50 ms 返回（debug 构建实测 1,000 接口建索引 ~17 ms、单次查询 ~1 ms）。
- [x] 验收：脚本造 1,000 个接口验证树滚动（虚拟列表仅渲染可视行）、折叠、搜索；重启后顺序、目录归属、项目图标与描述保持（`cargo test --lib` 25 通过，`pnpm check` 0 错误，调试 exe GUI 实测）。

---

## M2 请求编辑补齐（W3–W4）

### W3 Auth 全量与请求预处理

- [x] 扩展 `AuthConfig`：`none / basic / bearer / apiKey(header | query) / digest / oauth2 / hmac`，新增字段全部 `#[serde(default)]` 兼容旧数据。（字段全部 camelCase；旧库 / 旧历史 JSON 缺失字段自动落默认值，前端 `normalizeAuth` 同步兜底。）
- [x] Rust 侧注入：API Key 写 Header 或 Query；Digest 处理 401 `WWW-Authenticate` 挑战（MD5 / SHA-256，`qop=auth`，另支持 `-sess` 与 RFC 2069 无 `qop`，仅重试一次）；HMAC 模板签名（SHA-256 · SHA-1 · SHA-512 · MD5，hex / base64；请求上下文 `{{method}}` `{{url}}` `{{path}}` `{{query}}` `{{host}}` `{{body}}` `{{timestamp}}` `{{timestampMs}}` `{{date}}` + 环境变量；请求头值模板 `{signature}` `{timestamp}` `{algorithm}`）；OAuth 2.0 `client_credentials`、`authorization_code + PKCE`（本地回环 `127.0.0.1` 随机端口接收回调并打开系统浏览器，超时 180 秒）、`refresh_token`。reqwest 无 `form` feature，令牌请求用 `url::form_urlencoded` 手写表单体。
- [x] 令牌缓存：OAuth 2.0 access token 按环境缓存在内存（过期前 30 秒自动刷新并保留 refresh token），可选回写环境变量（`writeBackEnv` + `envVarName`，前端发送后自动重载环境列表）；新增命令 `clear_oauth_tokens`，Auth 面板提供「清除令牌缓存」按钮。
- [x] Auth 各字段支持 `{{变量}}`；未解析变量继续通过 `unresolved` 提示。（令牌获取阶段与请求构建阶段的未解析变量合并去重。）
- [x] 单测（本地 `TcpListener` mock）：apiKey header / query、digest 挑战（RFC 2617 向量 + MD5/SHA-256 mock 重试一次）、oauth2 client_credentials 对本地 token endpoint（缓存命中、过期 refresh、错误描述）、HMAC 签名串（RFC 4231 向量）；`cargo test --lib` 41 通过；调试 exe 经 WebView2 CDP 在真实 UI 中实测全部 Auth 方式与令牌回写。

### W4 Body 全格式、Cookie、Path 参数与请求辅助

- [x] Body 类型：`none / form-data（文本字段 + 文件多选，字段类型切换）/ x-www-form-urlencoded / raw（json · xml · html · plain · javascript）/ binary（单文件）/ graphql（query + variables）`。前端新增 `BodyFieldsEditor`（字段启用 / 文本|文件切换 / 多选文件 chip 增删）、binary 文件选择、GraphQL Query + Variables 分栏；数据库 schema 升至 v2，接口新增 `bodyRawLang` / `bodyFields` / `bodyFile` / `graphqlVariables` 四列并兼容旧 `json` / `text` 类型（加载时自动归一为 raw + 子格式，签名不误报 dirty）。
- [x] Rust `build_request` 按类型组装请求体；文件读取由 Rust 完成（前端只传路径，经 `tauri-plugin-dialog` 选择）。默认 Content-Type 按子格式补齐（json→`application/json`、xml→`application/xml`、html→`text/html; charset=utf-8`、plain→`text/plain; charset=utf-8`、javascript→`application/javascript; charset=utf-8`、urlencoded、graphql→`application/json`、binary 按扩展名猜测）；form-data 手写 RFC 7578 multipart（`----PulseBoundary{uuid}`，同 key 多文件多 part，强制覆盖 boundary，Content-Disposition 转义）；空 body 不添加 Content-Type；binary 空路径 / 文件读取失败 / GraphQL 变量非法 JSON 返回中文 `BadInput`；HMAC `{{body}}` 上下文对 raw/urlencoded/graphql 取组装文本、binary/formData 为空。
- [x] 语法高亮：raw 编辑区按需懒加载 CodeMirror 6（仅 json / xml / javascript 子格式启用），并保留 Rust 侧 `format_json` 格式化；若体积超预期退回轻量高亮层（前后端均可选方案，见决策 D5）。`CodeEditor` 通过动态 `import()` 懒加载 CodeMirror 核心与语言包（`@codemirror/{view,state,commands,language,lang-json,lang-xml,lang-javascript}` + `@lezer/highlight`），生产构建拆为 9 个按需 chunk（约 490 KB 原始 / 178 KB gzip，首屏主包仅增约 1 KB）；自定义深色主题、行号、括号匹配、代码折叠、撤销重做；子格式切换复用同一实例重配语言；动态加载失败自动回退 textarea。
- [x] Cookies 面板：解析响应 `Set-Cookie` 持久化到 `cookies` 表（按项目 + 域），发送时携带；支持手动增删改与启用 / 禁用、域管理。schema v2 新增 `cookies` 表与 `(project_id, domain, name, path)` 唯一索引；`cookies.rs` 实现 Set-Cookie 解析（`Max-Age` 优先于 `Expires`、RFC 6265 default-path、SameSite 规范化）、域名/路径/Secure/过期匹配与同名最具体路径优先、Content-Type 猜测；`run_request` 与集合运行均注入 Cookie 头（手动 `Cookie` 头保留并追加）并回写响应 `Set-Cookie`（`Max-Age=0` / 已过期删除）；新增 `list_cookies` / `save_cookie` / `delete_cookie` / `clear_cookies` 命令；顶栏 Cookie 图标 + 数量角标、响应状态区「Cookie +N」入口、`CookiesModal` 支持域筛选、添加、删除该域全部、启用/禁用、域/名称/值/路径/过期时间（空=会话）/HttpOnly/Secure 编辑与空名称校验。
- [x] Path 参数：识别 URL 中 `{param}` 与 `:param` 占位符，生成表格写回 URL；与 `{{变量}}` 明确区分（变量替换在 Rust 侧，Path 参数是 URL 的一部分）。`pathParams.ts` 解析时跳过 `{{envVar}}`，输入值经 `encodeURIComponent` 写回 URL 同时保留占位符模板与查询串；仅存在占位符时在 Params 页签展示表格，切换页签保持已填值，支持重置全部值；查询参数编辑不会丢失 Path 表格。
- [x] 预设 Header 下拉：Content-Type / Accept / Authorization / User-Agent / X-Request-Id 等常用键值一键添加。内置 10 项预设（Content-Type×3、Accept×2、Authorization Bearer、User-Agent、X-Request-Id `{{$uuid}}`、Cache-Control、Accept-Language），同名 Header 已存在时覆盖其值并启用，否则追加新行；菜单支持点击外部 / Esc 关闭。
- [x] URL 一键清空按钮、历史联想下拉（取最近历史同前缀 URL）。URL 非空时显示清空按钮（同时清空查询参数表）；输入框聚焦 / 输入即从当前项目最近 200 条历史中去重匹配（最多 8 条，含方法徽标），支持 ↑↓ 选择、Enter 采用并同步查询参数、Esc 关闭。
- [x] 验收：M2 结束时对本地测试服务实测 8 种 Body 与全部 Auth 类型。`cargo test --lib --offline` 57 passed / 0 failed（新增 16 个：v1→v2 迁移、接口扩展字段往返、Cookie CRUD / 候选匹配、Set-Cookie 解析、Content-Type 猜测、六类 Body 组装与 Cookie 头追加）；`pnpm check` 0 错误 0 警告；调试 exe 经 WebView2 CDP + 本地 Node mock（127.0.0.1:4399）在真实 UI 中实测：raw 五子格式（含 CodeMirror 着色与 JSON 格式化）、urlencoded（中文/特殊字符编码、禁用字段跳过）、form-data（文本变量替换 + 原生文件对话框多选两文件同 key、multipart 正文与边界）、binary（原始字节 base64 完全一致与类型推断）、GraphQL（合法变量请求体、非法变量报错）、none（无 Content-Type / 空体）、Path 参数写回与编码及跨页签保留、预设 Header（含 `{{$uuid}}` 替换）、URL 清空与历史联想键盘选择、Cookies 自动入库（3 条，Max-Age=0 跳过）、手动改值/禁用/新增、请求携带（禁用与 HTTP 下 Secure 被过滤）、过期删除、域筛选与删除、空名校验，以及全部 Auth 类型回归（Bearer / APIKey Header 与 Query / Basic / Digest 挑战重试 / HMAC 正文模板签名 / OAuth2 与清缓存）；截图留存 `docs/w4/`。

---

## M3 响应展示与历史（W5–W6）

### W5 响应能力补齐

- [x] 工作区多标签：接口 / 快捷请求多标签打开（TabBar），标签按项目持久化恢复、关闭确认、Ctrl+Tab 切换、右键关闭 / 关闭其他 / 关闭右侧；接口标签自动保存，快捷标签关闭有内容时确认。（Phase B，2026-12-28）
- [x] 快捷请求：不进入目录树的临时请求页签，可另存为接口（SaveAsModal 选目录与名称并切换为接口标签）。（Phase B，2026-12-28）
- [x] 布局分屏：响应区上下 / 左右 / 不分屏三态切换，请求/响应分隔条与右侧栏宽度拖拽并持久化（localStorage）。（Phase B，2026-12-28）
- [x] 请求辅助：复制 cURL（Rust `build_curl`，支持环境变量替换、`-L`、`--max-time`）、复制完整 URL、每请求三态覆盖 / 全局请求设置（超时、跟随重定向、SSL 校验；SQLite `settings` 表，Rust 侧按配置缓存重建客户端；超时返回中文「请求超时」）。（Phase A+B，2026-12-28）
- [x] 响应区多标签整合（Body / 预览 / 原始 / 响应头 / Cookies / 实际请求）、复制 / 保存响应体到文件（原生保存对话框经 Rust 写入）、请求与响应大小明细（请求体、请求头/体、响应头/体、压缩前大小）。（Phase A+B，2026-12-28）
- [ ] 耗时拆解（DNS / 建连 / SSL / TTFB / 下载）：第 1 天做技术选型 spike（自定义 reqwest connector 打点，或改 hyper 手写连接阶段），失败则第一版只保留 TTFB / 总耗时并在界面标注（决策 D1）。
- [x] Preview 标签：图片（png / jpg / gif / webp / svg）直接预览；HTML 用沙箱 iframe（禁用脚本）；PDF / 二进制 / 文本给提示与「另存为」入口（经 Rust 写入用户选择路径）。（Phase B，2026-12-28）
- [x] 响应 Cookies 标签：展示本次响应 `Set-Cookie` 与被 Cookie 面板接收的条目（含会话 / 已过期 · 未保存状态）。（Phase B，2026-12-28）
- [x] 响应搜索：Rust 侧 `search_json_doc(docId, kw)` 返回命中节点路径列表（最多 200 条下拉）；点击命中通过 `reveal` 逐级展开祖先节点并定位高亮；原始文本页签用转义 `<mark>` 高亮并计数。（Phase A+B，2026-12-28）
- [x] JSON 节点复制值、复制节点路径（`$.data.items[0].id`）、展开全部（≤800 节点）与定位展开。（Phase A+B，2026-12-28）
- [x] XML 响应：前端自研轻量格式化 + 文本高亮（`format.ts` `formatXml` / `highlightXml`，不做完整 XML 树）。（Phase A+B，2026-12-28）
- [x] 验收（Phase A+B 范围）：真实 UI（WebView2 CDP + 本地 Node mock）逐项通过——JSON 搜索 2 命中点击定位并高亮、Raw 搜索 mark 计数、XML 格式化高亮、HTML 沙箱 iframe、PNG dataURL 预览、响应头 / Cookies、实际请求页、请求大小、保存响应体写入 55 bytes 内容一致。截图见 [docs/phase-a-b/](./docs/phase-a-b/)。
- [ ] 验收补测：10 MB JSON 解析 / 滚动 / 搜索性能基准本轮未重跑。

### W6 历史增强与收藏夹

- [ ] `history` 表补充可选字段与 `list_history` 服务端过滤 / 分页（`offset / limit`、`method`、`statusMin / statusMax`、`from / to`、`keyword`、`projectId`）与复合索引：**未做**。Phase A 先用前端筛选（关键字 / 方法 / 状态）+ `VirtualList` 实现。
- [ ] `RightPanel` 历史区：筛选条（方法、状态码段、时间范围、关键词）、分页 / 无限滚动、清空按当前筛选。**部分完成**：关键字 / 方法 / 状态筛选 + 虚拟列表已落地；状态码段、时间范围、分页与按筛选清空待做。
- [x] 历史操作：一键重发、复制 cURL（Rust 生成，正确转义 body 与头）、另存为接口（SaveAsModal 弹窗选目录与名称）、删除、恢复为快捷标签。（Phase A+B，2026-12-28；剪贴板实测内容正确，含已解析环境变量与 `-L --max-time`）
- [ ] 收藏夹：`favorites` 表（`id, project_id, interface_id 可空, history_id 可空, group_name, title, created_at`），支持分组管理；侧栏 / 右栏入口展示收藏。
- [ ] 验收：造 10,000 条历史验证筛选与分页；复制出的 cURL 在终端实测运行。**未做**（本轮仅以示例库 14→5 条历史验证筛选）。

---

## M4 变量层级与系统设置（W7）

### W7a 变量系统（已完成 2026-12-28，Phase C）

- [x] 变量统一存于 `variables` 表（`scope = global | folder`，`owner_id` 为 projectId 或 folderId，含启用 / 描述 / 排序）；目录级变量对应清单「集合变量」（就近目录优先，见决策 D3）；临时变量仅保存在前端会话内存中，不写库、重启清空。
- [x] 全局参数（公共 Header / Query / Cookie）：项目级公共参数存 `project_common_params` 表，发送时自动附加；同名 Header / Query 以请求自身设置为准，公共 Cookie 合并进 Cookie 头；`VariablesModal` 的「公共参数」页签可编辑并显式保存。（对标审计增补）
- [x] 优先级：临时 > 目录（就近目录优先）> 环境 > 全局 > 内置动态变量；Rust `vars::resolve_for_request(projectId, envId, folderId, tempVars)` 合并变量表，`run_request` / `build_curl` / 集合运行 / 测试计划运行全部接入。
- [x] 嵌套引用：变量值里的 `{{other}}` 递归展开，最大深度 10 与环检测（循环引用保留原样并给出「变量循环引用：a → b → a」提示），单测覆盖。
- [x] 内置动态变量扩充：`$timestamp`、`$timestampMs`、`$uuid`、`$randomInt`、`$date`、`$isoDate`、`$randomString`、`$randomFloat`、`$randomBool`、`$randomColor`；请求面板变量 chips 现同时识别环境 / 全局 / 目录（祖先链）/ 临时变量（已定义 / 未定义两色）。
- [x] 单测：优先级、嵌套、循环检测、深度上限、动态变量格式、公共参数合并与禁用过滤（`vars` 11 项）；真实 UI 实测全局嵌套变量、临时变量覆盖、公共 Query / Header 注入。

### W7b 系统设置（Phase C 已完成基础能力，2026-12-28）

- [x] `settings` 存储与设置中心：扩展网络设置以 `settings` 表 `ext.*` 键持久化（`ExtSettings`：代理模式 `system | none | custom`、代理地址 / 绕过列表、连接超时 0–600000、CA PEM 路径、PKCS#12 客户端证书路径与密码、历史保留条数 50–100000、启动自动备份开关）；沿用全局超时 / 跟随重定向 / SSL 校验与 localStorage 外观项（亮/暗/跟随系统 + 5 主题色 + 3 字号）。
- [x] `SettingsModal.svelte` 改为三页签设置中心：请求 / 网络与代理 / 数据与备份；网络客户端按 `netclient::cache_key` 缓存并在保存后按新配置重建（HTTP/HTTPS 代理、`from_pem_bundle` CA、PKCS#12 身份、连接超时）；「数据与备份」展示数据库 / Blob / 数据目录信息、自动备份状态与「立即备份数据库…」（原生保存对话框，`VACUUM INTO` 快照）。`AppearanceMenu.svelte` 保持主题 / 主题色 / 字号 / 布局入口。
- [x] 浅色液态玻璃：`app.css` 令牌拆为深 / 亮两套（`html[data-theme]` + 主题色 / 字号 CSS 变量），全组件变量化，`backdrop-filter` 使用规则不变。（Phase A+B，2026-12-28）
- [x] 启动自动备份（`pulse.db.auto.bak`，失败不影响启动）与手动备份数据库；历史保留条数在每次写入历史后裁剪。
- [x] 验收：主题即时切换并持久化（**已实测通过**：亮/暗即时生效、重启保留、`dataset` 为 `theme=light accent=iris font=md`）；网络设置保存后重开持久化并写入 `ext.*`；数据信息与手动备份（253,952 字节 SQLite 快照）实测通过；忽略 SSL 自签 HTTPS 与代理连接仅单测覆盖客户端构建，未对真实代理 / 自签服务端实测。
- [ ] 未做：SOCKS5 代理（离线依赖未启用 socks feature）与代理认证、界面绕过名单编辑、自动编码 URL、发送无缓存头、HTTP 版本偏好、BigInt 兼容、紧凑密度、语言（中/英）、数据目录自定义迁移与从备份恢复、每日定时备份与保留 N 份策略。

---

## M5 导入与导出（W8）

### W8 导入（已完成 2026-12-28，Phase C）

- [x] cURL 导入：粘贴 cURL → 请求草稿（方法、URL、Header、Body、Basic 头识别、`-G`、`--json`、`-F`、`--data-urlencode`、`-u`、`-b`、`-I`、`-A`、`-e`、`--oauth2-bearer` 等）；支持多行续行、单双引号与 `$'...'`；解析后直接打开为快捷请求（查询参数同步回写 URL）；单测覆盖常见写法。`-o/-x/-m` 等选项跳过不解析。
- [x] Postman Collection v2.1 导入（接口、目录、Header / Query / Body / 示例；未导入 Postman 环境与脚本）。
- [x] OpenAPI 2.0 / 3.0（含 Swagger 2.0）导入：`servers` / `baseUrl` 写入项目全局变量 `baseUrl`，路径、query、header、requestBody 多形态（含 GraphQL 识别）与 schema 样例生成转表单 / 请求体，2xx 响应生成响应示例，`deprecated` 映射到接口状态。
- [x] Apifox（OpenAPI 扩展格式）与 YApi（JSON 导出，支持数组与 `{data:[...]}` 包裹）导入：复用 OpenAPI 与专用映射；Insomnia V4、JMeter（.jmx）、JSON Schema、Proto 等格式未做。
- [x] 增量导入 UI：匹配键为 method + path；冲突策略「跳过 / 覆盖 / 新建副本」三选，导入结果汇总（新增 / 更新 / 跳过 / 新建目录）以 Toast 提示；目录按 `(parent, name)` 复用。
- [ ] 流式 / 大文件解析：进度事件 `pulse://import-progress` 与前端进度条**未做**（当前仅支持粘贴文本导入，单测覆盖常规样例）。

### W8 导出（已完成 2026-12-28，Phase C）

- [x] 导出格式：OpenAPI 3.0.3（JSON）、Postman Collection v2.1、Markdown 文档、HTML 静态单文件文档（自包含内联 CSS、全部用户内容 HTML 转义、无外部资源）；PDF / Word、JMeter、OpenAPI 3.1 未做。已知限制：OpenAPI 导出未把请求 Header 展开为 parameters，responses 仅取每个接口第一份响应示例（无示例输出占位 200）。
- [ ] 选择性导出：单接口 / 单个目录 / 整个项目**未做**（当前导出整个项目）。
- [x] `.pulse` 项目包（v2，含目录、接口 `folderId` 与项目图标）可在「导入 / 导出」弹层的「.pulse 项目包」页签导出 / 导入；用例与报告索引、历史明细与「含历史」勾选未纳入。
- [x] 验收：OpenAPI / Postman / Markdown / HTML / `.pulse` 用样例导出并由单测往返校验（OpenAPI 导出→导入计数与 content-types / GraphQL 往返）；真实 UI 通过原生保存对话框导出四格式并解析校验（OpenAPI 2 paths / Postman 2 items / HTML 0 外部引用），OpenAPI 样例导入新增 1 接口 + 1 目录并生成响应示例。

---

## M6 用例与测试执行（W9–W10）

### W9 用例、断言、变量提取（已完成 2026-12-28，Phase D）

- [x] 新增 `cases` 表（`id, project_id, interface_id, name, group_name, note, request_json, assertions_json, extracts_json, enabled, created_at, updated_at`）；「测试中心 → 用例」提供接口下拉、用例列表与编辑器（名称 / 分组 / 备注 / 启用 / 请求覆盖 / 断言列表 / 提取列表），支持保存、运行此用例、删除。
- [x] 断言引擎（Rust `cases::evaluate_assertions`）：类型 `status / statusRange / header / jsonPath / duration / text / regex`，比较方式 `eq / ne / lt / gt / gte / lte / in`；JSONPath 子集支持 `$`、`.key`、`['key']`、`[i]`、`[*]`；多断言 AND 组合，返回逐条实际值 / 通过状态 / 失败原因；支持启用开关。
- [x] 变量提取（Rust `cases::compute_extracts`）：类型 `jsonPath / regex / header / status`，作用域 `env / global / temp`，按执行顺序写回环境 / 全局变量或计划级临时表，后续请求可立即引用。
- [x] 单测：`cases` 9 项（断言各类型与失败信息、JSON 路径、提取写入与作用域）与 `runner` 6 项（目标解析、用例执行、计划并发 / 循环 / 间隔 / 失败即停、报告保存读取导出）。

### W10 批量执行与报告（已完成 2026-12-28，Phase D）

- [x] 批量执行配置（「测试中心 → 测试计划」）：选择目标接口（全选 / 清空）、可选「同时运行所选接口下的用例」、并发数 1–16（默认 4）、循环次数 1–100、请求间隔 0–60000 ms、失败即停；未做目录级 / 单个用例直接勾选与拖拽自定义顺序（按列表顺序）。
- [x] 新增 `run_test_plan` 命令支持上述配置、用例级运行与脚本，复用 `pulse://run-progress` 进度事件并携带断言 / 提取结果；旧「批量运行」`run_collection` 保留，未合并为同一配置入口。
- [x] 测试报告入库：`runs` 与 `run_items` 表（汇总总数 / 通过 / 失败 / 错误 / 总耗时 + 每条方法、URL、状态、耗时、大小、断言明细 / 提取结果 / 请求响应摘要）；「报告」页签支持列表、详情、删除与导出 JSON（原生保存对话框）。
- [x] 验收：真实 UI 在本地 Node 回显服务上运行带 2 条断言 + 1 条环境提取的用例（通过，提取写回环境变量 `lastOk=true`）；测试计划 3 接口 + 1 用例 × 2 循环 = 8 项，并发 4 / 间隔 100 ms / 失败即停关闭，约 2.00 s 全部完成，报告入库并可导出 JSON（18 KB，8 条明细）；断言失败分支由 `cases` 单测覆盖，UI 未构造失败用例演示。

### W10b 前后置脚本与本地 Mock（Phase D 增补，已完成 2026-12-28）

- [x] 前后置脚本：每接口脚本存 `interface_scripts` 表（前置 / 后置各一段，单段上限 200,000 字符）；「请求 → 脚本」页签编辑、保存、示例与 API 说明；Rust `script::execute_script` 通过本机 Node.js（优先 `PULSE_NODE_PATH`，否则 PATH 中的 `node`）执行内嵌 `vm` 沙箱，支持 `pm.variables / pm.environment / pm.globals / pm.request / pm.response`、`console` 日志（≤200 条）、Promise await，单次超时 8 秒；未采用原计划的 `rquickjs`（离线缓存不可用），因此要求本机安装 Node.js，缺失时返回中文错误。
- [x] 脚本接入：`run_request` 在构建请求前执行前置脚本（可写变量 / 写回环境或全局）并在响应后执行后置脚本（可读响应状态 / headers / JSON 并写回），脚本抛错使请求失败；测试计划运行同样执行脚本；`build_curl` 不执行脚本。真实 UI 验证前置脚本写入 `pm.variables` 被 Header 模板替换、`pm.environment.set` 与后置脚本 `pm.response.status` / `json()` 写回环境与全局变量。
- [x] 本地 Mock 服务：Rust `tokio` 原生 `TcpListener` 手写 HTTP/1.1，仅监听 `127.0.0.1`；`mock_rules` 表规则 CRUD，支持方法（含 ANY）、路径精确 / 末尾 `*` / glob 通配、期望查询串（顺序无关、percent-decode）、期望请求头（全部匹配）、启用与排序；响应状态码、响应头（默认补齐 Content-Type）、延迟 0–60000 ms、响应体模板（`{{request.method}}` / `{{request.path}}` / `{{request.query.<key>}}` 与全部内置动态变量）；CORS、Content-Length 与 `Connection: close`；未命中返回 404 JSON `{matched:false,message}`；响应日志最多 200 条，前端 1.5 秒轮询并同步已处理请求数；规则修改自动同步到运行中服务；支持启动 / 停止 / 状态。单测 7 项 + 本地 TCP 端到端测试；真实 UI 验证启动、规则命中（延迟 ~310 ms）、动态变量、404、日志与停止（端口释放）。
- [ ] 未做：脚本内加密工具 API、Mock HTTPS / WebSocket / 有状态场景 / Faker 库扩展、Mock 规则导入导出。（公共脚本库已在第 4 步完成）

---

## M6b 测试深度扩展（第 4 步，已完成 2026-12-29）

> 原 Phase D 与 1.1+ Backlog 中的场景 / 测试数据 / 定时任务 / 公共脚本库 / CI CLI 与 JUnit 报告已落地；数据库 schema 升至 **v5**（`user_version = 5`，升级前自动备份 `pulse.db.bak`），Tauri 命令总数达 96 个，Rust 单测 152 项通过，`pnpm check` 0 error / 0 warning。第 5 步已完成（2026-12-29，详见上方 M6c）：SpringBoot 前后置内置脚本模板与 `SpringHttp` 工具库、脚本沙箱 `crypto` 与请求头/Body 修改、`pm.test` 断言、Header 智能提示、CodeMirror 自动配对与智能缩进修复、主环境 + 叠加变量层 + 网关/直连/边车通道路由的三维环境模型、用例分渠道标识与参数变体展开；schema 升至 v6，99 个 Tauri 命令，157 个 Rust 单测通过。

- [x] **测试场景**（`testing.rs` `Scenario` / `ScenarioStep` + `runner::run_scenario` + `ScenarioPanel.svelte`）：步骤引用用例（`kind=case`）或接口基础请求（`kind=interface`），上限 200 步，支持启用开关、上下移动顺序、绑定默认环境与数据集、失败即停；步骤间共享临时变量表（用例提取或脚本 `pm.variables.set` 写入，后续步骤直接消费）；未绑定环境时可继承场景 `envId` / 运行时 `--env` 覆盖。
- [x] **测试数据集**（`TestDataset` + `DatasetPanel.svelte` + `src/lib/csv.ts`）：列与行二维表编辑（≤100 列 × 5000 行），RFC 4180 CSV 解析 / 生成（支持 UTF-8 BOM、引号内逗号与换行、`""` 转义）粘贴导入与剪贴板复制导出；场景绑定的数据集按行迭代执行（每行以列名为初始临时变量），失败即停时跳过当前行剩余步骤并继续下一数据行。
- [x] **定时套件与本地调度器**（`Schedule` + `scheduler.rs` + `SchedulePanel.svelte`）：触发方式支持固定间隔（`interval`，分钟）与每日固定时间（`daily`，`HH:MM`）；后台循环每 15 秒扫描 `next_run_at` 到期的启用任务并顺序执行，完成后写回 `last_run_at / last_status / last_run_id / next_run_at` 并向前端发送 `pulse://schedule-ran` 事件（应用运行期间生效）。
- [x] **公共脚本库**（`CommonScript` + `ScriptLibraryPanel.svelte`）：项目级公共脚本增删改查、启用开关与排序（最多 200,000 字符）；执行接口脚本与测试目标脚本前，自动将当前项目启用的公共脚本按顺序拼接在同一 Node.js `vm` 沙箱上下文最前面执行。
- [x] **JUnit 报告与无界面 CLI**（`runner::build_junit_xml` / `export_run_junit` + `cli.rs` + `lib.rs` 启动分流）：报告页可导出 JUnit XML；命令行支持 `pulse.exe run --scenario <id> [--env <envId>] [--dataset <dsId>] [--junit x.xml] [--json y.json] [--data-dir <dir>]`（`--help` 查看用法，Windows 自动 `AttachConsole` 输出到父终端），退出码 `0` 全通过 / `1` 有失败 / `2` 参数或执行错误；「定时」页签提供当前场景一键复制 CI 命令。
- [ ] 未做：场景 ForEach / 条件分支 / 循环控制器与拖拽步骤排序、跨步骤复杂 JSON 深拷贝隔离（当前同行内共享可变 Map）、定时任务并发互斥与系统通知、离线内置 JS 引擎（脱离 Node.js 运行时）。

---

## M6c SpringBoot 实战、多维环境叠加与多渠道/参数变体（第 5 步，已完成 2026-12-29）

> 面向 SpringBoot / Spring Cloud 微服务联调痛点：schema 升至 **v6**（`environments.kind`、`cases.channel`、`cases.variants`），Tauri 命令 **99 个**，Rust 单测 **157/157** 通过，`pnpm check` 0 error / 0 warning、`pnpm build` 通过，真实运行 E2E 22/22 通过（沙箱模板与工具库 15/15 通过）。

- [x] **12 个 SpringBoot 内置前置/后置脚本模板**（`scriptSnippets.ts` + `ScriptPanel` 内置模板选择器）与**公共脚本库一键导入 `SpringHttp` 工具函数库**（`ScriptLibraryPanel`）。
- [x] **脚本沙箱增强**（`script.rs`）：暴露 `crypto` / `Buffer` / `btoa` / `atob` 与受限 `require('crypto')`；支持 `pm.request.headers.upsert / remove` 与 `setHeader`、`pm.request.updateBody`（对象自动序列化）、`pm.request.body / url` 赋值并回传应用到单次发送与测试运行器（`apply_request_mutations`）；新增 `pm.test` / `pm.expect` 断言并计入失败；多 `Set-Cookie` 合并读取；单次发送也拼接公共脚本库（修复此前仅批量运行拼接的不一致）。
- [x] **请求头 Key / Value 智能提示**（`headerPresets.ts` + `KVEditor`）：35+ SpringBoot / 网关 / 多租户 / 渠道常用头与值候选，已存在过滤、`{{变量}}` 与 `{{` 内联补全、回车选中键名后自动聚焦值并展示全部候选值；`{@attach portal}` 挂载 body 防滚动容器裁切。
- [x] **请求体智能缩进与括号/引号自动配对**（`CodeEditor`）：接入 `closeBrackets` + `closeBracketsKeymap` + `indentUnit`，语言补全与 `{{变量}}` 补全共存；raw 全子格式与 GraphQL Query 统一使用 CodeMirror；修复请求体容器非 flex 导致编辑器高度无限撑开溢出的问题；前后置脚本编辑器同步换为 CodeMirror。
- [x] **三维正交环境模型**：主环境（`kind=base`，SIT/UAT 阶段基线）+ 叠加变量层（`kind=overlay`，SIT1–SITxx 差异层多选叠加、顺序覆盖、克隆副本、`{n}` 模板批量生成）+ 访问通道路由（网关 `gatewayUrl` / 业务直连 `directUrl` / 边车 `sidecarUrl` / 自定义任意变量表达式）；变量链 `临时 > 目录 > 路由通道 > 叠加层 > 主环境 > 全局`；顶栏组合弹层 + `EnvStackModal`（合并变量来源预览）；单次请求、批量测试、场景、CLI 与脚本 `pm.environment.get` 全部生效。
- [x] **用例分渠道与参数变体**：用例 `channel` 与变体 `variants`（变量/Query/Header 增量/Body 覆盖）；测试计划与批量运行按启用变体展开独立测试项，断言与提取共用；渠道过滤同时匹配用例与变体渠道；`TestCaseEditor` 与 `TestPlanPanel` 渠道筛选 UI 与变体实时结果表。
- [ ] 后续可选：场景步骤级指定 `variantId`（目前场景步骤执行用例基础覆盖）、路由通道参与 CI CLI 参数显式覆盖（当前沿用项目已持久化的 `routeId`）、JSON 请求体深度合并模式（目前变体 body 为整体替换）。

---

## M6d 自测报告与 Tools 工具箱模块（第 6 步，已完成 2026-12-29）

> schema 升至 **v7**（`selftest_reports` / `selftest_items` 两张表，共 23 张表），Tauri 命令 **109 个**，Rust 单测 **161/161** 通过，`pnpm check` 0/0、`pnpm build` 通过；Node 纯函数用例 26/26、客户端真实 E2E 12/12 通过。

- [x] **自测报告一级模块**（`selftest.rs` + `SelfTestPage.svelte`）：多报告管理（版本/环境/负责人/状态/总结）；分类分组与分类/优先级（P0–P3）/关键词筛选；场景（预期目标、前置条件、备注、结论可手动或按步骤自动汇总）与有序步骤（操作步骤、预期结果、实际结果、状态、备注）；纯手测支持粘贴剪贴板文本与 **Ctrl+V 粘贴截图**（或本地选图，存于 `data_dir/selftest-images/`，缩略图 + 大图预览）；接口步骤支持一键调用关联接口回填真实响应；导出**内嵌 base64 截图的单文件 HTML 报告**（分类汇总表 + KPI 卡片 + 打印/PDF 友好样式 + XSS 转义）与**复制 Markdown 摘要**。截图 `docs/ui-refine/14-selftest-report.png`。
- [x] **自测报告表格视图与 Excel 双向互通（增补）**（`SelfTestTable.svelte` + `selftestTable.ts` + `export_selftest_csv`）：默认全宽表格模式（可切回卡片详情），一行一条案例直接改分类/优先级/多行步骤/预期/实际/备注，0.75s 防抖自动保存且草稿转正式行不丢光标；行内 Ctrl+V 贴截图与粘贴 Excel 块自动成行；Excel 表头智能映射批量导入预览、TSV 复制到 Excel、UTF-8 BOM CSV 导出；多选批量改执行结果与批量删除；状态/优先级彩色 Select。
- [x] **Tools 工具箱一级模块**（`ToolsPage.svelte`）：
  - **JSON 容错修复与格式化**（`jsonFix.ts`）：从中文日志/URL/请求行中提取平衡 JSON 候选（双扫描防漏引号错位、子集去重、过滤线程名标签方括号、多候选下拉切换）；容错递归解析处理缺右引号/括号/逗号/冒号、单引号、裸 key 与裸值、尾逗号、注释、弯引号、上下文感知的全角冒逗号、Python 字面量；另支持压缩/转义/去转义。截图 `docs/ui-refine/15-tools-json-fix.png`。
  - **XML 工具**（`xmlTools.ts`）：DOMParser 格式化/压缩/校验（多根片段自动包裹提示）、XML↔JSON 转换、转义去转义、结果送回输入连续处理。
  - **MyBatis 日志解析**（`mybatis.ts`）：多行 SQL / logback 前缀 / Total·Updates 配对；按 `(Type)` 后缀锚点切分参数（抗撇号与值内逗号括号，支持空串与 null）；类型感知回填生成可执行 SQL（防注入式单引号转义、跳过字面量 `?`）；单条/全部一键复制与 SQL 美化切换。截图 `docs/ui-refine/16-tools-mybatis.png`。
- [x] **WebView2 界面内存优化（2026-12-31）**：`mem_opt.rs` 接入 `MemoryUsageTargetLevel`（Low↔Normal），切后台 10s/最小化 3s 自动进入低内存、回前台立即恢复，命令 **118 个**；设置新增「内存」页签支持关闭自动压缩与手动立即释放缓存（`release_ui_memory` 不刷新页面）。实测最小化 12s 物理工作集 **505.7 → 411.8MB**、手动释放后一度降到 **373MB**，恢复前台响应 ~4ms。截图 `65`。
- [x] **内网适配、Node 缺失引导与性能降耗优化（2026-12-30）**：确认 NSIS 安装器注册表检测已装 WebView2 即跳过下载；Node 脚本引擎支持 `settings.node_path` 持久化自定义路径（新增 `get_node_status`、`set_node_executable_path`，命令达 **115 个**），脚本面板/脚本库缺 Node 显示提示条、执行报错自动弹 `NodeSetupModal` 安装引导（支持浏览选择 `node.exe` 立即生效），spawn node 清理 `ELECTRON_RUN_AS_NODE`/`NODE_OPTIONS`。性能上面向 50–120 常用接口：脚本改为最多 4 个常驻 Node worker 复用（独立 `vm` 上下文、清理残留定时器、空闲 90s 自动退出零常驻内存），测试计划 `execute_target` 改用 `state.client_for_settings` 复用连接池（并发上限放宽至 32），响应 JSON 树改 `IgnoredAny` 零分配校验 + 按需懒 `parse_doc`（树缓存上限 12→6），blob 异步落盘，release `opt-level=3`。Rust **179/179** 0 warning，`pnpm check` 0/0；实测脚本顺序 **318→7.3ms**、10 并发 40 条 **5.69s→50ms**、计划吞吐 **353→1218 req/s**、509KB JSON **83.5→29.1ms**，截图 `63`–`64`。
- [x] **自测报告开发者自测与代码评审视角打磨（2026-12-30）**：schema v10（`selftest_reports.meta_json`），命令 **113 个**（新增 `read_selftest_git_info`）。支持从测试用例/接口批量生成场景（断言自动转预期、目录自动做分类、去重、生成即实测）；步骤可绑定测试用例（`run_case` 跑脚本与断言判定，纠正 HTTP 200 假通过）或裸接口，支持表格/报告/场景一键实测、进度与取消、重跑覆盖不堆叠、结构化断言与响应证据折叠查看、打开用例调试；评审看板区分「实测通过 vs 手工标记通过」并展示 P0 通过率与提测结论灯（自动/可手动覆盖）；支持分支/Commit/读取 Git（提示未提交改动）、改动说明、遗留风险、圈选变更接口自动算覆盖度与一键补齐未覆盖接口；PR 摘要改为一屏精简 `<details>` 折叠格式，HTML/CSV 导出同步证据与风险专区。截图 `59`–`61`，Rust **176/176**，E2E 全过。
- [x] **自测报告计划导入、截图压缩与 HTML/Markdown 回填（2027-01-01 增补）**：选择一次「测试计划」执行报告整套成组导入（`import_selftest_from_run`：按接口目录分类、绑定用例/接口、带入 HTTP 状态/耗时/断言/提取/响应证据，支持仅未通过与跳过已存在项，导入前分组预览）；截图上传前压缩至最长边 1600px（优先 WebP 回落 JPEG）；HTML 报告内嵌隐藏回填 JSON 与截图数据、Markdown 导出附隐藏 base64 回填注释，支持「回填导入」还原为新的「（回填）」报告（HTML 跨机器恢复截图、Markdown 同机保留原截图引用，自动清理失效绑定并提示）。
- [ ] 后续可选：MyBatis `<foreach>` 动态 IN 参数展开优化。

---

## M6e 前置 URL 只读前缀、接口下用例层级与接口设计补全（第 7 步，已完成 2026-12-29）

> schema 升至 **v8**（`interfaces.design_params`、`response_examples.schema_json`），Tauri 命令 **110 个**（新增 `resolve_request_url`），Rust 单测 **163/163** 通过，`pnpm check` 0/0、`pnpm build` 通过，客户端真实 E2E 全链路断言通过。

- [x] **只读前置 URL 前缀 + 路径输入分离**：输入 `/` 即显示解析后的真实前置地址只读标签（不在输入框拼接 `{{baseUrl}}`），非 `/` 开头（http/域名）不显示前缀不拼接；预览/复制/cURL/发送全链路相对路径统一解析。
- [x] **左树接口作为目录展开自定义用例**：接口 chevron + 用例数徽标 + 悬停 `+`，展开显示用例子节点与 `+新建用例` 行，点击跳转测试中心精确选中，右键运行/删除，搜索支持用例名；批量新建自定义命名用例（如比亚迪成功/吉利成功/长城汽车成功）与自定义标签参数组生成，去除硬编码渠道枚举。
- [x] **接口设计对标 Apifox**：请求参数（Query/Header 类型、必填、示例、说明与运行参数双向同步；Path 自动从 URL `{param}` 提取；JSON Body `SchemaTreeEditor` 可视化字段树 + Schema JSON + 示例预览 + 数据模型导入 + 示例 JSON 反推结构与生成示例回填运行 Body）；返回响应多组参考响应（双栏示例报文 ↔ 字段结构互转、数据模型/公共响应导入、真实响应抓取），存 `response_examples` 与文档页共享，文档页同步展示参数类型/必填与字段结构表。
- [ ] 后续可选：接口设计 `$ref` 直接绑定数据模型并在模型修改后自动联动示例、Path 参数同步填充运行 URL 占位值、OpenAPI（Swagger）3.x 导入导出完整映射请求 Schema 与参考响应结构。

---

---

## M6f Apifox 式用例体系重构：分组+多标签、同步保留值、契约断言与参数组表格（第 8 步，已完成 2026-12-29）

> 基于对 Apifox 2.8.59 Web 版实机操作（真实项目单接口用例、场景编辑器、同步弹层、AI 用例抽屉、测试数据与套件）与只读接口 JSON 调研的结论落地。schema 升至 **v9**（`cases` 增 `category`、`tags` 列并自动迁移旧 `group_name`/`channel`，表数 23 不变），Tauri 命令 **111 个**（新增 `sync_case_from_interface`），Rust 单测 **171/171** 通过（0 warning），`pnpm check` 0/0、`pnpm build` 通过，真实客户端 CDP E2E 11 组场景全部通过。

- [x] **用例正交组织**：单接口用例坚持「自定义名称 + 分组（默认正向，内置 5 类 + 自定义文本）+ 多标签 `tags`」（对齐 Apifox 新式 TEST_CASE 不设优先级的实测结论；优先级仅用于场景/计划级语义），旧 `channel` 数据无损迁移并保留 `channel` 首标签镜像兼容。
- [x] **列表与批量执行体验**：左侧列表带计数分组页签 + 标签下拉筛选 + 多选勾选与全选 + 「运行选中 / 全部运行」+ 最近运行结果徽标与行内单条快速运行；`RunPlanPayload` 支持 `categories` 分类过滤、`channels` 匹配多标签 `tags`；侧栏搜索与提示支持分组和全部标签。
- [x] **编辑器重构**：三页签（请求参数 / 参数组 / 断言与提取）+ 顶部名称与分组/标签快捷行 + 底部可折叠「返回响应 + 校验结果」双栏 Dock（响应体/响应头/实际请求、断言明细、提取值与作用域、脚本日志）+ 「存为参考响应」自动生成 Schema 并可直接用于契约校验。
- [x] **断言与提取能力补齐**：Cookie 断言/提取、契约 Schema 校验断言（状态码 + JSON Schema 双校验，复用 `schema_check`）、`notIn` / `isEmpty` / `isNotEmpty` / `notMatch` 比较符、多值标签芯片输入、耗时 `ne` 修复、JSON 路径负下标 `[-1]`、正则 `$1` 模板替换与数组下标继续取值、参数覆盖同名 query key 替换不重复。
- [x] **接口参数「同步」到用例**：勾选 URL/Params/Headers/Body/Method（默认只勾参数类 4 项）与「移除已删参数名」，同步参数 key 和 `designParams.bodySchema` 新增字段骨架，**完整保留用例已填参数值**（递归 JSON 合并，非法 JSON 拒绝静默覆盖），结果先回显编辑区确认后保存。
- [x] **参数组表格批量模式**：卡片/表格双视图，动态变量列增删、Excel TSV 区域粘贴自动扩行、回车跳下一行、CSV 导入（表头中文别名映射/追加或替换/文件上传）与带 BOM CSV 导出、TSV 复制；纯函数库 `variantTable.ts` 独立单测通过。
- [x] **细节缺陷修复**：标签回车草稿 DOM 残留导致重复芯片问题（`bind:value` + 显式 DOM 清空）、分组页签横向滚动条视觉降噪与滚轮横滑、debug CDP 追加 `--remote-allow-origins=*`。
- [ ] 后续可选（Apifox 场景侧差距，本期未做）：场景内 `{{$.步骤编号.字段}}` 懒引用自动提取、循环/条件控制器 UI（场景 `if`/`forEach`/`loop` 目前需通过脚本或步骤条件）、AI 批量生成单接口用例、测试套件动态按标签/分组收纳（当前测试计划已支持标签/分组过滤执行）。

---

---

## M6g 用例主 Tab 工作台与可视化数据模型编辑器（第 9 步，已完成 2026-12-29）

> 依据用户在「接口管理」左树与 Tab 栏实拍截图（用例作为接口下挂子节点、点击像接口一样开独立 Tab、保存弹命名弹窗；新增数据模型在主 Tab 中可视化编辑）对 Apifox Web 做全流程实操验证后落地。schema 保持 **v9**（23 表、111 命令），Rust 单测 **171/171** 通过（0 warning），`pnpm check` 0/0、`pnpm build` 通过，真实客户端 CDP 全流程 E2E 6 组大场景全部通过。

- [x] **用例作为主 Tab（`TabKind: "case"`）**：顶部 TabBar 用紫色烧瓶图标 + `接口短名 (用例名)` 标题显示用例 Tab，与接口/快捷请求/模型 Tab 平级多开切换；左树接口下用例点击打开 Tab 并复用激活已开实例；接口 Tab 与用例 Tab 互不污染（保存用例不再改写接口 Tab）。
- [x] **用例即带模板的接口请求**：用例请求与接口合并为完整 `Draft` 复用 `RequestPanel`（前置 URL 只读前缀、Params/Headers/Body/Auth 直接编辑生效参数）与 `ResponsePanel`（分屏共享）；新增 `RequestPanel mode="case"`（断言与提取 / 参数组页签替代接口全局脚本页签、`urlActions` 插槽注入保存/存响应/删除按钮）。
- [x] **保存命名弹窗（`SaveCaseModal`，第 10 步优化为直接保存与另存为分离）**：接口点「存为用例」、首次保存新用例或点「另存为 / 重命名」弹窗命名（后缀建议 chips、分组、多标签、同时保存响应生成参考响应、备注）；已落库用例点「保存 / Ctrl+S」直接原地写库不弹窗；支持覆盖保存（改名同步 Tab/左树）与「另存为新用例」（新开独立 Tab），保存后自动挂载到左树接口下方并计数。
- [x] **用例内执行验证**：支持 URL 行「发送」走 HTTP 调试响应（`ResponsePanel` 显示），「断言与提取」页签内「保存并运行断言」走后端断言/提取引擎逐条展示结果，参数组支持批量展开运行与 Excel/CSV 表格批量编辑。
- [x] **数据模型主 Tab（`TabKind: "model"`）与左树底部入口**：左树底部「数据模型」折叠面板（模型列表 + 新建按钮 + 右键菜单）打开 `ModelTabEditor` 主 Tab（空草稿复用、名称 + 共享标识 + 说明 + 保存/删除）；`SchemaTreeEditor` 扩展 `variant="model"`（`title` 中文名列、Mock/示例列、无边框透明单元格、红星 `*` 必填切换、根节点条），保留原有字段结构/Schema JSON/示例预览三视图。
- [x] **通过 JSON 生成与智能合并**：JSON 报文 / JSON Schema 两种来源弹窗生成字段结构，`智能合并` 模式经 `mergeSchemaWithExistingMeta` 保留已填中文名/说明/示例和已勾必填项。
- [x] **Tab 持久化与非接口 Tab 安全边界**：case/model Tab 的草稿、元数据与基线签名持久化到 `localStorage` 并随项目恢复（已删接口自动跳过）；`saveDraft` 严格只写接口表，非接口 Tab 关闭有脏检查确认。
- [ ] 后续可选：用例 Tab 直接内嵌「请求前置脚本覆盖」（当前用例发送自动继承所属接口脚本，特殊场景可在后端 `preProcessors` 扩展）；数据模型 Mock 规则解析执行（当前 Mock/示例列值作为 `example` 写入 Schema，Mock.js 动态规则表达式求值待评估）；OpenAPI 导入 `components.schemas` 自动落为数据模型并建立 `$ref` 绑定（导出侧已具备 `components.schemas`，绑定级联引用追踪已于 M6h 落地）。

---

## M6h 环境与路由直观化、用例直接保存与模型 $ref 级联（第 10 步，已完成 2026-12-29）

> 用户反馈「环境组合和路由看起来有点复杂，没搞懂」，并确认采用第 9 步两项后续建议（用例普通保存直接存、数据模型 `$ref` 引用追踪）；随后补充场景「dev/SIT/UAT 只差 IP（如网关都 8912），订单A 直连 8912、库存B 直连 8918，希望快速切直连/网关/边车」。schema 保持 **v9**（23 表），Tauri 命令 **112 个**，Rust 单测 **173/173** 通过（0 warning），`pnpm check` 0/0、`pnpm build` 通过，纯 DOM 黑盒 E2E 与本地 4 个真实 HTTP 服务器多服务端口路由 E2E 全部通过。

- [x] **顶栏统一环境切换器（`TopBar.svelte`）**：合并主环境下拉、叠加/路由按钮、滑块设置三入口为一个切换按钮（环境名 + `+差异` / `网关` 小胶囊）+ 一个变量编辑齿轮。三段式弹层：① 环境单选 + 内联新建；② 请求发到哪（默认地址 / 网关 / 直连 / Sidecar 全部直接显示实际解析 URL，选中即内嵌输入框直接改地址，失焦/change 自动写入当前主环境 `gatewayUrl`/`directUrl`/`sidecarUrl`，无需手动「补齐变量骨架」）；③ 差异覆盖**默认单选**（点另一个自动替换，保留可开关的「多选」与底层 `EnvStack` 兼容），每条直接预览 `变量 → 新值` diff。底部常驻实际 `baseUrl` 与「恢复环境默认」。
- [x] **环境弹窗二合一（`EnvStackModal.svelte`，移除旧 `EnvModal.svelte`）**：`app.modal = "env"` 进「编辑环境与变量」页，`"envStack"` 进「当前生效一览」页。一览页含生效公式条、环境+入口与差异覆盖两栏快切、被覆盖变量高亮对照表（原值删除线对比 + `只看被改动的`）；编辑页清晰分组完整环境/差异覆盖、一键设为当前/应用差异，并移除原先放在环境弹窗内的「删除当前项目」按钮。`OverviewPage` 环境列表也只列完整环境并支持点击即切换。
- [x] **用例保存直接写库与另存为分离**：`store.saveCaseTabDirect`（已有 `caseId` 直接 `confirmSaveCaseDialog` 原地静默/轻 toast 保存不弹窗；新用例先弹命名框），用例 URL 行按钮组改为 `保存 | 另存为 | 存响应 | 删除`，标题旁增加重命名按钮，快捷键 `Ctrl+S` 走 `saveCaseTabDirect`。
- [x] **模型 `$ref` 引用绑定与后端级联引擎（`docs_c.rs` + `lib/modelRef.ts`）**：Schema 根写入 `x-pulse-model-ref` / `x-pulse-model-name` 注解键（`schema_check`、示例生成与字段树天然忽略 `x-` 键），UI 展示标准引用 URI `#/components/schemas/<名称>`。接口 Body 与参考响应绑定后 `SchemaTreeEditor` 进入 `readonly`（`ro` 样式）只读模式，附 `编辑模型 / 立即同步 / 转为本地快照` 操作条。`docs_c::save_data_model` 保存模型即同步所有绑定接口的 `design_params.body_schema` 与运行 `body`（只补缺失示例字段不覆盖已填值）以及绑定参考响应的 `schema_json` 与 `body`；`delete_data_model` 自动清理引用标记把快照留给引用方。模型 Tab 新增「引用与自动同步」面板，点击条目经 `app.openModelReference` 直达接口设计对应 Body / 参考响应位置；从 `ModelsPage` / `InterfaceDoc` 保存或删除模型也会触发统一前端内存刷新。
- [x] **IP+端口分离组合路由（`EnvStack.hostCompose` / `gatewayPort` / `defaultDirectPort` / `servicePorts` / `sidecarAddr`）**：`vars::compose_channel_base_url` + `apply_channel_base_url_for_url` 按请求 URL 逐请求计算 `baseUrl`（网关=环境IP:网关端口；直连=环境IP:按路径关键字匹配的服务端口，最长关键字优先，兜底直连端口；边车=边车地址支持 `{{host}}` 模板；IP 取 `host` 变量或原 `baseUrl` 主机部分），接入 `prepare_request`、`run_request`、`runner`、集合批量运行与 `resolve_request_url`；前端 `routeVars` 与 `channelCompose.ts` 让只读前置前缀、实际地址预览与真实请求一致。顶栏开关与网关端口/边车快捷编辑、管理弹窗专属规则表 + 一键示例 + 三通道实时预览全部落地。
- [x] **点击前缀 URL 多关键词搜索指定前置（`PrefixSearchModal` + `prefixSearch.ts` + `baseUrlOverride`）**：点 URL 行前缀标签弹搜索弹窗，输入 `sit 库存` 或 `uat，8918`（空格/逗号分隔 AND 匹配，支持中文名/模糊服务名/IP/精确端口/通道词）自动筛选环境×通道×服务组合出的候选 URL，支持快捷 chips、方向键+回车、手动输入 URL 兜底；选中写入 `designParams.baseUrlOverride`（用例写入 `RequestOverride.baseUrlOverride`）立即保存，仅作用于当前接口/用例并覆盖组合通道端口计算，不影响全局环境；支持一键恢复跟随环境/通道，或点行尾「全局」切换项目全局环境与入口。Rust **176/176**，`pnpm check` 0/0，真实多 IP 多端口 HTTP E2E 全过（截图 `52`–`55`）。
- [x] **左上角环境下拉再简化与配置页单页对齐**：下拉只保留「1. 环境 IP（直选 + 常驻 IP/名称输入框添加）」与「2. 请求怎么走（默认/网关/直连/边车四格分段，选通道自动开 `hostCompose`）」，差异覆盖与旧静态映射收进默认折叠「高级」。配置页移除双页签，改为同一页左右两栏（左：环境 IP 名称+IP 行内直改自动保存；右：网关/边车/兜底端口 + 服务多关键词匹配表直改与实时地址预览），顶部内置关键词试搜框（搜出匹配 URL 后一键全局切或「仅此接口用」），差异覆盖与原始 KV 收底部折叠区。截图 `56`–`58`，E2E 全过。

---

## 2027-01-01 优化收尾批次（多窗口 / 快捷键 / 亮色回归 / 自测回填 / 引用复用 / 变更记录）

> 在 P1/P2 优化批次（历史筛选分页与收藏夹、备份恢复与全量迁移、`.pulse` v3、CSP 与敏感信息脱敏、加密导出、离线安装器配置、内置 QuickJS 脚本引擎、智能 Mock 数据生成、OpenAPI 保真、目录级鉴权/脚本继承与 JWT、SSE/WebSocket 实时调试、场景控制流、SOCKS5/代理与证书）基础上完成本批收尾。schema 升至 **v13**（25 张表：新增 `interface_changes` 表、`response_examples.common_ref` 列与 `history.resolved_request_json` 列），Tauri 命令 **139 个**，Rust 单测 **221/221** 通过，`pnpm check` 0 errors / 0 warnings，`pnpm build` 与调试版构建通过，真实 WebView2 CDP 冒烟全部通过且 0 console errors / 0 exceptions。

- [x] **快捷键自定义**（`shortcuts.ts` + `ShortcutSettings.svelte`）：9 个动作（命令面板、发送、保存、下一个/上一个标签、新建快捷请求、关闭标签、设置、实时调试）支持点击「录制」后按新组合键覆盖，冲突自动交换、单项/全部恢复默认；持久化在 `pulse.shortcuts.v1`，App 全局按键分发与状态栏提示随当前绑定实时变化。
- [x] **多窗口 / 标签拖出**（`open_popout_window` + `TabBar` + store popout 模式）：标签右键「在新窗口打开」或拖出标签栏到窗口外成为独立窗口（`popout-*` 窗口能力）；打开前保存接口草稿与单标签快照 `pulse.popout.<key>`，独立窗口恢复同一标签与当前视图（运行/文档/设计/变更），主窗口关闭该标签且不覆盖主标签持久化；命令使用 `async` 避免 Windows 主线程死锁，debug CDP 下继承相同 WebView2 浏览器参数避免多 WebView 创建报 `0x8007139F`。
- [x] **亮色主题逐色回归**：编写程序化对比度审计逐项检查亮色 × iris / cyan / emerald / amber / rose 的正文、辅助文字、按钮、语义色、语法高亮与强调色组合（最终 5 种主题色全部 0 项不达标）；调整 `--text-faint`、`--ok`、`--accent-*` 各主题色、`--accent-2/3`、`--syn-comment` 等令牌，并补充自测表格 P0–P3/状态标签、TabBar 用例/模型色、工具分组色、环境/通道标签、Select 下拉色调、用例分类标签、接口设计状态色等亮色组件覆盖。
- [x] **自测报告「整套测试计划一键导入」**（`SelftestPlanImportModal.svelte` + `import_selftest_from_run`）：选择一次测试计划执行报告整套成组导入，支持仅导入未通过项、跳过报告中已存在用例/接口，预览预计导入项与按目录分组；导入后按接口所属目录自动分类，绑定用例/接口并带入 HTTP 状态、耗时、断言结果、提取变量与响应证据（含跨项目拒绝与去重单测）。
- [x] **公共响应引用复用**（`docs_c.rs` + `InterfaceDesign` / `InterfaceDoc` / `ModelsPage`）：参考响应绑定公共响应（`response_examples.common_ref`），修改公共响应级联同步所有引用方的状态码 / Content-Type / 报文并清空过期字段结构；支持反查引用清单（`list_common_response_refs`）、引用方式批量挂载到接口、绑定后只读保护与解除引用；删除公共响应时解除引用并保留当前快照。
- [x] **接口变更记录**（`changelog.rs` + `InterfaceChanges.svelte`）：保存/删除/移动接口时记录字段级差异（名称、方法、路径、目录、参数、请求头、Body、认证、设计参数、超时等）；认证配置与敏感请求头自动脱敏，无变化保存不产生记录；接口标签栏新增「变更」视图，支持当前接口/项目全部接口切换与字段差异前后对比。
- [x] **HTML / Markdown 回填导入**（`selftest.rs` + `SelfTestPage` / `selftestReview.ts`）：HTML 导出内嵌隐藏 JSON（转义 `</script>`、包含截图 data URL）；「导出 Markdown」附隐藏 base64 回填注释（复制 PR 摘要保持精简）；「回填导入」将导出的 HTML/Markdown 还原为新的「（回填）」报告，HTML 跨机器恢复截图、Markdown 同机保留原截图引用，自动清理已失效的用例/接口绑定并提示数量。
- [x] **数据模型 Mock 动态值与接口入参生成增强（2027-01-01 增补）**：数据模型「Mock / 示例」列支持输入固定字符串或点击下拉选择 24 种动态变量（UUID / 整数 / 小数 / 布尔 / 随机字符串 / 姓名 / 手机号 / 邮箱 / 身份证 / 地址 / 城市 / 公司 / URL / IP / 域名 / 日期时间 / 颜色等，统一 `{{$...}}` token）；示例预览按动态变量随机生成并支持「换一批」；接口设计示例值支持同一选择器；「自动生成填入运行 Body」新增四种策略弹窗（优先示例值 / 优先默认值 / Mock 随机值 / 仅字段名）与实时预览；运行 Body 工具栏新增「自动生成」主按钮 + 下拉（主按钮按当前保存策略直接生成，下拉含「自动生成设置」与「当前：策略名」）与「动态值」面板（四分类：读取变量 / 数据生成器 / 固定值 / 自定义表达式，二级列表 + 返回，光标处插入 / 未定位时追加到末尾）；Rust 端内置变量补齐 `$email` / `$name` / `$phone` / `$address` / `$city` / `$company` / `$url` / `$ip` / `$domain` / `$idCard` / `$datetime` / `$time` / `$word` / `$sentence` / `$integer` / `$boolean` 等 Faker 类型变量；设置 → 请求新增「支持带注释的 JSON」开关（JSONC 高亮、格式化忽略注释、发送前自动移除注释，覆盖发送 / 用例 / 测试计划 / 场景 / cURL 与代码生成）。
- [x] **动态变量「本次实际值」预览与历史实际快照（2027-01-02 增补，v0.1.2）**：`ResponsePayload` 新增 `requestUrl` / `requestBody` / `requestBodyTruncated` / `requestBodySize` / `requestBodyBinary`（`http::capture_request_body` 按字符边界截断至 64 KB，二进制体只记大小），响应区「实际请求」页签完整展示本次解析后的请求地址（含重定向后最终地址）、实际请求头与实际请求体（复制按钮）；`history` 表新增 `resolved_request_json`（schema **v13**，`HistoryResolved`：解析后 URL / 最终地址 / 脱敏请求头 / 请求体文本，Authorization / Cookie / Token / Password / 签名等敏感头统一脱敏为 `Bearer ***` / `***`），`HistoryItem.resolved` 随列表返回，右侧历史项新增眼睛按钮打开「本次实际发送」弹窗查看真实值与复制请求体；历史模板与重发语义不变（重发仍重新生成动态值）。版本升至 **0.1.2**。
- [ ] 剩余可选项：`.pulse` 导出包口令加密在导入/导出界面统一入口、文档单独导出、MyBatis `<foreach>` 动态 IN 参数展开优化。

---

## M7 收尾与发布 1.0（W11–W12）

### W11 体验补齐

- [ ] 中英文 i18n：文案抽取为词条（`src/lib/i18n/`），语言设置持久化，默认跟随系统语言，覆盖菜单 / 按钮 / 提示 / Toast / 后端错误码文案（后端错误改为错误码 + 参数，前端翻译）。
- [ ] 完整命令面板（Ctrl+K）：接口 / 目录 / 命令（切换环境、新建接口、切换主题、导入导出）统一搜索执行。
- [ ] 界面细节收尾：分屏布局快捷键与更多面板折叠状态持久化（响应区上下/左右分屏与宽度拖拽已在 W5 完成）。
- [x] 快捷键自定义：设置页列出默认快捷键并允许录制覆盖（已完成，见上方 2027-01-01 批次）。
- [x] 多窗口 / 标签拖出与亮色主题逐色回归（已完成，见上方 2027-01-01 批次）。
- [ ] 可选项目文件加密：`.pulse` 导出包口令加密（见决策 D7；加密导出底座已实现，导出入口待统一）。

### W12 性能与发布

- [ ] 性能专项：10 MB JSON、1 万条历史、1,000 接口树三项基准脚本化，记录耗时并回归。
- [ ] 全量 GUI 冒烟清单（覆盖 M1–M6 所有新入口）。
- [ ] `pnpm tauri build` 产出 NSIS 安装包，干净环境安装验证；更新 `README.md` 与版本号 1.0.0。
- [ ] 发布说明与已知限制清单。

---

## 1.1+ Backlog（P1 剩余与 P2）

| 顺序 | 项目 | 对应清单 | 说明 |
| --- | --- | --- | --- |
| 1 | 接口文档化（**核心闭环完成：Phase C + 2027-01-01**） | 三（P1） | 已做：状态 / 标签 / 责任人、Markdown 说明与文档视图、响应示例 CRUD、数据模型 JSON Schema 与 `$ref` 跨接口引用级联、公共响应 CRUD 与引用复用（级联同步/反查/引用挂载）、目录级 Auth 继承与 JWT 鉴权、接口变更记录（字段级 diff + 脱敏 + 变更视图）。未做：文档单独导出、接口回收站 |
| 2 | 前后置脚本（**完成：离线引擎 + 公共脚本库**） | 六（P1） | 已做：接口前置 / 后置脚本、内置 QuickJS（rquickjs）离线引擎 8 秒超时（`PULSE_SCRIPT_ENGINE=node` 可切回 Node worker 池）、`pm.*` API、`crypto`（MD5/HMAC/AES 等）、写回环境 / 全局变量、日志、项目公共脚本库前置拼接。未做：数据库操作步骤（SQL/Redis）、自定义函数共享 |
| 3 | 本地 Mock 服务（**核心完成：Phase D + 智能生成**） | 七（P1） | 已做：仅本机 HTTP Mock、规则 CRUD、方法 / 路径 / 查询串 / 请求头匹配、延迟、自定义状态 / 头 / 模板响应、请求日志、智能数据生成（固定值 / 枚举 / 自增序列 / 随机 / Faker / 时间 / UUID / 模板）与脚本模式（`request` / `faker()` / `seq()`）及预览。未做：HTTPS / WebSocket Mock、有状态场景、期望优先级、规则导入导出 |
| 4 | 高级协议 | 十（P2） | 已做：SSE / WebSocket 实时调试（`实时` 模块 + 更多场景下的流式请求支持）。未做：Socket.IO、gRPC、Dubbo |
| 5 | 压测 | 十一（P2） | 并发 / QPS / 分位值 / 趋势曲线（未做） |
| 6 | 扩展能力 | 十四（P2） | 已做：代码生成（cURL / fetch / axios / Python）、无界面 CLI（`pulse.exe run`）、收藏夹、备份恢复与全量迁移包、SOCKS5 代理与客户端证书、`.pulse` v3。未做：响应对比、抓包代理、插件系统、数据库直连、本地模型 BYOK（默认关闭）、MCP 客户端 |

## 待确认的技术决策

| 编号 | 问题 | 建议默认 | 影响里程碑 | 最晚决定 |
| --- | --- | --- | --- | --- |
| D1 | 耗时拆解（DNS / 建连 / SSL）实现路径 | 先做 1 天 spike：自定义 reqwest connector 打点；不可行则回退仅 TTFB / 总耗时 | M3 W5 | W4 末 |
| D2 | HMAC 签名规则 | 默认提供「密钥 + 待签名字符串模板（支持 `{{method}} {{path}} {{timestamp}} {{body}}`）+ 算法（HMAC-SHA256）+ 输出位置」通用模板；不内置 AWS SigV4 | M2 W3 | W2 末 |
| D3 | 清单「集合变量」映射 | 映射为目录级变量（就近目录优先），项目整体即集合 | M4 W7 | W6 末 |
| D4 | OAuth 2.0 授权码流程 | 本地回环 `127.0.0.1` 随机端口 + PKCE + 打开系统浏览器，不支持隐式模式 | M2 W3 | W2 末 |
| D5 | raw 编辑区语法高亮 | 按需懒加载 CodeMirror 6（仅 json / xml / javascript）；体积超预期则退回自研轻量高亮层 | M2 W4 | W3 末 |
| D6 | 增量导入默认冲突策略 | 默认「跳过」，可选「覆盖」「新建副本」；匹配键 method + path | M5 W8 | W7 末 |
| D7 | 「可选项目文件加密」范围 | 先做 `.pulse` 导出包口令加密（AES-256-GCM + Argon2）；SQLCipher 整库加密放到 1.1 可选项 | M7 W11 | W10 末 |
| D8 | 数据目录自定义后的迁移方式 | 复制到新目录 + 备份旧文件 + 提示重启；不做自动删除 | M4 W7 | W6 末 |
| D9 | 后端错误文案 i18n | 错误改为错误码 + 参数结构，由前端翻译；过渡期保留中文字符串 | M7 W11 | W10 末 |

---

## Apifox 2.8.59 对标审计与追赶优先级（2026-12-28）

完整对比与逐页差距见 [docs/APIFOX_GAP.md](./docs/APIFOX_GAP.md)。分阶段追赶顺序（与原 W5–W12 对应，估算按 1 人全职）：

| 阶段 | 内容 | 对应原计划 | 估算 |
| --- | --- | --- | --- |
| Phase A 快速止血 | 复制 cURL/URL、请求设置（超时/重定向/SSL）、响应复制/保存/搜索/大小明细、JSON 节点复制、历史筛选/重发/复制 cURL/另存接口、亮暗主题/主题色/字号 | W5 前置 + W6/W7 部分提前 | 1–2 天 |
| Phase B 页面框架 | 多标签工作区、快捷请求、响应区多标签（预览/ Cookie / 实际请求）、上下/左右分屏拖拽、KV 表格批量编辑、CodeMirror 搜索/补全、接口「文档/设计/运行」页签骨架 | W5–W6 增补 | 1–2 周 |
| Phase C 变量/设置/设计/导入导出 | 四级变量 + 嵌套 + 全局参数；设置中心（外观/网络/证书/代理/备份/语言）；接口元数据与 Markdown 文档、响应示例、公共响应、目录 Auth 继承、JWT；数据模型 JSON Schema；导入 cURL/Postman/OpenAPI/Apifox/YApi/Insomnia/JMeter/JSON Schema/Proto 与导出 OpenAPI/Postman/Markdown/HTML | W7–W8 扩展 | 3–4 周 |
| Phase D 测试/脚本/Mock | 单接口用例、断言引擎、变量提取、套件/场景、测试数据、测试报告、CI/CLI、定时任务；前后置脚本（rquickjs 沙箱）与公共脚本库；本地 Mock 服务（期望/模板/延迟/Faker） | W9–W10 + 1.1+ Backlog 1–3 | 4–6 周 |
| Phase E 协议与高阶 | WebSocket/SSE → Socket.IO → gRPC → Dubbo → TCP/Webhook/MCP；性能测试、数据库连接与操作、代码生成、IDEA 插件、回收站、可选本地模型 BYOK | 1.1+ Backlog 4–6 | 按需 |

**对标审计结论的保留项**：纯本地离线与零遥测、Tauri 轻量体积、Rust SIMD 大 JSON / 大响应落盘 / 取消令牌 / 并发批量、Path 参数写回、URL 历史联想、预设 Header、CodeMirror 懒加载、液态玻璃视觉与单屏专注布局。

**Phase C+D 进展（2026-12-28）**：上表 Phase C 的变量 / 公共参数 / 设置中心（网络代理、CA、客户端证书、备份）/ 响应示例 / 数据模型 / 公共响应 / cURL·Postman·OpenAPI·Apifox·YApi 导入与 OpenAPI·Postman·Markdown·HTML 导出，以及 Phase D 的用例 / 断言 / 提取 / 测试计划 / 报告 / 前后置脚本 / 本地 Mock 已落地（详见 W7–W10 勾选项）；JWT、目录级 Auth 继承、语言 i18n、数据目录迁移与恢复、SOCKS 代理、CI/CLI、定时任务与压测等仍未做，Phase E 协议与高阶能力保持按需规划。

**追赶 Apifox（2026-12-29 起）**：按「模块化导航 → 接口资产闭环 → 调试效率 → 测试深度 → Mock 智能 → 设置 → 协议」推进。第 1 步已完成：左侧模块栏（概览 / 接口 / 测试 / Mock / 模型 / 设置）把测试中心、本地 Mock 与设置中心从弹层提升为一级模块页，新增项目概览页与数据模型 / 公共响应管理页（列表 + 编辑器 + JSON 校验）。第 2 步已完成：响应示例可从数据模型生成示例或从公共响应导入，公共响应可批量挂载到所选接口，响应面板新增基于数据模型的 Schema 校验（Rust 子集校验，8 项单测）。接口与模型之间目前是「生成 / 导入」式关联，尚未建立强引用（模型改动不会自动同步到已生成的示例）。第 3 步已完成：生成代码（cURL / fetch / axios / Python）、保存为用例、脚本 Console、连接耗时拆解（DNS / TCP / TLS 预探测）。耗时拆解为预探测值，与实际请求（连接复用、HTTP/2）可能存在差异；仅在未使用代理时提供，证书校验失败时不提供 TLS 阶段。第 4 步已完成（2026-12-29，详见上方 M6b）：测试场景、CSV 测试数据集与数据驱动迭代、本地定时套件与后台调度器、公共脚本库、JUnit XML 报告导出与无界面 CI CLI（`pulse.exe run`）；schema 升至 v5，96 个 Tauri 命令，Rust 单测 152/152 通过，`pnpm check` 0 error / 0 warning。

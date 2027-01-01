// 工具箱目录与元数据（纯 TS，无运行时依赖）

export type ToolGroupId = "encode" | "crypto" | "time" | "text" | "ops";
export type ToolRole = "后端" | "前端" | "运维";

export type ToolId =
  | "base64" | "url" | "hex" | "unicode" | "html-entity" | "gzip"
  | "hash" | "jwt" | "aes" | "uuid-pwd"
  | "timestamp" | "cron"
  | "diff" | "regex" | "query-header" | "props-yaml" | "json"
  | "subnet" | "mybatis" | "xml";

export interface ToolMeta {
  id: ToolId;
  name: string;
  en: string;
  desc: string;
  icon: string;
  group: ToolGroupId;
  roles: ToolRole[];
  keywords: string[];
}

export const TOOL_GROUPS: { id: ToolGroupId; name: string; hint: string }[] = [
  { id: "encode", name: "编码与解码", hint: "Base64 / URL / Hex / Unicode / Gzip" },
  { id: "crypto", name: "加密与身份认证", hint: "哈希 / JWT / AES / UUID" },
  { id: "time", name: "时间与任务调度", hint: "时间戳 / Cron 表达式" },
  { id: "text", name: "文本与数据转换", hint: "Diff / 正则 / 配置互转" },
  { id: "ops", name: "网络与后端运维", hint: "IP 子网 / SQL / XML" },
];

export const ALL_ROLES: ToolRole[] = ["后端", "前端", "运维"];

export const TOOLS: ToolMeta[] = [
  // ===== 编码与解码 =====
  {
    id: "base64", name: "Base64 编解码", en: "Base64", icon: "layers", group: "encode",
    desc: "支持中文 UTF-8、URL-safe Base64 自动兼容；解码图片类 Base64 可直接预览图像，二进制数据自动转 Hex 展示。",
    roles: ["后端", "前端", "运维"], keywords: ["b64", "base64url", "图片", "image", "编码", "解码"],
  },
  {
    id: "url", name: "URL 编码解码", en: "URL Encode", icon: "link", group: "encode",
    desc: "encodeURIComponent / encodeURI / 表单编码，支持循环多次解码——日志里嵌套多层编码的回调地址一键还原。",
    roles: ["后端", "前端", "运维"], keywords: ["urlencode", "uri", "percent", "百分号", "转码"],
  },
  {
    id: "hex", name: "Hex 十六进制", en: "Hex", icon: "hash", group: "encode",
    desc: "UTF-8 文本与十六进制互转，支持空格/0x 分隔输入、大小写输出，常用于协议、哈希与抓包分析。",
    roles: ["后端", "运维", "前端"], keywords: ["16进制", "hex", "字节", "byte"],
  },
  {
    id: "unicode", name: "Unicode 转义", en: "Unicode", icon: "braces", group: "encode",
    desc: "\\uXXXX 转义序列与中文/Emoji 互转，自动还原 UTF-16 代理对（如 Emoji 表情），支持 JSON 字符串语境。",
    roles: ["前端", "后端"], keywords: ["中文转义", "emoji", "汉字", "ascii"],
  },
  {
    id: "html-entity", name: "HTML 实体转义", en: "HTML Entity", icon: "code", group: "encode",
    desc: "HTML 特殊字符转义与实体反转义（含常用命名实体与 &#123; / &#x...; 数值实体），防 XSS 或解析抓包页面。",
    roles: ["前端", "后端"], keywords: ["entity", "xss", "转义", "尖括号", "lt", "gt"],
  },
  {
    id: "gzip", name: "Gzip 压缩解压", en: "Gzip", icon: "collapse", group: "encode",
    desc: "使用内置原生压缩流离线处理 Gzip（兼容 deflate），支持文本压缩为 Base64 或解压 Base64 报文/日志。",
    roles: ["运维", "后端", "前端"], keywords: ["压缩", "解压", "deflate", "解压缩", "HTTP body"],
  },
  // ===== 加密与身份认证 =====
  {
    id: "hash", name: "哈希与 HMAC 摘要", en: "Hash / HMAC", icon: "hash", group: "crypto",
    desc: "MD5 / SHA-1 / SHA-256 / SHA-384 / SHA-512 及带密钥 HMAC 签名，输出 Hex（大小写）或 Base64，纯本地计算。",
    roles: ["后端", "前端", "运维"], keywords: ["md5", "sha256", "sha1", "sha512", "hmac", "摘要", "签名"],
  },
  {
    id: "jwt", name: "JWT 解析与验签", en: "JWT Debugger", icon: "key", group: "crypto",
    desc: "粘贴 Token 即时解析 Header / Payload，自动识别 exp / iat / nbf 转为可读时间并判断是否过期，支持 HS256/384/512 密钥验签。",
    roles: ["后端", "前端"], keywords: ["token", "jwt", "令牌", "登录", "bearer", "验签"],
  },
  {
    id: "aes", name: "AES 对称加解密", en: "AES Encrypt", icon: "lock", group: "crypto",
    desc: "支持 ECB / CBC / GCM 模式与 PKCS7 填充，密钥与 IV 支持 UTF-8 / Hex / Base64，密文支持 Base64 / Hex，兼容 Java/Node 联调。",
    roles: ["后端", "前端"], keywords: ["aes", "加解密", "ecb", "cbc", "gcm", "pkcs7", "加密"],
  },
  {
    id: "uuid-pwd", name: "UUID 与随机密码", en: "UUID / Password", icon: "shield", group: "crypto",
    desc: "批量生成 UUID v4（大小写、去横线可选）与密码学安全随机密码/密钥，支持字符集开关与强度评估。",
    roles: ["后端", "运维", "前端"], keywords: ["uuid", "guid", "密码", "password", "随机", "token", "secret"],
  },
  // ===== 时间与任务调度 =====
  {
    id: "timestamp", name: "时间戳与日期转换", en: "Timestamp", icon: "clock", group: "time",
    desc: "秒/毫秒时间戳与日期互转，同时展示本地时间、北京时间、ISO UTC、RFC 时间与相对时间，支持 ±N 时间偏移。",
    roles: ["后端", "运维", "前端"], keywords: ["unix", "epoch", "时间", "日期", "毫秒", "秒", "beijing"],
  },
  {
    id: "cron", name: "Cron 表达式解析", en: "Cron Parser", icon: "timer", group: "time",
    desc: "兼容 Linux crontab（5 段）与 Spring/Quartz（6/7 段），生成中文执行说明并列出未来 5 次触发时间。",
    roles: ["运维", "后端"], keywords: ["crontab", "定时任务", "调度", "spring", "quartz", "scheduled"],
  },
  // ===== 文本与数据转换 =====
  {
    id: "diff", name: "文本 / JSON 差异对比", en: "Text Diff", icon: "columns", group: "text",
    desc: "双栏对比两段配置、代码或 JSON 报文，行级红绿高亮新增与删除，支持 JSON 自动格式化后对比与折叠未变更行。",
    roles: ["后端", "前端", "运维"], keywords: ["compare", "diff", "对比", "差异", "配置对比"],
  },
  {
    id: "regex", name: "正则表达式测试", en: "Regex Tester", icon: "search", group: "text",
    desc: "实时高亮所有匹配、列出捕获分组、预览字符串替换结果，内置日志提取/IP/手机号等常用正则速查。",
    roles: ["后端", "前端", "运维"], keywords: ["regexp", "正则", "匹配", "提取", "日志"],
  },
  {
    id: "query-header", name: "Query 与 Header 互转", en: "Query / Headers", icon: "table", group: "text",
    desc: "完整 URL 或 QueryString 与 JSON 互转；粘贴原始 HTTP 请求头一键转 JSON、cURL -H 参数或 Markdown 接口文档表格。",
    roles: ["后端", "前端"], keywords: ["query", "params", "headers", "请求头", "参数", "curl"],
  },
  {
    id: "props-yaml", name: "Properties ↔ YAML", en: "Properties / YAML", icon: "file", group: "text",
    desc: "SpringBoot 配置文件 application.properties 与 application.yml 双向互转，自动保留层级结构与字符串引号规则。",
    roles: ["后端"], keywords: ["yaml", "yml", "properties", "springboot", "配置"],
  },
  {
    id: "json", name: "JSON 容错处理", en: "JSON Toolkit", icon: "braces", group: "text",
    desc: "从中文日志、混杂文本中提取并修复非标准 JSON（缺引号/括号/逗号、单引号、尾逗号、Python 布尔等），格式化/压缩/转义。",
    roles: ["后端", "前端"], keywords: ["json", "格式化", "修复", "压缩", "转义"],
  },
  // ===== 网络与后端运维 =====
  {
    id: "subnet", name: "IPv4 子网计算器", en: "IP Subnet", icon: "globe", group: "ops",
    desc: "计算 CIDR 对应的网络地址、广播地址、子网掩码、反掩码、可用 IP 范围与数量，识别私有/公网地址并检测 IP 是否属于该子网。",
    roles: ["运维", "后端"], keywords: ["ip", "cidr", "子网", "掩码", "反掩码", "网段", "网络"],
  },
  {
    id: "mybatis", name: "MyBatis SQL 还原", en: "MyBatis SQL", icon: "database", group: "ops",
    desc: "解析 MyBatis 控制台 Preparing / Parameters 日志，把 ? 回填为可直接粘贴执行的真实 SQL，兼容特殊字符与空参数。",
    roles: ["后端"], keywords: ["sql", "mybatis", "日志", "mapper", "jdbc", "数据库"],
  },
  {
    id: "xml", name: "XML 处理", en: "XML Tools", icon: "code", group: "ops",
    desc: "XML 格式化、压缩、合法性校验与 XML ↔ JSON 互转、特殊字符转义，适合 WebService / 支付报文 / 接口报文处理。",
    roles: ["后端", "运维"], keywords: ["xml", "webservice", "soap", "格式化", "报文"],
  },
];

export const DEFAULT_TOOL_ID: ToolId = "jwt";

export function filterTools(query: string, role: ToolRole | "全部"): ToolMeta[] {
  const q = query.trim().toLowerCase();
  const tokens = q.split(/[\s,，]+/).filter(Boolean);
  return TOOLS.filter((t) => {
    if (role !== "全部" && !t.roles.includes(role)) return false;
    if (!tokens.length) return true;
    const hay = [t.name, t.en, t.desc, ...t.keywords, ...t.roles].join(" ").toLowerCase();
    return tokens.every((tok) => hay.includes(tok));
  });
}

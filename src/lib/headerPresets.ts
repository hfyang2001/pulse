export interface HeaderPreset {
  key: string;
  value: string;
  /** 该 Header 的推荐值候选（在 Value 输入框自动提示） */
  values?: string[];
  desc?: string;
}

/** 通用 + SpringBoot / Spring Cloud 网关 / 多租户 / 多渠道常用请求头预设（供 Header 智能提示与一键添加共用）。 */
export const HEADER_PRESETS: HeaderPreset[] = [
  {
    key: "Content-Type",
    value: "application/json",
    values: [
      "application/json",
      "application/json;charset=UTF-8",
      "application/x-www-form-urlencoded",
      "multipart/form-data",
      "text/plain",
      "application/xml",
      "text/html",
    ],
    desc: "请求体格式",
  },
  {
    key: "Accept",
    value: "application/json",
    values: ["application/json", "*/*", "text/event-stream", "text/plain", "application/xml"],
    desc: "期望的响应格式（text/event-stream 用于 SSE）",
  },
  {
    key: "Authorization",
    value: "Bearer {{token}}",
    values: ["Bearer {{token}}", "Bearer ", "{{token}}", "Basic "],
    desc: "认证令牌，Spring Security OAuth2 常用 Bearer",
  },
  {
    key: "tenant-id",
    value: "{{tenantId}}",
    values: ["{{tenantId}}", "1", "0"],
    desc: "多租户租户 ID（RuoYi-Cloud / SpringBlade）",
  },
  {
    key: "Tenant-Id",
    value: "{{tenantId}}",
    values: ["{{tenantId}}", "1"],
    desc: "多租户租户 ID（大小写变体）",
  },
  {
    key: "X-Tenant-Id",
    value: "{{tenantId}}",
    values: ["{{tenantId}}", "1"],
    desc: "多租户租户 ID（网关透传常见命名）",
  },
  {
    key: "X-Access-Token",
    value: "{{token}}",
    values: ["{{token}}", "Bearer {{token}}"],
    desc: "JeecgBoot 等框架常用 Token 请求头",
  },
  {
    key: "satoken",
    value: "{{token}}",
    values: ["{{token}}"],
    desc: "Sa-Token 默认 Token 请求头名",
  },
  {
    key: "Blade-Auth",
    value: "bearer {{token}}",
    values: ["bearer {{token}}", "{{token}}"],
    desc: "SpringBlade 认证头（注意小写 bearer）",
  },
  {
    key: "token",
    value: "{{token}}",
    values: ["{{token}}"],
    desc: "自定义 Token 请求头",
  },
  {
    key: "X-Channel",
    value: "{{channel}}",
    values: ["{{channel}}", "wechat", "miniapp", "app", "ios", "android", "h5", "pc", "openapi"],
    desc: "业务渠道标识（区分小程序 / App / H5 / 开放接口）",
  },
  {
    key: "channel",
    value: "{{channel}}",
    values: ["{{channel}}", "wechat", "app", "h5", "pc", "openapi"],
    desc: "渠道标识（简写头名）",
  },
  {
    key: "X-Trace-Id",
    value: "{{$uuid}}",
    values: ["{{$uuid}}", "{{traceId}}"],
    desc: "全链路追踪 ID（SkyWalking / Sleuth）",
  },
  {
    key: "X-Request-Id",
    value: "{{$uuid}}",
    values: ["{{$uuid}}"],
    desc: "请求唯一标识（网关日志串联）",
  },
  {
    key: "X-Timestamp",
    value: "{{$timestamp}}",
    values: ["{{$timestamp}}", "{{timestamp}}"],
    desc: "毫秒时间戳（签名防重放）",
  },
  {
    key: "X-Nonce",
    value: "{{$randomInt}}",
    values: ["{{$randomInt}}"],
    desc: "随机数（签名防重放）",
  },
  {
    key: "X-Sign",
    value: "{{sign}}",
    values: ["{{sign}}"],
    desc: "接口签名（配合前置签名脚本生成）",
  },
  {
    key: "appKey",
    value: "{{appKey}}",
    values: ["{{appKey}}"],
    desc: "开放平台接入方 AppKey",
  },
  {
    key: "X-App-Key",
    value: "{{appKey}}",
    values: ["{{appKey}}"],
    desc: "开放平台 AppKey（横线命名）",
  },
  {
    key: "X-Env",
    value: "sit",
    values: ["sit", "uat", "dev"],
    desc: "自定义环境路由标记（配合网关灰度规则）",
  },
  {
    key: "X-Requested-With",
    value: "XMLHttpRequest",
    values: ["XMLHttpRequest"],
    desc: "标记 AJAX 请求（Shiro / Spring Security 区分跳转与 401）",
  },
  {
    key: "Cache-Control",
    value: "no-cache",
    values: ["no-cache", "no-store", "max-age=0"],
    desc: "缓存控制",
  },
  {
    key: "Accept-Language",
    value: "zh-CN",
    values: ["zh-CN", "zh-CN,zh;q=0.9", "en-US,en;q=0.9"],
    desc: "多语言国际化（Spring MessageSource）",
  },
  {
    key: "Origin",
    value: "http://localhost:8080",
    desc: "跨域来源（网关 CORS 联调）",
  },
  {
    key: "Referer",
    value: "http://localhost:8080/",
    desc: "来源页面（防盗链校验联调）",
  },
  {
    key: "User-Agent",
    value: "Mozilla/5.0 (Windows NT 10.0; Win64; x64) Pulse/0.1",
    values: ["Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X) MicroMessenger/8.0", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) Pulse/0.1"],
    desc: "客户端 UA（模拟微信内置浏览器 / App WebView）",
  },
  {
    key: "Cookie",
    value: "JSESSIONID={{sessionId}}",
    values: ["JSESSIONID={{sessionId}}", "{{sessionCookie}}"],
    desc: "Session Cookie（Tomcat 默认 JSESSIONID）",
  },
  {
    key: "Host",
    value: "",
    desc: "自定义 Host 头（虚拟主机 / 网关路由测试）",
  },
  {
    key: "X-Forwarded-For",
    value: "127.0.0.1",
    values: ["127.0.0.1", "10.0.0.1"],
    desc: "模拟客户端真实 IP（限流/IP 白名单联调）",
  },
  {
    key: "X-Real-IP",
    value: "127.0.0.1",
    values: ["127.0.0.1"],
    desc: "模拟 Nginx 透传真实 IP",
  },
  {
    key: "Accept-Encoding",
    value: "gzip",
    values: ["gzip, deflate", "identity", "gzip"],
    desc: "压缩编码（测流式/原始字节可设 identity）",
  },
  {
    key: "Connection",
    value: "keep-alive",
    values: ["keep-alive", "close"],
    desc: "连接复用控制",
  },
  {
    key: "If-None-Match",
    value: "",
    desc: "ETag 协商缓存校验（返回 304）",
  },
  {
    key: "If-Modified-Since",
    value: "",
    desc: "Last-Modified 协商缓存校验",
  },
  {
    key: "Range",
    value: "bytes=0-1023",
    values: ["bytes=0-1023", "bytes=0-"],
    desc: "断点续传 / 文件分片下载",
  },
];

/** 顶栏「预设 Header」快捷菜单使用的精简子集（含 SpringBoot 常用项）。 */
export const QUICK_HEADER_PRESETS: Array<{ key: string; value: string }> = [
  { key: "Content-Type", value: "application/json" },
  { key: "Accept", value: "application/json" },
  { key: "Authorization", value: "Bearer {{token}}" },
  { key: "tenant-id", value: "{{tenantId}}" },
  { key: "X-Channel", value: "{{channel}}" },
  { key: "X-Trace-Id", value: "{{$uuid}}" },
  { key: "X-Timestamp", value: "{{$timestamp}}" },
  { key: "X-Requested-With", value: "XMLHttpRequest" },
  { key: "Cache-Control", value: "no-cache" },
  { key: "Accept-Language", value: "zh-CN" },
  { key: "Origin", value: "http://localhost:8080" },
  { key: "Cookie", value: "JSESSIONID={{sessionId}}" },
];

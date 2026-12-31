export interface ScriptSnippet {
  id: string;
  title: string;
  category: string;
  stage: "pre" | "post";
  summary: string;
  code: string;
}

/**
 * SpringBoot 项目常用前置 / 后置脚本模板。
 * 注意：脚本源码不会预先做 {{}} 替换，变量统一通过 pm.variables.get / pm.environment.get 读取。
 * 沙箱支持：pm.* API（含 headers.upsert / setHeader / updateBody）、crypto（node:crypto）、Buffer、btoa、atob。
 */
export const SCRIPT_SNIPPETS: ScriptSnippet[] = [
  // ---------------- 前置脚本 ----------------
  {
    id: "pre-bearer-token",
    title: "Bearer Token 自动注入（登录态）",
    category: "认证鉴权",
    stage: "pre",
    summary: "读取环境/临时变量 token（或 accessToken），自动写入 Authorization 请求头，兼容已带 Bearer 前缀。",
    code: `// 【SpringBoot 登录态注入】从环境变量 token / accessToken 读取令牌
let token = String(pm.variables.get('token') || pm.variables.get('accessToken') || '').trim();
if (token) {
  // 防止重复拼接 Bearer 前缀
  if (/^Bearer\\s+/i.test(token)) token = token.replace(/^Bearer\\s+/i, '');
  pm.request.headers.upsert('Authorization', 'Bearer ' + token);
  console.log('已注入 Authorization: Bearer ***' + token.slice(-6));
} else {
  console.warn('未找到 token / accessToken 变量，请先执行登录接口或手动设置变量');
}
`,
  },
  {
    id: "pre-satoken",
    title: "Sa-Token / JeecgBoot Token 头注入",
    category: "认证鉴权",
    stage: "pre",
    summary: "写入 satoken（Sa-Token）或 X-Access-Token（JeecgBoot）请求头，改 headerName 即可适配自定义头。",
    code: `// 【Sa-Token / 自定义 Token 头】按需修改 headerName
const headerName = 'satoken'; // Sa-Token 默认 'satoken'；JeecgBoot 用 'X-Access-Token'；自定义可用 'token'
const token = String(pm.variables.get('token') || pm.variables.get('satoken') || '').trim();
if (!token) {
  throw new Error('缺少 token 变量，请先调用登录接口获取 token');
}
pm.request.headers.upsert(headerName, token);
console.log('已设置请求头 ' + headerName);
`,
  },
  {
    id: "pre-tenant",
    title: "多租户请求头（tenant-id）",
    category: "请求头增强",
    stage: "pre",
    summary: "注入 tenant-id 请求头（RuoYi-Cloud / SpringBlade），默认读 tenantId 变量，缺省为 1。",
    code: `// 【多租户】tenant-id 请求头注入（若网关/框架用 X-Tenant-Id 可改下行键名）
const tenantId = String(pm.variables.get('tenantId') || '1').trim();
pm.request.headers.upsert('tenant-id', tenantId);
// pm.request.headers.upsert('X-Tenant-Id', tenantId); // 备用命名
`,
  },
  {
    id: "pre-channel-trace",
    title: "渠道标识 + 链路追踪请求头",
    category: "多渠道联调",
    stage: "pre",
    summary: "注入 X-Channel（渠道变量）、X-Trace-Id（UUID）、X-Timestamp，便于按渠道区分测试与排查日志。",
    code: `// 【多渠道联调】注入渠道与全链路追踪头
const channel = String(pm.variables.get('channel') || 'wechat').trim();
pm.request.headers.upsert('X-Channel', channel);
pm.request.headers.upsert('X-Trace-Id', crypto.randomUUID());
pm.request.headers.upsert('X-Timestamp', String(Date.now()));
console.log('渠道: ' + channel);
`,
  },
  {
    id: "pre-hmac-sign",
    title: "HMAC-SHA256 签名（时间戳+Nonce）",
    category: "签名加密",
    stage: "pre",
    summary: "按 timestamp + nonce + body 计算 HmacSHA256（密钥取环境变量 apiSecret），写入 X-Sign 等请求头。",
    code: `// 【HMAC-SHA256 签名】规则可按后端约定调整拼接顺序与字段名
const secret = String(pm.variables.get('apiSecret') || '');
if (!secret) throw new Error('请先设置环境变量 apiSecret');

const timestamp = String(Date.now());
const nonce = crypto.randomUUID().replace(/-/g, '').slice(0, 16);
const body = pm.request.body || '';
const rawStr = timestamp + '\\n' + nonce + '\\n' + body;
const sign = crypto.createHmac('sha256', secret).update(rawStr, 'utf8').digest('hex');

pm.request.headers.upsert('X-Timestamp', timestamp);
pm.request.headers.upsert('X-Nonce', nonce);
pm.request.headers.upsert('X-Sign', sign);
console.log('HMAC-SHA256 签名完成: ' + sign.slice(0, 16) + '...');
`,
  },
  {
    id: "pre-md5-sign",
    title: "MD5 参数排序签名（商户接口）",
    category: "签名加密",
    stage: "pre",
    summary: "解析 JSON Body 按键名排序拼接 k=v，追加 appSecret 做 MD5 大写摘要，写入 sign 请求头。",
    code: `// 【MD5 参数签名】常见 SpringBoot 商户/支付接口签名
const appSecret = String(pm.variables.get('appSecret') || '');
if (!appSecret) throw new Error('请先设置环境变量 appSecret');

let params = {};
try {
  params = JSON.parse(pm.request.body || '{}');
} catch (e) {
  throw new Error('当前请求体不是合法 JSON，无法做参数排序签名');
}
const sorted = Object.keys(params)
  .filter((k) => params[k] !== undefined && params[k] !== null && params[k] !== '' && k !== 'sign')
  .sort()
  .map((k) => k + '=' + (typeof params[k] === 'object' ? JSON.stringify(params[k]) : String(params[k])))
  .join('&');
const sign = crypto.createHash('md5').update(sorted + '&key=' + appSecret, 'utf8').digest('hex').toUpperCase();

pm.request.headers.upsert('sign', sign);
pm.request.headers.upsert('X-Timestamp', String(Date.now()));
console.log('MD5 签名原串: ' + sorted);
`,
  },
  {
    id: "pre-aes-ecb",
    title: "AES/ECB 加密请求体",
    category: "签名加密",
    stage: "pre",
    summary: "使用环境变量 aesKey（16/32 位字符）对 JSON Body 做 AES/ECB/PKCS7 加密，包装为 {encryptData} 发送。",
    code: `// 【AES/ECB/PKCS7 加密请求体】与 SpringBoot 后端 SecretKeySpec + Cipher.getInstance("AES/ECB/PKCS5Padding") 对应
const aesKey = String(pm.variables.get('aesKey') || '');
const keyBuf = Buffer.from(aesKey, 'utf8');
if (keyBuf.length !== 16 && keyBuf.length !== 32) {
  throw new Error('aesKey 必须为 16 位（AES-128）或 32 位（AES-256）字符，当前长度 ' + keyBuf.length);
}
const plain = pm.request.body || '{}';
const cipher = crypto.createCipheriv('aes-' + (keyBuf.length * 8) + '-ecb', keyBuf, null);
cipher.setAutoPadding(true);
const encrypted = Buffer.concat([cipher.update(plain, 'utf8'), cipher.final()]).toString('base64');

// 若后端直接接收密文字符串，改为 pm.request.body = encrypted;
pm.request.updateBody({ encryptData: encrypted });
console.log('请求体 AES 加密完成');
`,
  },

  // ---------------- 后置脚本 ----------------
  {
    id: "post-login-token",
    title: "登录提取 Token（多格式兼容）",
    category: "登录串联",
    stage: "post",
    summary: "自动识别 data.token / accessToken / access_token / jwt 或响应头 Authorization，写入环境变量 token 供后续接口使用。",
    code: `// 【登录 Token 提取】兼容常见 SpringBoot 返回结构
if (pm.response.status !== 200) {
  throw new Error('登录失败，HTTP 状态码 ' + pm.response.status + '，响应：' + pm.response.text().slice(0, 200));
}
const body = pm.response.json();
const data = body.data || body.result || {};

let token = data.token || data.accessToken || data.access_token || data.jwt || body.token || body.accessToken || body.access_token;
if (!token) {
  const authHeader = pm.response.getHeader('Authorization');
  if (authHeader) token = authHeader;
}
if (!token) {
  throw new Error('未在响应中找到 token 字段，请检查提取脚本与实际返回结构');
}
token = String(token).replace(/^Bearer\\s+/i, '').trim();

pm.environment.set('token', token);
pm.environment.set('accessToken', token);
pm.environment.set('Authorization', 'Bearer ' + token);
console.log('Token 已写入当前环境变量 token / accessToken（长度 ' + token.length + '）');
`,
  },
  {
    id: "post-biz-assert",
    title: "统一业务码断言（code/msg 解包）",
    category: "断言校验",
    stage: "post",
    summary: "校验 HTTP 200 且业务 code 属于成功码（默认 200/0，可用变量 successCodes 自定义如 \"200,1000\"）。",
    code: `// 【SpringBoot 统一响应断言】兼容 Result<T> / R<T> / AjaxResult
pm.test('HTTP 状态码为 200', () => {
  pm.expect(pm.response.status).toBe(200);
});

const body = pm.response.json();
if (body && typeof body.code !== 'undefined') {
  const custom = String(pm.variables.get('successCodes') || '').trim();
  const okCodes = custom ? custom.split(',').map((s) => s.trim()) : ['200', '0'];
  pm.test('业务状态码 code 合法（当前=' + body.code + '）', () => {
    pm.expect(okCodes.includes(String(body.code))).toBe(true);
  });
  console.log('业务 code = ' + body.code + ', msg = ' + (body.msg || body.message || ''));
} else {
  console.warn('响应中未找到 code 字段，已跳过业务码校验');
}
`,
  },
  {
    id: "post-extract-page",
    title: "分页数据解析（records/list/content）",
    category: "数据提取",
    stage: "post",
    summary: "兼容 MyBatis-Plus records、Spring Data content、rows、list 等分页结构，提取 totalCount 与 firstId 变量。",
    code: `// 【分页提取】兼容 MyBatis-Plus IPage / Spring Data Page / RuoYi TableDataInfo
const body = pm.response.json();
const data = body.data || body;

const records = data.records || data.content || data.list || body.rows || data.rows || (Array.isArray(data) ? data : null);
if (!Array.isArray(records)) {
  throw new Error('未识别到分页列表字段（支持 records / content / list / rows）');
}
const total = data.total !== undefined ? data.total : (body.total !== undefined ? body.total : records.length);

pm.variables.set('pageTotal', total);
pm.variables.set('pageSizeActual', records.length);
if (records.length > 0 && records[0] && records[0].id !== undefined) {
  pm.variables.set('firstId', records[0].id);
  console.log('提取首条记录 ID 到临时变量 firstId = ' + records[0].id);
}
console.log('分页数据共 ' + total + ' 条，当前页返回 ' + records.length + ' 条');
`,
  },
  {
    id: "post-extract-id",
    title: "按路径提取业务主键（默认 data.id）",
    category: "数据提取",
    stage: "post",
    summary: "支持点号路径（如 data.id、data.order.orderNo、result.list[0].id）提取到临时或环境变量。",
    code: `// 【JSON 路径提取】修改 jsonPath 与目标变量名即可复用
const jsonPath = 'data.id';       // 例如 data.orderNo / data.list[0].id
const targetVar = 'orderId';      // 写入的变量名（可在 URL / Body 中用对应变量引用）
const toEnv = false;              // true 写环境变量持久保存，false 写临时变量

const body = pm.response.json();
const parts = jsonPath.replace(/\\[(\\d+)\\]/g, '.$1').split('.').filter(Boolean);
let cur = body;
for (const p of parts) {
  if (cur === undefined || cur === null) break;
  cur = cur[p];
}
if (cur === undefined || cur === null || cur === '') {
  throw new Error('路径 ' + jsonPath + ' 未取到有效值');
}
if (toEnv) pm.environment.set(targetVar, cur);
else pm.variables.set(targetVar, cur);
console.log(targetVar + ' = ' + cur);
`,
  },
  {
    id: "post-extract-cookie",
    title: "提取 Set-Cookie 会话（JSESSIONID）",
    category: "登录串联",
    stage: "post",
    summary: "从响应头 Set-Cookie 中提取 JSESSIONID（或变量 cookieName 指定名称）保存到环境变量 sessionCookie。",
    code: `// 【Cookie 会话提取】适用于 Shiro / 传统 Session 鉴权 SpringBoot
const cookieName = String(pm.variables.get('cookieName') || 'JSESSIONID');
const rawCookie = pm.response.getHeader('set-cookie') || '';
const match = rawCookie.match(new RegExp('(?:^|[;\\\\s])' + cookieName + '=([^;\\\\s]+)', 'i'));
if (!match) {
  console.warn('响应 Set-Cookie 中未找到 ' + cookieName + '（多 Set-Cookie 已合并匹配）');
} else {
  const pair = cookieName + '=' + match[1];
  pm.environment.set('sessionCookie', pair);
  pm.variables.set('sessionId', match[1]);
  console.log('已保存 Cookie: ' + pair);
}
`,
  },
];

/** 适合放进「项目公共脚本库」的 SpringBoot 工具函数库：拼接在接口脚本前，不会自动执行副作用，按需在接口脚本调用。 */
export const SPRINGBOOT_COMMON_LIBRARY = {
  name: "SpringBoot 常用工具函数库",
  description:
    "内置 SpringHttp 全局对象：Bearer/租户头注入、MD5、HmacSHA256、AES-ECB、响应解包与业务码断言。拼接在接口脚本前，不会单独触发请求修改。",
  code: `// === Pulse SpringBoot 工具函数库（公共脚本） ===
// 在接口脚本中直接调用，例如：SpringHttp.bearer()、SpringHttp.tenant()、SpringHttp.assertCode();
var SpringHttp = {
  // 注入 Bearer Token（默认取变量 token / accessToken）
  bearer: function (varName) {
    var key = varName || 'token';
    var t = String(pm.variables.get(key) || pm.variables.get('accessToken') || '').trim();
    if (!t) throw new Error('SpringHttp.bearer: 未找到变量 ' + key);
    t = t.replace(/^Bearer\\s+/i, '');
    pm.request.headers.upsert('Authorization', 'Bearer ' + t);
  },
  // 注入多租户请求头（默认 tenant-id）
  tenant: function (headerName, defaultVal) {
    var val = String(pm.variables.get('tenantId') || defaultVal || '1');
    pm.request.headers.upsert(headerName || 'tenant-id', val);
  },
  // 渠道请求头（默认 X-Channel）
  channel: function (headerName) {
    pm.request.headers.upsert(headerName || 'X-Channel', String(pm.variables.get('channel') || 'wechat'));
  },
  md5: function (text) {
    return crypto.createHash('md5').update(String(text), 'utf8').digest('hex');
  },
  hmacSha256: function (text, secret) {
    var key = secret || String(pm.variables.get('apiSecret') || '');
    return crypto.createHmac('sha256', key).update(String(text), 'utf8').digest('hex');
  },
  // AES-ECB/PKCS7 加密为 Base64（key 16/32 位字符，缺省读 aesKey 变量）
  aesEncrypt: function (plainText, key) {
    var k = Buffer.from(String(key || pm.variables.get('aesKey') || ''), 'utf8');
    if (k.length !== 16 && k.length !== 32) throw new Error('AES key 长度必须为 16 或 32 字节');
    var c = crypto.createCipheriv('aes-' + (k.length * 8) + '-ecb', k, null);
    return Buffer.concat([c.update(String(plainText), 'utf8'), c.final()]).toString('base64');
  },
  aesDecrypt: function (base64Text, key) {
    var k = Buffer.from(String(key || pm.variables.get('aesKey') || ''), 'utf8');
    if (k.length !== 16 && k.length !== 32) throw new Error('AES key 长度必须为 16 或 32 字节');
    var d = crypto.createDecipheriv('aes-' + (k.length * 8) + '-ecb', k, null);
    return Buffer.concat([d.update(Buffer.from(String(base64Text), 'base64')), d.final()]).toString('utf8');
  },
  // 解包 SpringBoot Result/R/AjaxResult，校验业务码并返回 data（失败抛错）
  unwrap: function (okCodes) {
    var json = pm.response.json();
    if (json && typeof json.code !== 'undefined') {
      var codes = okCodes || ['200', '0'];
      if (codes.map(String).indexOf(String(json.code)) < 0) {
        throw new Error('业务失败 code=' + json.code + ', msg=' + (json.msg || json.message || ''));
      }
      return json.data !== undefined ? json.data : json;
    }
    return json;
  },
  // 断言业务码与 HTTP 状态（计入 pm.test 测试报告）
  assertCode: function (okCodes) {
    var self = this;
    pm.test('HTTP 200', function () { pm.expect(pm.response.status).toBe(200); });
    var json = pm.response.json();
    if (json && typeof json.code !== 'undefined') {
      var codes = (okCodes || ['200', '0']).map(String);
      pm.test('业务 code 合法', function () { pm.expect(codes.indexOf(String(json.code)) >= 0).toBe(true); });
    }
    return self;
  }
};
`,
};

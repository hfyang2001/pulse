export interface KV {
  key: string;
  value: string;
  enabled: boolean;
  /** 可选描述（Params / Headers 表格） */
  description?: string;
  /** 敏感值标记（环境变量 / 公共参数）：默认掩码显示，导出时可选剔除 */
  secret?: boolean;
}

export interface BodyField {
  key: string;
  value: string;
  /** "text" 文本字段 | "file" 文件字段（可多选） */
  kind: "text" | "file" | string;
  files: string[];
  enabled: boolean;
}

export interface Cookie {
  id: string;
  projectId: string;
  domain: string;
  name: string;
  value: string;
  path: string;
  expiresAt: number | null;
  httpOnly: boolean;
  secure: boolean;
  sameSite: string;
  enabled: boolean;
  createdAt: number;
  updatedAt: number;
}

export interface AuthConfig {
  kind: "none" | "bearer" | "basic" | "apiKey" | "digest" | "oauth2" | "hmac" | string;
  token: string;
  username: string;
  password: string;
  /** API Key: 请求头名或查询参数名 */
  apiKey: string;
  apiKeyValue: string;
  apiKeyIn: "header" | "query" | string;
  /** OAuth 2.0 */
  grantType: "client_credentials" | "authorization_code" | "refresh_token" | string;
  authUrl: string;
  tokenUrl: string;
  clientId: string;
  clientSecret: string;
  scope: string;
  refreshToken: string;
  pkce: boolean;
  writeBackEnv: boolean;
  envVarName: string;
  /** HMAC 模板签名 */
  hmacAlgorithm: "sha256" | "sha1" | "sha512" | "md5" | string;
  hmacSecret: string;
  hmacTemplate: string;
  hmacHeader: string;
  hmacHeaderValue: string;
  hmacEncoding: "hex" | "base64" | string;
  /** JWT 自动签发（HS256 / HS384 / HS512） */
  jwtAlgorithm?: string;
  jwtSecret?: string;
  /** 额外声明（JSON 对象文本） */
  jwtClaims?: string;
  /** 过期秒数，<=0 不写入 exp */
  jwtExpSeconds?: number;
}

/** SSE / WebSocket 实时连接请求（P1-2）。 */
export interface RealtimeRequest {
  connectionId: string;
  protocol: "sse" | "ws" | string;
  method: string;
  url: string;
  headers: KV[];
  body: string;
  projectId?: string | null;
  envId?: string | null;
}

/** 实时连接事件（后端通过 pulse://sse-event / pulse://ws-event 推送）。 */
export interface RealtimeEvent {
  connectionId: string;
  /** open | message | error | closed */
  kind: string;
  event: string;
  data: string;
  binary: boolean;
  status: number | null;
  message: string;
  ts: number;
}

/** 目录级鉴权与脚本继承配置（P1-3）。 */
export interface FolderConfig {
  folderId: string;
  auth: AuthConfig | null;
  preScript: string;
  postScript: string;
  updatedAt: number;
}

export interface Project {
  id: string;
  name: string;
  description: string;
  icon: string;
  createdAt: number;
  updatedAt: number;
  interfaceCount: number;
  environmentCount: number;
}

export interface ApiDesignParam {
  key: string;
  /** "string" | "integer" | "number" | "boolean" | "array" | "object" */
  paramType: string;
  required: boolean;
  example: string;
  description: string;
  enabled: boolean;
}

/** 接口设计中的请求参数结构定义（对标 Apifox 设计页） */
export interface ApiDesignParams {
  query: ApiDesignParam[];
  headers: ApiDesignParam[];
  path: ApiDesignParam[];
  /** JSON Body 的 JSON Schema 文本 */
  bodySchema: string;
  /** 当前接口显式指定的前置 URL 覆盖（非空时优先于环境 baseUrl / 通道路由拼接结果；点击前缀 URL 搜索选择后写入） */
  baseUrlOverride: string;
}

export interface ApiSpec {
  id: string;
  projectId: string;
  folderId: string | null;
  name: string;
  method: string;
  url: string;
  params: KV[];
  headers: KV[];
  auth: AuthConfig;
  bodyType: string;
  /** raw 子格式：json / xml / html / plain / javascript */
  bodyRawLang: string;
  body: string;
  /** formData / urlencoded 字段列表 */
  bodyFields: BodyField[];
  /** binary Body 的本地文件路径 */
  bodyFile: string;
  /** GraphQL variables（JSON 文本） */
  graphqlVariables: string;
  description: string;
  /** 每请求覆盖：超时（ms，0 表示不限制；null 跟随全局） */
  reqTimeoutMs: number | null;
  /** 每请求覆盖：跟随重定向（null 跟随全局） */
  reqFollowRedirects: boolean | null;
  /** 每请求覆盖：SSL 校验（null 跟随全局） */
  reqSslVerify: boolean | null;
  /** 接口状态：design / developing / testing / released / deprecated 或自定义 */
  status: string;
  tags: string[];
  owner: string;
  /** 接口设计中的请求参数结构与 JSON Body Schema */
  designParams?: ApiDesignParams;
  createdAt: number;
  updatedAt: number;
}

export interface Environment {
  id: string;
  projectId: string;
  name: string;
  /** "base" 主环境（阶段，如 SIT/UAT）或 "overlay" 叠加变量层（如 SIT-07 节点差异层） */
  kind?: string;
  variables: KV[];
  createdAt: number;
  updatedAt: number;
}

export interface Folder {
  id: string;
  projectId: string;
  parentId: string | null;
  name: string;
  sortOrder: number;
  createdAt: number;
  updatedAt: number;
}

export interface ProjectTree {
  folders: Folder[];
  interfaces: ApiSpec[];
}

export interface FolderDeleteResult {
  foldersDeleted: number;
  interfacesMoved: number;
  interfacesDeleted: number;
}

export interface ProjectUpdate {
  id: string;
  name: string;
  description: string;
  icon: string;
}

export interface SearchHit {
  interfaceId: string;
  name: string;
  method: string;
  url: string;
  folderId: string | null;
  field: "name" | "url" | "method" | "description" | "param" | "header" | string;
  snippet: string;
}

export interface RequestPayload {
  requestId: string;
  projectId?: string | null;
  interfaceId?: string | null;
  name: string;
  method: string;
  url: string;
  baseUrlOverride?: string;
  headers: KV[];
  auth: AuthConfig;
  bodyType: string;
  bodyRawLang?: string;
  body: string;
  bodyFields?: BodyField[];
  bodyFile?: string;
  graphqlVariables?: string;
  envId?: string | null;
  timeoutMs?: number | null;
  followRedirects?: boolean | null;
  sslVerify?: boolean | null;
  saveHistory?: boolean | null;
  /** 临时变量（仅本次请求有效，优先级最高） */
  tempVars?: KV[];
}

export interface ResponsePayload {
  requestId: string;
  status: number;
  statusText: string;
  version: string;
  headers: KV[];
  contentType: string;
  ttfbMs: number;
  totalMs: number;
  requestSizeBytes: number;
  sizeBytes: number;
  bodyPreview: string;
  truncated: boolean;
  bodyRef: string | null;
  isJson: boolean;
  jsonDocId: string | null;
  jsonNote: string | null;
  isText: boolean;
  receivedAt: number;
  historyId: string | null;
  finalUrl: string;
  requestHeaders: KV[];
  unresolved: string[];
  /** 实际发出的请求地址（初始地址，未跟随重定向；动态变量已解析为本次的值） */
  requestUrl: string;
  /** 实际发出的请求体文本（动态变量已解析；超过 64 KB 截断；二进制体为空） */
  requestBody: string;
  requestBodyTruncated: boolean;
  requestBodySize: number;
  requestBodyBinary: boolean;
  cookiesSaved: number;
  /** 小型二进制响应体的标准 base64（仅 !isText 且大小在上限内时返回） */
  bodyB64: string | null;
  responseCookies: ResponseCookie[];
  /** 前后置脚本的 console 输出（按执行顺序） */
  consoleLogs: string[];
  /** 连接预探测的分阶段耗时（毫秒）；仅在未使用代理且目标为 http/https 时提供 */
  timing: { dnsMs: number | null; tcpMs: number | null; tlsMs: number | null } | null;
}

export interface ResponseCookie {
  name: string;
  value: string;
  domain: string;
  path: string;
  expiresAt: number | null;
  httpOnly: boolean;
  secure: boolean;
  sameSite: string;
  stored: boolean;
  expired: boolean;
}

export interface AppSettings {
  requestTimeoutMs: number;
  followRedirects: boolean;
  sslVerify: boolean;
  nodePath?: string;
  /** 兼容带注释的 JSON（JSONC）：开启后 JSON 请求体可写单行 // 与块注释，发送前自动移除 */
  jsonComments: boolean;
}

/** Node.js 运行环境检测结果（脚本库/前后置脚本需要，纯接口调试与断言不依赖） */
export interface NodeStatus {
  available: boolean;
  version: string;
  resolved: string;
  configuredPath: string;
  /** custom | env | path */
  source: string;
  message: string;
}

export interface JsonSearchHit {
  nodeId: number;
  path: string;
  preview: string;
  /** "key" | "value" | "both" */
  matchKind: string;
  ancestors: number[];
}

export interface SaveResponseBodyPayload {
  path: string;
  bodyRef?: string | null;
  bodyText?: string | null;
  bodyB64?: string | null;
}

export interface InterfaceSaveResult {
  spec: ApiSpec;
}

export interface HistoryRequest {
  method: string;
  url: string;
  headers: KV[];
  auth: AuthConfig;
  bodyType: string;
  bodyRawLang?: string;
  body: string;
  bodyFields?: BodyField[];
  bodyFile?: string;
  graphqlVariables?: string;
}

export interface HistoryItem {
  id: string;
  projectId: string | null;
  interfaceId: string | null;
  name: string;
  method: string;
  url: string;
  status: number | null;
  ttfbMs: number;
  totalMs: number;
  sizeBytes: number;
  error: string | null;
  createdAt: number;
  request: HistoryRequest;
  /** 本次实际发出的请求快照（动态变量已解析、敏感请求头已脱敏）；旧记录为 null */
  resolved: ResolvedRequestSnapshot | null;
}

/** 历史记录里保存的「本次实际发送」快照（动态变量已解析为发送瞬间的真实值）。 */
export interface ResolvedRequestSnapshot {
  /** 实际发出的请求地址（初始地址） */
  url: string;
  /** 跟随重定向后的最终地址（未重定向时与 url 相同） */
  finalUrl: string;
  /** 实际发送的请求头（Authorization / Cookie / Token 等敏感头已脱敏为 ***） */
  headers: KV[];
  /** 实际发送的请求体文本（超 64 KB 截断；二进制请求体为空） */
  body: string;
  bodyTruncated: boolean;
  bodySize: number;
  bodyBinary: boolean;
}

/** 历史服务端筛选条件（P1-5）。 */
export interface HistoryQuery {
  projectId?: string | null;
  keyword?: string;
  method?: string;
  statusMin?: number | null;
  statusMax?: number | null;
  errorOnly?: boolean;
  from?: number | null;
  to?: number | null;
  offset?: number;
  limit?: number;
}

export interface HistoryPage {
  items: HistoryItem[];
  total: number;
}

/** 收藏项：接口 / 用例 / 请求快照，按分组管理（P1-5）。 */
export interface Favorite {
  id: string;
  projectId: string;
  /** interface | case | request */
  kind: string;
  refId: string;
  name: string;
  groupName: string;
  method: string;
  url: string;
  /** kind=request 时的请求快照 JSON（{ name, request, baseUrlOverride }） */
  payloadJson: string;
  note: string;
  createdAt: number;
  updatedAt: number;
}

export interface JsonNode {
  id: number;
  key: string;
  kind: "object" | "array" | "string" | "number" | "bool" | "null" | string;
  preview: string;
  childrenStart: number;
  childrenCount: number;
  totalChildren: number;
  truncated: boolean;
  depth: number;
}

export interface BlobChunk {
  data: string;
  nextOffset: number;
  eof: boolean;
  total: number;
}

export interface RunCollectionPayload {
  projectId: string;
  envId?: string | null;
  interfaceIds: string[];
}

export interface RunItemResult {
  interfaceId: string;
  name: string;
  method: string;
  url: string;
  status: number | null;
  ttfbMs: number;
  totalMs: number;
  sizeBytes: number;
  ok: boolean;
  error: string | null;
}

export interface RunProgress {
  done: number;
  total: number;
  item: RunItemResult;
}

// ===================== Phase C =====================

export interface Variable {
  id: string;
  projectId: string;
  /** "global" | "folder" */
  scope: "global" | "folder" | string;
  /** global 时为 projectId，folder 时为 folderId */
  ownerId: string;
  key: string;
  value: string;
  description: string;
  enabled: boolean;
  /** 敏感变量：界面默认掩码、导出时可剔除 */
  secret?: boolean;
  sortOrder: number;
  createdAt: number;
  updatedAt: number;
}

export interface ProjectCommon {
  projectId: string;
  params: KV[];
  headers: KV[];
  cookies: KV[];
  updatedAt: number;
}

export interface DataModel {
  id: string;
  projectId: string;
  name: string;
  description: string;
  /** JSON Schema 文本 */
  schemaJson: string;
  createdAt: number;
  updatedAt: number;
}

export interface ModelReferenceItem {
  /** requestBody = 接口设计请求体字段结构；responseExample = 接口参考响应结构 */
  kind: "requestBody" | "responseExample" | string;
  interfaceId: string;
  interfaceName: string;
  exampleId: string;
  name: string;
  /** 引用 URI，如 #/components/schemas/CreditReq */
  refUri: string;
}

export interface CommonResponse {
  id: string;
  projectId: string;
  name: string;
  statusCode: number;
  contentType: string;
  body: string;
  createdAt: number;
  updatedAt: number;
}

export interface ResponseExample {
  id: string;
  projectId: string;
  interfaceId: string;
  name: string;
  statusCode: number;
  contentType: string;
  body: string;
  /** 参考响应的数据结构（JSON Schema 文本） */
  schemaJson?: string;
  /** 引用的公共响应 ID（非空时状态码 / Content-Type / 报文随公共响应自动同步） */
  commonRef?: string;
  createdAt: number;
  updatedAt: number;
}

export interface CommonResponseRefItem {
  exampleId: string;
  interfaceId: string;
  interfaceName: string;
  exampleName: string;
}

export interface InterfaceChangeField {
  field: string;
  label: string;
  before: string;
  after: string;
}

export interface InterfaceChange {
  id: string;
  projectId: string;
  interfaceId: string;
  interfaceName: string;
  /** create | update | delete */
  action: string;
  summary: string;
  fields: InterfaceChangeField[];
  createdAt: number;
}

export interface ExtSettings {
  /** "system" | "none" | "custom" */
  proxyMode: "system" | "none" | "custom" | string;
  proxyUrl: string;
  proxyBypass: string;
  connectTimeoutMs: number;
  caCertPath: string;
  clientCertPath: string;
  clientCertPassword: string;
  autoBackup: boolean;
  historyLimit: number;
}

export interface DataInfo {
  dbPath: string;
  dbSize: number;
  blobCount: number;
  blobSize: number;
  backupExists: boolean;
  dataDir: string;
}

/** 可恢复的备份条目（P0-2）。 */
export interface BackupEntry {
  name: string;
  path: string;
  size: number;
  modifiedAt: number;
  /** upgrade | auto | before-restore | other */
  kind: string;
}

/** 全量数据迁移包清单（P0-2）。 */
export interface FullBackupManifest {
  format: string;
  version: number;
  createdAt: number;
  appVersion: string;
  includesHistory: boolean;
  dbSize: number;
  blobFiles: number;
  selftestImages: number;
}

export interface ParsedCurl {
  method: string;
  url: string;
  headers: KV[];
  params: KV[];
  bodyType: string;
  bodyRawLang: string;
  body: string;
}

export interface ImportResult {
  imported: number;
  updated: number;
  skipped: number;
  foldersCreated: number;
}

// ===================== Phase D =====================

export interface InterfaceScripts {
  interfaceId: string;
  preScript: string;
  postScript: string;
  updatedAt: number;
}

export interface RequestOverride {
  method?: string;
  url?: string;
  baseUrlOverride?: string;
  headers?: KV[];
  params?: KV[];
  bodyType?: string;
  body?: string;
  bodyRawLang?: string;
  auth?: AuthConfig | null;
}

export interface Assertion {
  id: string;
  /** status | statusRange | header | jsonPath | duration | text | regex */
  kind: string;
  target: string;
  /** eq | ne | contains | notContains | exists | notExists | lt | gt | gte | lte | match */
  operator: string;
  expected: string;
  enabled: boolean;
}

export interface ExtractRule {
  id: string;
  /** jsonPath | regex | header | status */
  kind: string;
  target: string;
  variable: string;
  /** env | global | temp */
  scope: string;
  /** 正则替换模板（如 $1）或 JSON 数组结果的下标（支持负数倒数取值） */
  template?: string;
  enabled: boolean;
}

/** 用例参数变体：一组命名的参数覆盖，批量运行时作为独立测试项执行 */
export interface CaseVariant {
  id: string;
  name: string;
  /** 变体级渠道（为空继承用例 channel） */
  channel: string;
  enabled: boolean;
  /** 临时变量覆盖（最高优先级，驱动 {{var}} 形式的 URL/Header/Body） */
  vars: KV[];
  params: KV[];
  headers: KV[];
  /** 非空时整体替换请求体 */
  body: string;
  note: string;
}

export interface TestCase {
  id: string;
  projectId: string;
  interfaceId: string;
  name: string;
  groupName: string;
  /** 兼容首标签镜像（多标签见 tags） */
  channel?: string;
  /** 用例分组/分类（默认「正向」，内置 正向/负向/边界值/安全性/其他 + 自定义） */
  category?: string;
  /** 用例多标签（如 比亚迪、吉利、长城汽车） */
  tags?: string[];
  /** 参数变体列表 */
  variants?: CaseVariant[];
  note: string;
  requestOverride: RequestOverride;
  assertions: Assertion[];
  extracts: ExtractRule[];
  enabled: boolean;
  sortOrder: number;
  createdAt: number;
  updatedAt: number;
}

export interface AssertionResult {
  assertionId: string;
  kind: string;
  passed: boolean;
  message: string;
  actual: string;
  expected: string;
}

export interface ExtractResult {
  variable: string;
  value: string;
  scope: string;
  ok: boolean;
  message: string;
}

export interface CaseRunResult {
  caseId: string;
  interfaceId: string;
  name: string;
  method?: string;
  status: number | null;
  ttfbMs: number;
  totalMs: number;
  sizeBytes: number;
  ok: boolean;
  error: string | null;
  assertions: AssertionResult[];
  extracts: ExtractResult[];
  responsePreview: string;
  responseHeaders: KV[];
  actualUrl: string;
  scriptLogs: string[];
  /** 完整响应文本（最多 200K 字符） */
  responseBody?: string;
  /** 最终实际发送的请求负载 JSON */
  requestJson?: string;
}

export interface RunPlanPayload {
  projectId: string;
  envId?: string | null;
  interfaceIds: string[];
  caseIds: string[];
  folderId?: string | null;
  includeCases: boolean;
  /** 按标签/渠道过滤（空数组表示不过滤；匹配 tags、channel 或变体 channel） */
  channels?: string[];
  /** 按用例分类分组过滤（空数组表示不过滤） */
  categories?: string[];
  concurrency: number;
  loops: number;
  intervalMs: number;
  stopOnFailure: boolean;
  /** 可选：选择测试数据集后，按数据行逐行迭代（列名作为临时变量） */
  datasetId?: string | null;
}


export interface SyncCaseOptions {
  syncUrl: boolean;
  syncMethod: boolean;
  syncParams: boolean;
  syncHeaders: boolean;
  syncBody: boolean;
  pruneMissing: boolean;
}

export interface SyncCaseSummary {
  addedParams: number;
  removedParams: number;
  keptParamValues: number;
  addedHeaders: number;
  removedHeaders: number;
  addedBodyFields: number;
  updatedUrl: boolean;
  updatedMethod: boolean;
}

export interface SyncCaseResult {
  case: TestCase;
  summary: SyncCaseSummary;
}

export interface RunItemDetail {
  id: string;
  seq: number;
  interfaceId: string | null;
  caseId: string | null;
  name: string;
  method: string;
  url: string;
  status: number | null;
  ttfbMs: number;
  totalMs: number;
  sizeBytes: number;
  ok: boolean;
  error: string | null;
  assertions: AssertionResult[];
  extracts: ExtractResult[];
  requestJson: string;
  responsePreview: string;
}

export interface RunSummary {
  id: string;
  projectId: string;
  name: string;
  envId: string | null;
  config: string;
  total: number;
  passed: number;
  failed: number;
  errors: number;
  durationMs: number;
  createdAt: number;
}

export interface RunReportDetail {
  run: RunSummary;
  items: RunItemDetail[];
}

export interface RunProgressEvent {
  done: number;
  total: number;
  item: RunItemDetail;
}

/** Mock 响应数据生成规则（P2-1）：固定值 / 枚举 / 自增序列 / 随机数 / Faker / 当前时间 / UUID / 模板。 */
export interface GenRule {
  /** JSON 路径：data.orderId / data.items[*].sku / $.status */
  path: string;
  /** fixed | enum | sequence | randomInt | randomFloat | faker | now | uuid | template */
  mode: string;
  value: string;
  values: string[];
  start: number;
  step: number;
  prefix: string;
  format: string;
  min: number;
  max: number;
  digits: number;
  enabled: boolean;
}

export interface MockRule {
  id: string;
  projectId: string;
  name: string;
  /** 请求方法，"ANY" 表示任意方法 */
  method: string;
  /** 路径，精确匹配或末尾 * 通配 */
  path: string;
  matchQuery: string;
  matchHeaders: KV[];
  statusCode: number;
  headers: KV[];
  /** 静态模板 / JSON 字段结构骨架 */
  body: string;
  delayMs: number;
  enabled: boolean;
  sortOrder: number;
  createdAt: number;
  updatedAt: number;
  /** 响应生成模式：static | smart | script */
  genMode?: string;
  genRules?: GenRule[];
  /** genMode=script 时的 JS 脚本（可 return 字符串/对象，可用 request / faker() / seq()） */
  script?: string;
}

export interface MockServerStatus {
  running: boolean;
  port: number;
  projectId: string;
  requestCount: number;
  startedAt: number | null;
}

export interface MockLogEntry {
  ts: number;
  method: string;
  path: string;
  query: string;
  status: number;
  matchedRule: string;
  durationMs: number;
}

/** 响应 Schema 校验（JSON Schema 常用子集）。 */
export interface SchemaIssue {
  /** 出错的实例路径，如 $.data.items[0].id */
  path: string;
  /** 触发错误的 Schema 关键字 */
  keyword: string;
  message: string;
}

export interface SchemaCheckResult {
  ok: boolean;
  issues: SchemaIssue[];
  /** 问题数量超过上限（200）时为 true */
  truncated: boolean;
}

// ===================== 第 4 步：测试深度 =====================

/** 测试场景步骤：引用一个用例（kind=case）或直接运行接口基础请求（kind=interface）。 */
export interface ScenarioStep {
  id: string;
  /** case | interface */
  kind: string;
  refId: string;
  name: string;
  enabled: boolean;
  /** 执行条件（空=总是执行）：支持变量名/{{var}}、== != > < >= <= contains、&& || ! */
  condition?: string;
  /** 重复次数（0/1=单次；2..=100=循环） */
  loopCount?: number;
  /** ForEach 数据表达式：JSON 数组或 {{变量}}（变量值为 JSON 数组） */
  forEach?: string;
  /** ForEach 当前项变量名（默认 item） */
  itemVar?: string;
  /** ForEach / 循环下标变量名（默认 index） */
  indexVar?: string;
  /** 步骤级绑定用例变体 ID（kind=case 时生效） */
  variantId?: string;
}

/** 测试场景：顺序执行多个步骤，临时变量（提取 / 脚本 pm.variables.set）在步骤间传递。 */
export interface Scenario {
  id: string;
  projectId: string;
  name: string;
  description: string;
  envId: string | null;
  datasetId: string | null;
  stopOnFailure: boolean;
  steps: ScenarioStep[];
  createdAt: number;
  updatedAt: number;
}

/** 测试数据集：columns 为列名，rows 每行与 columns 下标一一对应。 */
export interface TestDataset {
  id: string;
  projectId: string;
  name: string;
  description: string;
  columns: string[];
  rows: string[][];
  createdAt: number;
  updatedAt: number;
}

/** 定时套件：按固定间隔或每天固定时间自动运行测试场景。 */
export interface Schedule {
  id: string;
  projectId: string;
  name: string;
  scenarioId: string;
  envId: string | null;
  datasetId: string | null;
  /** interval | daily */
  triggerType: string;
  intervalMinutes: number;
  /** HH:MM（本地时间），triggerType=daily 时生效 */
  dailyTime: string;
  enabled: boolean;
  lastRunAt: number | null;
  /** "" | "passed" | "failed" | "error" */
  lastStatus: string;
  lastRunId: string | null;
  nextRunAt: number;
  createdAt: number;
  updatedAt: number;
}

/** 公共脚本：启用后会拼接在接口前置/后置脚本之前执行，用于定义可复用函数。 */
export interface CommonScript {
  id: string;
  projectId: string;
  name: string;
  description: string;
  code: string;
  enabled: boolean;
  sortOrder: number;
  createdAt: number;
  updatedAt: number;
}

/** 定时任务执行完成事件（pulse://schedule-ran）。 */
export interface ScheduleRanEvent {
  id: string;
  status: string;
  runId: string | null;
}

export interface CustomRoute {
  id: string;
  label: string;
  varKey: string;
  value: string;
}

export interface ServicePortRule {
  /** 匹配关键词（支持逗号/顿号/空格分隔多个关键词，如 order, 订单） */
  matchText: string;
  /** 该业务服务的直连端口（如 8912、8918） */
  port: string;
  /** 服务显示名（可选，如 订单A、库存B） */
  label?: string;
  /** 可选限定 IP（填了则需当前环境 IP 或请求 URL 包含该关键字才生效） */
  ipFilter?: string;
}

/** 环境组合状态：叠加层 + 通道路由（主环境仍沿用 activeEnvId） */
export interface EnvStack {
  overlayIds: string[];
  routeId: string;
  customRoutes: CustomRoute[];
  /** 开启「IP 跟环境走、端口跟通道/服务走」组合模式 */
  hostCompose?: boolean;
  /** 环境主机变量名（默认 host；未写该变量时自动取 baseUrl 里的 IP/域名） */
  hostVarKey?: string;
  /** 网关端口（如 8912） */
  gatewayPort?: string;
  /** 直连兜底端口（未命中服务规则时） */
  defaultDirectPort?: string;
  /** 业务服务直连端口规则表 */
  servicePorts?: ServicePortRule[];
  /** 边车地址（host:port 或完整 URL，支持 {{host}} 模板） */
  sidecarAddr?: string;
}

export interface EnvVarPreviewRow {
  key: string;
  value: string;
  source: string;
  label?: string;
}

export interface SelfTestStep {
  id: string;
  action: string;
  expected: string;
  actual: string;
  /** pending | pass | fail | skip | block */
  status: string;
  note: string;
  interfaceId: string;
  images: string[];
  /** 关联的测试用例 ID（非空时执行用例并跑断言/脚本） */
  caseId?: string;
  /** 执行证据来源："" 手工 | "case" 用例实测 | "interface" 接口直跑 */
  execSource?: string;
  lastRunAt?: number;
  httpStatus?: number;
  durationMs?: number;
  assertTotal?: number;
  assertPass?: number;
  assertFailMsg?: string;
  finalUrl?: string;
  envSnapshot?: string;
  evidence?: string;
}

export interface SelfTestItem {
  id: string;
  reportId: string;
  projectId: string;
  category: string;
  title: string;
  /** P0 | P1 | P2 | P3 */
  priority: string;
  /** pending | pass | partial | fail | block */
  status: string;
  precondition: string;
  note: string;
  steps: SelfTestStep[];
  sortOrder: number;
  createdAt: number;
  updatedAt: number;
}

export interface SelfTestReportMeta {
  branch?: string;
  commitSha?: string;
  scopeNote?: string;
  riskNote?: string;
  /** "" 自动判定 | pass 可提测 | risk 有条件提测 | block 不建议提测 */
  verdict?: string;
  scopeInterfaceIds?: string[];
}

export interface SelfTestReport {
  id: string;
  projectId: string;
  name: string;
  version: string;
  envLabel: string;
  author: string;
  /** draft | active | done */
  status: string;
  summaryNote: string;
  meta?: SelfTestReportMeta;
  createdAt: number;
  updatedAt: number;
}

export interface GitRepoInfo {
  branch: string;
  commitSha: string;
  dirtyCount: number;
}

/** 整套测试计划（执行报告）一键导入自测报告的结果 */
export interface RunImportResult {
  reportId: string;
  created: SelfTestItem[];
  skippedExisting: number;
}

/** HTML / Markdown 回填导入结果 */
export interface SelfTestImportResult {
  report: SelfTestReport;
  items: SelfTestItem[];
  imagesRestored: number;
  missingBindings: number;
}

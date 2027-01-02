import { save, open } from "@tauri-apps/plugin-dialog";
import { api, errorText } from "./api";
import { applyParamsToUrl, copyText, paramsFromUrl, uid } from "./format";
import { schemaFromSampleJson } from "./schemaTree";
import { modelIdFromSchema } from "./modelRef";
import { computeChannelBaseUrl, extractHostAndScheme, isChannelComposeActive } from "./channelCompose";
import { itemsFromCandidates, type GenSourceCandidate } from "./selftestReview";
import { childrenFolders, childrenInterfaces, isDescendantOrSelf } from "./tree";
import { defaultShortcuts, loadShortcuts, normalizeCombo, persistShortcuts, SHORTCUT_DEFS } from "./shortcuts";
import { MOCK_TYPES } from "./mockData";
import type {
  ApiSpec,
  ApiDesignParams,
  ApiDesignParam,
  AppSettings,
  NodeStatus,
  Assertion,
  CaseRunResult,
  CaseVariant,
  ExtractRule,
  AuthConfig,
  BodyField,
  CommonResponse,
  Cookie,
  DataModel,
  Environment,
  EnvStack,
  EnvVarPreviewRow,
  ExtSettings,
  Favorite,
  Folder,
  HistoryItem,
  HistoryRequest,
  ImportResult,
  ModelReferenceItem,
  KV,
  ParsedCurl,
  Project,
  ProjectCommon,
  ProjectUpdate,
  RequestOverride,
  RequestPayload,
  SelfTestItem,
  ResponsePayload,
  SearchHit,
  TestCase,
  Variable,
} from "./types";

export interface Draft {
  interfaceId: string;
  projectId: string;
  folderId: string | null;
  name: string;
  method: string;
  url: string;
  params: KV[];
  headers: KV[];
  auth: AuthConfig;
  bodyType: string;
  bodyRawLang: string;
  body: string;
  bodyFields: BodyField[];
  bodyFile: string;
  graphqlVariables: string;
  description: string;
  reqTimeoutMs: number | null;
  reqFollowRedirects: boolean | null;
  reqSslVerify: boolean | null;
  status: string;
  tags: string[];
  owner: string;
  designParams: ApiDesignParams;
  createdAt: number;
}

export type TabKind = "interface" | "quick" | "case" | "model";

export interface CaseTabMeta {
  caseId: string | null;
  name: string;
  category: string;
  tags: string[];
  note: string;
  enabled: boolean;
  variants: CaseVariant[];
  assertions: Assertion[];
  extracts: ExtractRule[];
  sortOrder: number;
  createdAt: number;
}

export interface ModelTabMeta {
  modelId: string | null;
  name: string;
  description: string;
  schemaJson: string;
  createdAt: number;
}

export interface SaveCaseDialogState {
  tabKey: string;
  interfaceId: string;
  isInterfaceSource: boolean;
  isNew: boolean;
  defaultName: string;
  category: string;
  tags: string[];
  note: string;
  saveResponse: boolean;
}
export type TabView = "run" | "doc" | "design" | "changes";

export interface TabState {
  key: string;
  kind: TabKind;
  view: TabView;
  draft: Draft;
  saved: ApiSpec | null;
  caseMeta?: CaseTabMeta;
  caseBaseSig?: string;
  modelMeta?: ModelTabMeta;
  modelBaseSig?: string;
}

function mergeQueryOverrides(url: string, overrides: KV[]): string {
  const active = overrides.filter((k) => k.enabled !== false && (k.key ?? "").trim() !== "");
  if (!active.length) return url;
  const fragIdx = url.indexOf("#");
  const baseAndQ = fragIdx >= 0 ? url.slice(0, fragIdx) : url;
  const frag = fragIdx >= 0 ? url.slice(fragIdx) : "";
  const qIdx = baseAndQ.indexOf("?");
  const base = qIdx >= 0 ? baseAndQ.slice(0, qIdx) : baseAndQ;
  const q = qIdx >= 0 ? baseAndQ.slice(qIdx + 1) : "";
  const pairs: Array<{ k: string; raw: string }> = [];
  if (q) {
    for (const seg of q.split("&")) {
      if (!seg) continue;
      const eq = seg.indexOf("=");
      const k = (eq >= 0 ? seg.slice(0, eq) : seg).trim();
      if (!k) continue;
      pairs.push({ k, raw: seg });
    }
  }
  for (const kv of active) {
    const k = kv.key.trim();
    const val = kv.value ?? "";
    const item = val === "" ? k : `${k}=${val}`;
    const hit = pairs.find((p) => p.k === k);
    if (hit) hit.raw = item;
    else pairs.push({ k, raw: item });
  }
  return pairs.length ? `${base}?${pairs.map((p) => p.raw).join("&")}${frag}` : `${base}${frag}`;
}

function caseMetaFromTestCase(tc: TestCase): CaseTabMeta {
  const tags = tc.tags && tc.tags.length > 0 ? [...tc.tags] : tc.channel ? [tc.channel] : [];
  return {
    caseId: tc.id || null,
    name: tc.name ?? "",
    category: tc.category || "正向",
    tags,
    note: tc.note ?? "",
    enabled: tc.enabled !== false,
    variants: JSON.parse(JSON.stringify(tc.variants ?? [])),
    assertions: JSON.parse(JSON.stringify(tc.assertions ?? [])),
    extracts: JSON.parse(JSON.stringify(tc.extracts ?? [])),
    sortOrder: tc.sortOrder ?? 0,
    createdAt: tc.createdAt ?? 0,
  };
}

function draftFromSpecAndCase(spec: ApiSpec, tc: TestCase): Draft {
  const d = draftFromSpec(spec);
  const ov = tc.requestOverride;
  if (!ov) return d;
  const om = (ov.method ?? "").trim();
  if (om) d.method = om.toUpperCase();
  const ourl = (ov.url ?? "").trim();
  if (ourl) d.url = ourl;
  if (Array.isArray(ov.headers) && ov.headers.length > 0) d.headers = ov.headers.map(normalizeKV);
  if (Array.isArray(ov.params) && ov.params.length > 0) {
    d.url = mergeQueryOverrides(d.url, ov.params);
    d.params = paramsFromUrl(d.url).map((p) => normalizeKV(p));
  }
  const obt = (ov.bodyType ?? "").trim();
  if (obt) d.bodyType = obt;
  if (typeof ov.body === "string" && ov.body !== "") d.body = ov.body;
  const obrl = (ov.bodyRawLang ?? "").trim();
  if (obrl) d.bodyRawLang = obrl;
  if (ov.auth) d.auth = normalizeAuth(ov.auth);
  const obu = (ov.baseUrlOverride ?? "").trim();
  if (obu) d.designParams.baseUrlOverride = obu;
  d.interfaceId = spec.id;
  d.projectId = spec.projectId;
  d.folderId = spec.folderId;
  d.name = tc.name || d.name;
  return d;
}

function cleanKVForCase(rows: KV[]): KV[] {
  return rows
    .filter((r) => (r.key ?? "").trim() !== "" || (r.value ?? "").trim() !== "")
    .map((r) => ({ key: (r.key ?? "").trim(), value: r.value ?? "", enabled: r.enabled !== false, description: r.description ?? "" }));
}

function overrideFromDraftSnapshot(d: Draft): RequestOverride {
  const url = applyParamsToUrl(d.url, d.params);
  return {
    method: (d.method || "GET").toUpperCase(),
    url,
    baseUrlOverride: (d.designParams?.baseUrlOverride ?? "").trim(),
    headers: cleanKVForCase(d.headers),
    params: paramsFromUrl(url).map((p) => ({ key: p.key, value: p.value, enabled: true, description: p.description ?? "" })),
    bodyType: d.bodyType,
    body: d.bodyType && d.bodyType !== "none" ? d.body : "",
    bodyRawLang: d.bodyType === "raw" ? d.bodyRawLang || "json" : d.bodyType === "json" ? "json" : "",
    auth: normalizeAuth(d.auth),
  };
}

function caseMetaCore(meta: CaseTabMeta | undefined): unknown {
  if (!meta) return null;
  return {
    name: meta.name,
    category: meta.category,
    tags: meta.tags,
    note: meta.note,
    enabled: meta.enabled,
    variants: meta.variants,
    assertions: meta.assertions,
    extracts: meta.extracts,
  };
}

function caseSig(meta: CaseTabMeta | undefined, draft: Draft): string {
  return JSON.stringify([caseMetaCore(meta), specSignature(draft)]);
}

function modelMetaSig(meta: ModelTabMeta | undefined): string {
  if (!meta) return "";
  return JSON.stringify([meta.modelId ?? null, meta.name, meta.description, meta.schemaJson]);
}

function normalizeDraftFromStorage(rawDraft: unknown, projectId: string, key: string): Draft {
  const d = (rawDraft ?? {}) as Partial<Draft>;
  const body = normalizeBody(d);
  return {
    interfaceId: key,
    projectId,
    folderId: null,
    name: typeof d.name === "string" ? d.name : "快捷请求",
    method: typeof d.method === "string" ? d.method : "GET",
    url: typeof d.url === "string" ? d.url : "",
    params: Array.isArray(d.params) ? d.params.map(normalizeKV) : [],
    headers: Array.isArray(d.headers) ? d.headers.map(normalizeKV) : [],
    auth: normalizeAuth(d.auth),
    bodyType: body.bodyType,
    bodyRawLang: body.bodyRawLang,
    body: typeof d.body === "string" ? d.body : "",
    bodyFields: body.bodyFields,
    bodyFile: body.bodyFile,
    graphqlVariables: body.graphqlVariables,
    description: typeof d.description === "string" ? d.description : "",
    reqTimeoutMs: typeof d.reqTimeoutMs === "number" ? d.reqTimeoutMs : null,
    reqFollowRedirects: typeof d.reqFollowRedirects === "boolean" ? d.reqFollowRedirects : null,
    reqSslVerify: typeof d.reqSslVerify === "boolean" ? d.reqSslVerify : null,
    status: typeof d.status === "string" ? d.status : "",
    tags: Array.isArray(d.tags) ? d.tags.filter((x): x is string => typeof x === "string") : [],
    owner: typeof d.owner === "string" ? d.owner : "",
    designParams: normalizeDesignParams(d.designParams),
    createdAt: typeof d.createdAt === "number" ? d.createdAt : Date.now(),
  };
}

export interface SaveDialogState {
  kind: "quick" | "history";
  name: string;
  folderId: string | null;
  history?: HistoryItem;
}

export interface ConfirmCloseState {
  keys: string[];
}

export type SplitMode = "rows" | "cols" | "none";
export type ThemeMode = "system" | "dark" | "light";
export type AccentName = "iris" | "cyan" | "emerald" | "amber" | "rose";
export type FontSize = "sm" | "md" | "lg";

const BASE_BUILTIN_VARS: Array<{ key: string; desc: string }> = [
  { key: "$timestamp", desc: "当前 Unix 时间戳（秒）" },
  { key: "$timestampMs", desc: "当前 Unix 时间戳（毫秒）" },
  { key: "$uuid", desc: "随机 UUID" },
  { key: "$randomInt", desc: "0–100000 随机整数" },
  { key: "$randomFloat", desc: "0–1 随机小数" },
  { key: "$randomBool", desc: "随机布尔值" },
  { key: "$randomString", desc: "8 位随机字符串" },
  { key: "$randomColor", desc: "随机颜色" },
  { key: "$date", desc: "当前日期 YYYY-MM-DD" },
  { key: "$isoDate", desc: "当前 ISO 时间" },
];

/** 内置动态变量（基础变量 + Mock 数据生成器）；供 {{ 变量补全与插入动态值共用。 */
export const BUILTIN_VARS: Array<{ key: string; desc: string }> = (() => {
  const map = new Map<string, string>();
  for (const v of BASE_BUILTIN_VARS) map.set(v.key, v.desc);
  for (const t of MOCK_TYPES) {
    const key = t.token.slice(2, -2);
    if (!map.has(key)) map.set(key, t.hint);
  }
  return Array.from(map.entries()).map(([key, desc]) => ({ key, desc }));
})();

export function normalizeKV(row: Partial<KV> | null | undefined): KV {
  return {
    key: row?.key ?? "",
    value: row?.value ?? "",
    enabled: row?.enabled !== false,
    description: row?.description ?? "",
  };
}

function defaultDesignParams(): ApiDesignParams {
  return { query: [], headers: [], path: [], bodySchema: "", baseUrlOverride: "" };
}

function normalizeDesignParam(r: Partial<ApiDesignParam> | undefined): ApiDesignParam {
  return {
    key: r?.key ?? "",
    paramType: r?.paramType ?? "string",
    required: Boolean(r?.required),
    example: r?.example ?? "",
    description: r?.description ?? "",
    enabled: r?.enabled !== false,
  };
}

function normalizeDesignParams(input?: Partial<ApiDesignParams> | null): ApiDesignParams {
  return {
    query: Array.isArray(input?.query) ? input!.query.map(normalizeDesignParam) : [],
    headers: Array.isArray(input?.headers) ? input!.headers.map(normalizeDesignParam) : [],
    path: Array.isArray(input?.path) ? input!.path.map(normalizeDesignParam) : [],
    bodySchema: typeof input?.bodySchema === "string" ? input!.bodySchema : "",
    baseUrlOverride: typeof input?.baseUrlOverride === "string" ? input!.baseUrlOverride : "",
  };
}

function cloneSpec(spec: ApiSpec): ApiSpec {
  return $state.snapshot(spec) as ApiSpec;
}

function draftFromSpec(spec: ApiSpec, interfaceId?: string): Draft {
  const snap = cloneSpec(spec);
  const body = normalizeBody(snap);
  return {
    interfaceId: interfaceId ?? snap.id,
    projectId: snap.projectId,
    folderId: snap.folderId ?? null,
    name: snap.name,
    method: snap.method,
    url: snap.url,
    params: (snap.params ?? []).map(normalizeKV),
    headers: (snap.headers ?? []).map(normalizeKV),
    auth: normalizeAuth(snap.auth),
    bodyType: body.bodyType,
    bodyRawLang: body.bodyRawLang,
    body: snap.body ?? "",
    bodyFields: body.bodyFields,
    bodyFile: body.bodyFile,
    graphqlVariables: body.graphqlVariables,
    description: snap.description ?? "",
    reqTimeoutMs: snap.reqTimeoutMs ?? null,
    reqFollowRedirects: snap.reqFollowRedirects ?? null,
    reqSslVerify: snap.reqSslVerify ?? null,
    status: snap.status ?? "",
    tags: Array.isArray(snap.tags) ? [...snap.tags] : [],
    owner: snap.owner ?? "",
    designParams: normalizeDesignParams(snap.designParams),
    createdAt: snap.createdAt,
  };
}

function newQuickDraft(projectId: string, key: string): Draft {
  return {
    interfaceId: key,
    projectId,
    folderId: null,
    name: "快捷请求",
    method: "GET",
    url: "",
    params: [],
    headers: [],
    auth: emptyAuth(),
    bodyType: "none",
    bodyRawLang: "",
    body: "",
    bodyFields: [],
    bodyFile: "",
    graphqlVariables: "",
    description: "",
    reqTimeoutMs: null,
    reqFollowRedirects: null,
    reqSslVerify: null,
    status: "",
    tags: [],
    owner: "",
    designParams: defaultDesignParams(),
    createdAt: Date.now(),
  };
}

function loadJson<T>(key: string, fallback: T): T {
  try {
    const raw = localStorage.getItem(key);
    if (!raw) return fallback;
    return JSON.parse(raw) as T;
  } catch {
    return fallback;
  }
}

export interface Toast {
  id: number;
  text: string;
  kind: "ok" | "err";
}

export type ModalKind =
  | null
  | "env"
  | "envStack"
  | "cookies"
  | "run"
  | "newProject"
  | "projectSettings"
  | "settings"
  | "variables"
  | "importExport"
  | "testCenter"
  | "mock"
  | "code"
  | "folderConfig";

/** 左侧模块栏的一级模块。 */
export type ModuleId = "overview" | "api" | "realtime" | "test" | "mock" | "models" | "selftest" | "tools" | "settings";

/** 扩展设置默认值（与后端 netclient::ExtSettings 默认一致）。 */
export function defaultExtSettings(): ExtSettings {
  return {
    proxyMode: "system",
    proxyUrl: "",
    proxyBypass: "",
    connectTimeoutMs: 10000,
    caCertPath: "",
    clientCertPath: "",
    clientCertPassword: "",
    autoBackup: true,
    historyLimit: 2000,
  };
}

export function emptyProjectCommon(projectId = ""): ProjectCommon {
  return { projectId, params: [], headers: [], cookies: [], updatedAt: 0 };
}

export type PromptState =
  | { kind: "newFolder"; parentId: string | null }
  | { kind: "renameFolder"; id: string; initial: string }
  | null;

export interface DragItem {
  kind: "folder" | "iface";
  id: string;
  parentId: string | null;
}

export type DropZone = "before" | "after" | "into";

export interface DropTargetInfo {
  kind: "folder" | "iface";
  id: string;
  parentId: string | null;
}

export function emptyAuth(): AuthConfig {
  return {
    kind: "none",
    token: "",
    username: "",
    password: "",
    apiKey: "",
    apiKeyValue: "",
    apiKeyIn: "header",
    grantType: "client_credentials",
    authUrl: "",
    tokenUrl: "",
    clientId: "",
    clientSecret: "",
    scope: "",
    refreshToken: "",
    pkce: true,
    writeBackEnv: false,
    envVarName: "accessToken",
    hmacAlgorithm: "sha256",
    hmacSecret: "",
    hmacTemplate: "{{method}}\n{{path}}\n{{timestamp}}",
    hmacHeader: "Authorization",
    hmacHeaderValue: "HMAC-SHA256 {signature}",
    hmacEncoding: "hex",
    jwtAlgorithm: "HS256",
    jwtSecret: "",
    jwtClaims: "{}",
    jwtExpSeconds: 3600,
  };
}

/** Merge a possibly partial/legacy AuthConfig (old DB rows, history entries) onto current defaults. */
export function normalizeAuth(auth?: Partial<AuthConfig> | null): AuthConfig {
  return { ...emptyAuth(), ...(auth ?? {}) };
}

export interface BodyState {
  bodyType: string;
  bodyRawLang: string;
  bodyFields: BodyField[];
  bodyFile: string;
  graphqlVariables: string;
}

/** Normalize legacy body types (json / text) into raw + sub-format and fill defaults. */
export function normalizeBody(input: {
  bodyType?: string | null;
  bodyRawLang?: string | null;
  bodyFields?: BodyField[] | null;
  bodyFile?: string | null;
  graphqlVariables?: string | null;
}): BodyState {
  let bodyType = input.bodyType || "none";
  let bodyRawLang = input.bodyRawLang || "";
  if (bodyType === "json") {
    bodyType = "raw";
    bodyRawLang = bodyRawLang || "json";
  } else if (bodyType === "text") {
    bodyType = "raw";
    bodyRawLang = bodyRawLang || "plain";
  } else if (bodyType === "raw" && !bodyRawLang) {
    bodyRawLang = "json";
  }
  const fields: BodyField[] = (input.bodyFields ?? []).map((f) => ({
    key: f?.key ?? "",
    value: f?.value ?? "",
    kind: f?.kind === "file" ? "file" : "text",
    files: Array.isArray(f?.files) ? [...f.files] : [],
    enabled: f?.enabled !== false,
  }));
  return {
    bodyType,
    bodyRawLang,
    bodyFields: fields,
    bodyFile: input.bodyFile ?? "",
    graphqlVariables: input.graphqlVariables ?? "",
  };
}

interface Signable {
  name: string;
  method: string;
  url: string;
  params: KV[];
  headers: KV[];
  auth: AuthConfig;
  bodyType: string;
  bodyRawLang?: string;
  body: string;
  bodyFields?: BodyField[];
  bodyFile?: string;
  graphqlVariables?: string;
  description: string;
  reqTimeoutMs?: number | null;
  reqFollowRedirects?: boolean | null;
  reqSslVerify?: boolean | null;
  status?: string;
  tags?: string[];
  owner?: string;
  designParams?: ApiDesignParams | null;
}

function canonKV(rows: KV[] | undefined): Array<[string, string, boolean, string]> {
  return (rows ?? []).map((r) => [r.key ?? "", r.value ?? "", r.enabled !== false, r.description ?? ""]);
}

function specSignature(s: Signable): string {
  const body = normalizeBody(s);
  const auth = normalizeAuth(s.auth) as unknown as Record<string, unknown>;
  const authPairs = Object.keys(auth)
    .sort()
    .map((k) => [k, auth[k]]);
  return JSON.stringify([
    s.name,
    s.method,
    s.url,
    canonKV(s.params),
    canonKV(s.headers),
    authPairs,
    body.bodyType,
    body.bodyRawLang,
    body.bodyFields.map((f) => [f.key ?? "", f.value ?? "", f.kind ?? "text", f.files ?? [], f.enabled !== false]),
    body.bodyFile,
    body.graphqlVariables,
    s.body,
    s.description,
    s.reqTimeoutMs ?? null,
    s.reqFollowRedirects ?? null,
    s.reqSslVerify ?? null,
    s.status ?? "",
    s.tags ?? [],
    s.owner ?? "",
    s.designParams ? normalizeDesignParams(s.designParams) : null,
  ]);
}

function loadCollapsed(projectId: string): Record<string, true> {
  try {
    const raw = localStorage.getItem("pulse.collapsed." + projectId);
    if (!raw) return {};
    const ids = JSON.parse(raw);
    const out: Record<string, true> = {};
    if (Array.isArray(ids)) for (const id of ids) if (typeof id === "string") out[id] = true;
    return out;
  } catch {
    return {};
  }
}

class PulseStore {
  ready = $state(false);
  projects = $state<Project[]>([]);
  activeProjectId = $state<string | null>(null);
  interfaces = $state<ApiSpec[]>([]);
  folders = $state<Folder[]>([]);
  collapsedIds = $state<Record<string, true>>({});
  environments = $state<Environment[]>([]);
  activeEnvId = $state<string | null>(null);
  /** 当前项目的全部测试用例（供左侧树按接口层级展示） */
  projectCases = $state<TestCase[]>([]);
  /** 左侧接口节点的「展开显示用例」状态（key 为接口 id） */
  expandedCaseIfaces = $state<Record<string, boolean>>({});
  /** 请求测试中心用例页定位并选中指定用例（caseId 为空表示新建草稿） */
  caseFocus = $state<{ interfaceId: string; caseId: string; ts: number } | null>(null);
  /** 环境组合：叠加变量层（多选有序）+ 通道路由（网关/业务直连/边车/自定义） */
  envStack = $state<EnvStack>({ overlayIds: [], routeId: "", customRoutes: [] });
  tabs = $state<TabState[]>([]);
  activeTabKey = $state<string | null>(null);
  history = $state<HistoryItem[]>([]);
  /** 服务端筛选分页状态（P1-5） */
  historyTotal = $state(0);
  historyHasMore = $state(false);
  historyLoading = $state(false);
  historyFilter = $state({ keyword: "", method: "", statusKey: "all", timeKey: "all" });
  favorites = $state<Favorite[]>([]);
  cookies = $state<Cookie[]>([]);
  settings = $state<AppSettings>({ requestTimeoutMs: 30000, followRedirects: true, sslVerify: true, jsonComments: false });

  // ---- Phase C: 变量 / 公共参数 / 文档数据 / 网络与数据设置 ----
  variables = $state<Variable[]>([]);
  extSettings = $state<ExtSettings>(defaultExtSettings());
  projectCommon = $state<ProjectCommon>(emptyProjectCommon());
  /** 临时变量：仅保存在内存中（不写 SQLite / localStorage），每次请求最高优先级 */
  tempVars = $state<KV[]>([]);
  dataModels = $state<DataModel[]>([]);
  /** 数据模型级联同步完成时递增，通知已打开的接口设计页刷新参考响应等外部数据 */
  modelCascadeVersion = $state(0);
  /** 公共响应 / 数据模型列表刷新版本号：用于参考响应编辑区刷新被级联更新的示例 */
  docsVersion = $state(0);
  /** 点击模型引用项跳转到接口设计的指定区块（请求 Body 或参考响应） */
  designFocusSection = $state<{ interfaceId: string; section: "requestBody" | "response"; exampleId?: string; ts: number } | null>(null);
  commonResponses = $state<CommonResponse[]>([]);

  rightOpen = $state(true);
  rightTab = $state<"history" | "docs" | "favorites">("history");
  /** 当前一级模块（接口 / 测试 / Mock / 数据模型 / 设置 / 概览）。 */
  module = $state<ModuleId>("api");
  modal = $state<ModalKind>(null);
  promptState = $state<PromptState>(null);
  saveDialog = $state<SaveDialogState | null>(null);
  saveCaseDialog = $state<SaveCaseDialogState | null>(null);

  // Node.js 环境检测与安装引导（仅前后置脚本/公共脚本库依赖 Node，普通接口与断言不依赖）
  nodeStatus = $state<NodeStatus | null>(null);
  nodeGuideOpen = $state(false);
  private nodeStatusChecking: Promise<void> | null = null;
  saveRespByTabKey = $state<Record<string, boolean>>({});
  confirmClose = $state<ConfirmCloseState | null>(null);
  folderDeleteTarget = $state<Folder | null>(null);
  /** 目录鉴权与脚本配置弹窗目标（P1-3） */
  folderConfigTarget = $state<Folder | null>(null);
  openFolderConfig(folder: Folder) {
    this.folderConfigTarget = folder;
    this.modal = "folderConfig";
  }
  paletteOpen = $state(false);
  toasts = $state<Toast[]>([]);

  theme = $state<ThemeMode>("system");
  accent = $state<AccentName>("iris");
  /** 全局快捷键映射（自定义，localStorage 持久化） */
  shortcuts = $state<Record<string, string>>(loadShortcuts());
  shortcutFor(id: string): string {
    return this.shortcuts[id] ?? "";
  }
  /** 更新某个动作快捷键；若与其它动作冲突则自动交换绑定 */
  setShortcut(id: string, combo: string) {
    const normalized = normalizeCombo(combo);
    const next = { ...this.shortcuts };
    const old = next[id] ?? "";
    if (normalized) {
      for (const def of SHORTCUT_DEFS) {
        if (def.id !== id && next[def.id] === normalized) next[def.id] = old;
      }
    }
    next[id] = normalized;
    this.shortcuts = next;
    persistShortcuts(next);
  }
  resetShortcut(id: string) {
    const def = SHORTCUT_DEFS.find((d) => d.id === id);
    if (def) this.setShortcut(id, def.defaultKey);
  }
  resetAllShortcuts() {
    this.shortcuts = defaultShortcuts();
    persistShortcuts(this.shortcuts);
  }
  /** 独立窗口模式（P2-2）：由 URL `?popout=<tabKey>&project=<projectId>` 指定，仅恢复单个标签 */
  popoutKey = $state<string | null>(null);
  popoutProjectId = $state<string | null>(null);
  fontSize = $state<FontSize>("md");

  splitMode = $state<SplitMode>("rows");
  reqBodyHeight = $state(210);
  reqShare = $state(0.42);
  rightWidth = $state(312);
  singlePane = $state<"req" | "resp">("req");

  sending = $state(false);
  requestId = $state<string | null>(null);
  elapsedMs = $state(0);
  response = $state<ResponsePayload | null>(null);
  respError = $state<string | null>(null);
  respCancelled = $state(false);

  activeProject = $derived(this.projects.find((p) => p.id === this.activeProjectId) ?? null);
  activeEnv = $derived(this.environments.find((e) => e.id === this.activeEnvId) ?? null);
  /** 主环境（排除叠加层） */
  baseEnvs = $derived(this.environments.filter((e) => (e.kind ?? "base") !== "overlay"));
  /** 可用作叠加层的变量组 */
  overlayEnvs = $derived(this.environments.filter((e) => (e.kind ?? "base") === "overlay"));
  /** 当前选中的叠加层环境（按选择顺序） */
  activeOverlayEnvs = $derived(
    this.envStack.overlayIds
      .map((id) => this.environments.find((e) => e.id === id))
      .filter((e): e is Environment => Boolean(e)),
  );
  /** 路由通道下拉选项 */
  routeOptions = $derived([
    { value: "", label: "环境默认" },
    { value: "gateway", label: "网关入口" },
    { value: "direct", label: "业务直连" },
    { value: "sidecar", label: "边车直连" },
    ...this.envStack.customRoutes.map((r) => ({ value: r.id, label: r.label || r.varKey || "自定义" })),
  ]);
  /** 当前路由映射产生的变量（供前端 {{}} 补全和 URL 变量检查展示） */
  routeVars = $derived.by((): Array<{ key: string; value: string }> => {
    if (isChannelComposeActive(this.envStack)) {
      // 组合模式：用未叠加路由的原始环境/叠加变量提取 IP，按当前接口 URL 匹配直连端口
      const rawMap = new Map<string, string>();
      for (const v of this.activeEnv?.variables ?? []) if (v.enabled && v.key.trim()) rawMap.set(v.key.trim(), v.value);
      for (const ov of this.activeOverlayEnvs) for (const v of ov.variables) if (v.enabled && v.key.trim()) rawMap.set(v.key.trim(), v.value);
      const spec = this.draft?.interfaceId ? this.interfaces.find((i) => i.id === this.draft?.interfaceId) : undefined;
      const folderNames: string[] = [];
      let fid = spec?.folderId ?? null;
      let guard = 0;
      while (fid && guard++ < 32) {
        const f = this.folders.find((x) => x.id === fid);
        if (!f) break;
        folderNames.push(f.name);
        fid = f.parentId;
      }
      const extraCtx = [spec?.name ?? "", ...folderNames].filter(Boolean).join(" ");
      const u = computeChannelBaseUrl(this.envStack, (k) => rawMap.get(k), this.draft?.url ?? "", undefined, extraCtx);
      return u ? [{ key: "baseUrl", value: u }] : [];
    }
    switch (this.envStack.routeId) {
      case "gateway":
        return [{ key: "baseUrl", value: "{{gatewayUrl}}" }];
      case "direct":
        return [{ key: "baseUrl", value: "{{directUrl}}" }];
      case "sidecar":
        return [{ key: "baseUrl", value: "{{sidecarUrl}}" }];
      case "":
        return [];
      default: {
        const cr = this.envStack.customRoutes.find((r) => r.id === this.envStack.routeId);
        return cr && cr.value.trim() ? [{ key: (cr.varKey || "baseUrl").trim() || "baseUrl", value: cr.value }] : [];
      }
    }
  });
  activeTab = $derived(this.tabs.find((t) => t.key === this.activeTabKey) ?? null);
  draft = $derived(this.activeTab?.draft ?? null);
  saved = $derived(this.activeTab?.saved ?? null);
  activeView = $derived<TabView>(this.activeTab?.view ?? "run");
  isQuick = $derived(this.activeTab?.kind === "quick");
  dirty = $derived.by(() => {
    if (!this.draft) return false;
    if (this.activeTab?.kind === "quick") return true;
    if (this.activeTab?.kind === "case") {
      const t = this.activeTab;
      return caseSig(t.caseMeta, t.draft) !== (t.caseBaseSig ?? "");
    }
    if (this.activeTab?.kind === "model") {
      const t = this.activeTab;
      return modelMetaSig(t.modelMeta) !== (t.modelBaseSig ?? "");
    }
    if (!this.saved) return false;
    return specSignature(this.draft) !== specSignature(this.saved);
  });

  private envStackSaveSeq = 0;
  private timer: number | null = null;
  private toastSeq = 0;
  private persistTimer: number | null = null;
  private appearanceReady = false;

  // ===================== helpers =====================

  /** 切换一级模块。 */
  setModule(m: ModuleId) {
    this.module = m;
  }

  toast(text: string, kind: "ok" | "err" = "ok") {
    const id = ++this.toastSeq;
    this.toasts = [...this.toasts, { id, text, kind }];
    window.setTimeout(() => {
      this.toasts = this.toasts.filter((t) => t.id !== id);
    }, 2800);
    if (kind === "err" && text.includes("未找到 Node.js")) {
      this.openNodeGuide();
    }
  }

  openNodeGuide() {
    this.nodeGuideOpen = true;
    void this.refreshNodeStatus(true);
  }

  async refreshNodeStatus(force = false): Promise<void> {
    if (this.nodeStatusChecking) return this.nodeStatusChecking;
    if (this.nodeStatus && !force) return;
    this.nodeStatusChecking = (async () => {
      try {
        this.nodeStatus = await api.getNodeStatus();
      } catch {
        // 检测失败不弹 toast，由引导弹窗内状态展示
      } finally {
        this.nodeStatusChecking = null;
      }
    })();
    return this.nodeStatusChecking;
  }

  async saveNodeExecutablePath(path: string): Promise<boolean> {
    try {
      const st = await api.setNodeExecutablePath(path);
      this.nodeStatus = st;
      if (st.available) {
        this.toast(`已应用 Node.js ${st.version}（${st.resolved}）`, "ok");
        return true;
      }
      this.toast(st.message || "未检测到 Node.js，请检查路径是否正确", "err");
      return false;
    } catch (e) {
      this.toast("保存 Node.js 路径失败：" + errorText(e), "err");
      return false;
    }
  }

  private saveCollapsed() {
    if (!this.activeProjectId) return;
    localStorage.setItem("pulse.collapsed." + this.activeProjectId, JSON.stringify(Object.keys(this.collapsedIds)));
  }

  private expandedCaseIfacesKey(pid: string): string {
    return "pulse.expandedIfaces." + pid;
  }

  loadExpandedCaseIfaces(pid: string) {
    try {
      const raw = JSON.parse(localStorage.getItem(this.expandedCaseIfacesKey(pid)) || "{}");
      this.expandedCaseIfaces = raw && typeof raw === "object" ? raw : {};
    } catch {
      this.expandedCaseIfaces = {};
    }
  }

  async loadProjectCases() {
    const pid = this.activeProjectId;
    if (!pid) {
      this.projectCases = [];
      return;
    }
    try {
      const list = await api.listProjectCases(pid);
      if (this.activeProjectId === pid) this.projectCases = list;
    } catch {
      // 用例树加载失败不阻塞接口主流程
    }
  }

  toggleIfaceCases(ifaceId: string) {
    const next = { ...this.expandedCaseIfaces, [ifaceId]: !this.expandedCaseIfaces[ifaceId] };
    this.expandedCaseIfaces = next;
    if (this.activeProjectId) localStorage.setItem(this.expandedCaseIfacesKey(this.activeProjectId), JSON.stringify(next));
  }

  ensureIfaceCasesExpanded(ifaceId: string) {
    if (this.expandedCaseIfaces[ifaceId]) return;
    const next = { ...this.expandedCaseIfaces, [ifaceId]: true };
    this.expandedCaseIfaces = next;
    if (this.activeProjectId) localStorage.setItem(this.expandedCaseIfacesKey(this.activeProjectId), JSON.stringify(next));
  }

  openCaseInTestCenter(interfaceId: string, caseId = "") {
    this.caseFocus = { interfaceId, caseId, ts: Date.now() };
    this.modal = null;
    if (this.module !== "test") this.setModule("test");
  }

  toggleFolder(id: string) {
    const next = { ...this.collapsedIds };
    if (next[id]) delete next[id];
    else next[id] = true;
    this.collapsedIds = next;
    this.saveCollapsed();
  }

  expandFolder(id: string) {
    if (!this.collapsedIds[id]) return;
    const next = { ...this.collapsedIds };
    delete next[id];
    this.collapsedIds = next;
    this.saveCollapsed();
  }

  expandAllFolders() {
    this.collapsedIds = {};
    this.saveCollapsed();
  }

  collapseAllFolders() {
    const next: Record<string, true> = {};
    for (const f of this.folders) next[f.id] = true;
    this.collapsedIds = next;
    this.saveCollapsed();
  }

  /** Expand every ancestor folder of `folderId` so its row becomes visible in the tree. */
  revealFolderChain(folderId: string | null) {
    if (!folderId) return;
    const map = new Map(this.folders.map((f) => [f.id, f]));
    const next = { ...this.collapsedIds };
    let cur: string | null = folderId;
    let guard = 0;
    let changed = false;
    while (cur && guard++ < 200) {
      if (next[cur]) {
        delete next[cur];
        changed = true;
      }
      cur = map.get(cur)?.parentId ?? null;
    }
    if (changed) {
      this.collapsedIds = next;
      this.saveCollapsed();
    }
  }

  // ===================== appearance =====================

  initAppearance() {
    const theme = localStorage.getItem("pulse.theme");
    if (theme === "light" || theme === "dark" || theme === "system") this.theme = theme;
    const accent = localStorage.getItem("pulse.accent");
    if (accent === "iris" || accent === "cyan" || accent === "emerald" || accent === "amber" || accent === "rose") {
      this.accent = accent;
    }
    const font = localStorage.getItem("pulse.font");
    if (font === "sm" || font === "md" || font === "lg") this.fontSize = font;
    this.applyAppearance();
    if (!this.appearanceReady && typeof window !== "undefined" && window.matchMedia) {
      this.appearanceReady = true;
      const mq = window.matchMedia("(prefers-color-scheme: dark)");
      const onChange = () => {
        if (this.theme === "system") this.applyAppearance();
      };
      if (typeof mq.addEventListener === "function") mq.addEventListener("change", onChange);
      else if (typeof mq.addListener === "function") mq.addListener(onChange);
    }
  }

  applyAppearance() {
    if (typeof document === "undefined") return;
    let dark = this.theme === "dark";
    if (this.theme === "system") {
      dark = typeof window !== "undefined" && window.matchMedia ? window.matchMedia("(prefers-color-scheme: dark)").matches : true;
    }
    const root = document.documentElement;
    root.dataset.theme = dark ? "dark" : "light";
    root.dataset.accent = this.accent;
    root.dataset.font = this.fontSize;
  }

  setTheme(theme: ThemeMode) {
    this.theme = theme;
    localStorage.setItem("pulse.theme", theme);
    this.applyAppearance();
  }

  setAccent(accent: AccentName) {
    this.accent = accent;
    localStorage.setItem("pulse.accent", accent);
    this.applyAppearance();
  }

  setFontSize(font: FontSize) {
    this.fontSize = font;
    localStorage.setItem("pulse.font", font);
    this.applyAppearance();
  }

  // ===================== layout =====================

  loadLayout() {
    const split = localStorage.getItem("pulse.split");
    if (split === "rows" || split === "cols" || split === "none") this.splitMode = split;
    const rb = Number(localStorage.getItem("pulse.reqBodyHeight"));
    if (Number.isFinite(rb) && rb > 0) this.reqBodyHeight = Math.min(640, Math.max(140, Math.round(rb)));
    const rs = Number(localStorage.getItem("pulse.reqShare"));
    if (Number.isFinite(rs) && rs > 0) this.reqShare = Math.min(0.72, Math.max(0.22, rs));
    const rw = Number(localStorage.getItem("pulse.rightWidth"));
    if (Number.isFinite(rw) && rw > 0) this.rightWidth = Math.min(560, Math.max(240, Math.round(rw)));
  }

  setSplitMode(mode: SplitMode) {
    this.splitMode = mode;
    localStorage.setItem("pulse.split", mode);
    if (mode !== "none") this.singlePane = "req";
  }

  setReqBodyHeight(h: number) {
    this.reqBodyHeight = Math.min(640, Math.max(140, Math.round(h)));
    localStorage.setItem("pulse.reqBodyHeight", String(this.reqBodyHeight));
  }

  setReqShare(v: number) {
    this.reqShare = Math.min(0.72, Math.max(0.22, v));
    localStorage.setItem("pulse.reqShare", String(this.reqShare));
  }

  setRightWidth(w: number) {
    this.rightWidth = Math.min(560, Math.max(240, Math.round(w)));
    localStorage.setItem("pulse.rightWidth", String(this.rightWidth));
  }

  setSinglePane(pane: "req" | "resp") {
    this.singlePane = pane;
  }

  // ===================== global settings =====================

  async loadSettings() {
    try {
      const s = await api.getSettings();
      if (s) {
        this.settings = {
          requestTimeoutMs: s.requestTimeoutMs ?? 30000,
          followRedirects: s.followRedirects ?? true,
          sslVerify: s.sslVerify ?? true,
          nodePath: s.nodePath,
          jsonComments: s.jsonComments ?? false,
        };
      }
    } catch {
      /* keep local defaults */
    }
  }

  async saveSettings(next: AppSettings) {
    try {
      const saved = await api.saveSettings(next);
      this.settings = saved;
      this.modal = null;
      this.toast("全局请求设置已保存", "ok");
    } catch (e) {
      this.toast("保存设置失败：" + errorText(e), "err");
    }
  }

  // ===================== Phase C: variables / common / docs / ext settings =====================

  async loadVariables() {
    const pid = this.activeProjectId;
    if (!pid) {
      this.variables = [];
      return;
    }
    try {
      const list = await api.listVariables(pid);
      if (this.activeProjectId === pid) this.variables = list ?? [];
    } catch {
      /* 后端未就绪或读取失败时保持现有列表 */
    }
  }

  async loadProjectCommon() {
    const pid = this.activeProjectId;
    if (!pid) {
      this.projectCommon = emptyProjectCommon();
      return;
    }
    try {
      const common = await api.listProjectCommon(pid);
      if (this.activeProjectId !== pid) return;
      this.projectCommon = {
        projectId: common?.projectId || pid,
        params: (common?.params ?? []).map(normalizeKV),
        headers: (common?.headers ?? []).map(normalizeKV),
        cookies: (common?.cookies ?? []).map(normalizeKV),
        updatedAt: common?.updatedAt ?? 0,
      };
    } catch {
      /* 保持现有值 */
    }
  }

  async loadDocsData() {
    const pid = this.activeProjectId;
    if (!pid) {
      this.dataModels = [];
      this.commonResponses = [];
      return;
    }
    try {
      const [models, responses] = await Promise.all([api.listDataModels(pid), api.listCommonResponses(pid)]);
      if (this.activeProjectId !== pid) return;
      this.dataModels = models ?? [];
      this.commonResponses = responses ?? [];
      // 通知已打开的参考响应编辑区：公共响应可能已级联更新，需要刷新示例列表
      this.docsVersion += 1;
    } catch {
      /* 保持现有值 */
    }
  }

  async loadExtSettings() {
    try {
      const s = await api.getExtSettings();
      if (s) this.extSettings = { ...defaultExtSettings(), ...s };
    } catch {
      /* 保持默认值 */
    }
  }

  async saveVariable(v: Variable): Promise<Variable | null> {
    const pid = this.activeProjectId;
    if (!pid) return null;
    if (!v.key.trim()) {
      this.toast("变量名不能为空", "err");
      return null;
    }
    try {
      const payload: Variable = {
        ...v,
        projectId: v.projectId || pid,
        key: v.key.trim(),
        ownerId: v.scope === "global" ? v.ownerId || pid : v.ownerId,
      };
      const saved = await api.saveVariable(payload);
      if (this.variables.some((x) => x.id === saved.id)) {
        this.variables = this.variables.map((x) => (x.id === saved.id ? saved : x));
      } else {
        this.variables = [...this.variables, saved];
      }
      this.toast(`变量「${saved.key}」已保存`, "ok");
      return saved;
    } catch (e) {
      this.toast("保存变量失败：" + errorText(e), "err");
      return null;
    }
  }

  async deleteVariable(id: string): Promise<boolean> {
    try {
      await api.deleteVariable(id);
      this.variables = this.variables.filter((v) => v.id !== id);
      this.toast("变量已删除", "ok");
      return true;
    } catch (e) {
      this.toast("删除变量失败：" + errorText(e), "err");
      return false;
    }
  }

  async saveProjectCommon(common: ProjectCommon): Promise<boolean> {
    const pid = this.activeProjectId;
    if (!pid) return false;
    try {
      const payload: ProjectCommon = {
        projectId: pid,
        params: ($state.snapshot(common.params) as KV[]).map(normalizeKV),
        headers: ($state.snapshot(common.headers) as KV[]).map(normalizeKV),
        cookies: ($state.snapshot(common.cookies) as KV[]).map(normalizeKV),
        updatedAt: common.updatedAt ?? 0,
      };
      const saved = await api.saveProjectCommon(payload);
      this.projectCommon = {
        projectId: saved?.projectId || pid,
        params: (saved?.params ?? payload.params).map(normalizeKV),
        headers: (saved?.headers ?? payload.headers).map(normalizeKV),
        cookies: (saved?.cookies ?? payload.cookies).map(normalizeKV),
        updatedAt: saved?.updatedAt ?? 0,
      };
      this.toast("公共参数已保存", "ok");
      return true;
    } catch (e) {
      this.toast("保存公共参数失败：" + errorText(e), "err");
      return false;
    }
  }

  /** 临时变量仅存内存：无后端调用、不持久化，关闭应用后清空。 */
  saveTempVars(next: KV[]) {
    this.tempVars = (next ?? []).map((v) => ({
      key: v.key ?? "",
      value: v.value ?? "",
      enabled: v.enabled !== false,
      description: v.description ?? "",
    }));
  }

  async saveExtSettings(next: ExtSettings): Promise<boolean> {
    try {
      const saved = await api.saveExtSettings(next);
      this.extSettings = { ...defaultExtSettings(), ...(saved ?? next) };
      this.toast("设置已保存", "ok");
      return true;
    } catch (e) {
      this.toast("保存设置失败：" + errorText(e), "err");
      return false;
    }
  }

  private payloadTempVars(): KV[] {
    const list = ($state.snapshot(this.tempVars) as KV[]) ?? [];
    return list.filter((v) => v.enabled);
  }

  // ===================== bootstrap =====================

  async init() {
    this.initAppearance();
    this.loadLayout();
    try {
      await Promise.all([this.loadSettings(), this.loadExtSettings()]);
      await this.reloadProjects();
      if (this.projects.length === 0) {
        await this.seedDemo();
      }
      // 独立窗口：读取 URL 上的 popout / project 参数
      const params = new URLSearchParams(window.location.search);
      const popKey = params.get("popout");
      if (popKey) {
        this.popoutKey = popKey;
        this.popoutProjectId = params.get("project");
      }
      const remembered = localStorage.getItem("pulse.activeProject");
      const target = this.popoutProjectId
        ? this.projects.find((p) => p.id === this.popoutProjectId) ?? this.projects[0]
        : this.projects.find((p) => p.id === remembered) ?? this.projects[0];
      if (target) await this.selectProject(target.id, true);
    } catch (e) {
      this.toast(errorText(e), "err");
    }
    this.ready = true;
  }

  async reloadProjects() {
    this.projects = await api.listProjects();
  }

  async seedDemo() {
    const project = await api.createProject("示例项目");
    await api.saveEnvironment({
      id: "",
      projectId: project.id,
      name: "示例环境",
      variables: [
        { key: "baseUrl", value: "https://jsonplaceholder.typicode.com", enabled: true },
        { key: "userId", value: "1", enabled: true },
      ],
      createdAt: 0,
      updatedAt: 0,
    });
    await api.saveEnvironment({
      id: "",
      projectId: project.id,
      name: "空环境",
      variables: [],
      createdAt: 0,
      updatedAt: 0,
    });
    await api.saveInterface({
      id: "",
      projectId: project.id,
      folderId: null,
      name: "获取待办详情",
      method: "GET",
      url: "{{baseUrl}}/todos/{{userId}}",
      params: [],
      headers: [{ key: "Accept", value: "application/json", enabled: true }],
      auth: emptyAuth(),
      bodyType: "none",
      bodyRawLang: "",
      body: "",
      bodyFields: [],
      bodyFile: "",
      graphqlVariables: "",
      description: "示例接口：使用环境变量 {{baseUrl}} 与 {{userId}} 拼接 URL。",
      reqTimeoutMs: null,
      reqFollowRedirects: null,
      reqSslVerify: null,
      status: "released",
      tags: ["示例", "GET"],
      owner: "Pulse",
      createdAt: 0,
      updatedAt: 0,
    });
    await api.saveInterface({
      id: "",
      projectId: project.id,
      folderId: null,
      name: "新建文章",
      method: "POST",
      url: "{{baseUrl}}/posts",
      params: [],
      headers: [{ key: "Content-Type", value: "application/json", enabled: true }],
      auth: emptyAuth(),
      bodyType: "raw",
      bodyRawLang: "json",
      body: '{\n  "title": "Pulse",\n  "body": "Liquid · Local · Fast",\n  "userId": {{userId}}\n}',
      bodyFields: [],
      bodyFile: "",
      graphqlVariables: "",
      description: "示例接口：JSON 请求体同样支持 {{变量}} 替换。",
      reqTimeoutMs: null,
      reqFollowRedirects: null,
      reqSslVerify: null,
      status: "developing",
      tags: ["示例", "POST"],
      owner: "Pulse",
      createdAt: 0,
      updatedAt: 0,
    });
    await this.reloadProjects();
  }

  // ===================== projects =====================

  async selectProject(id: string, initial = false) {
    if (!initial && this.activeProjectId === id) return;
    if (!initial) {
      await this.saveDraft();
      this.persistTabs();
    }
    this.activeProjectId = id;
    localStorage.setItem("pulse.activeProject", id);

    this.historyFilter = { keyword: "", method: "", statusKey: "all", timeKey: "all" };
    const [tree, envs, histPage, cookieList, favs] = await Promise.all([
      api.listTree(id),
      api.listEnvironments(id),
      api.listHistoryPage({ projectId: id, limit: 100 }),
      api.listCookies(id),
      api.listFavorites(id),
    ]);
    this.folders = tree.folders;
    this.interfaces = tree.interfaces;
    this.collapsedIds = loadCollapsed(id);
    this.environments = envs;
    this.history = histPage.items;
    this.historyTotal = histPage.total;
    this.historyHasMore = histPage.items.length < histPage.total;
    this.cookies = cookieList;
    this.favorites = favs;

    const rememberedEnv = localStorage.getItem("pulse.env." + id);
    const baseOnly = envs.filter((e) => (e.kind ?? "base") !== "overlay");
    this.activeEnvId = baseOnly.find((e) => e.id === rememberedEnv)?.id ?? baseOnly[0]?.id ?? envs[0]?.id ?? null;
    await this.loadEnvStack(id);
    this.loadExpandedCaseIfaces(id);
    void this.loadProjectCases();
    this.resetResponseState();
    this.promptState = null;
    this.folderDeleteTarget = null;
    this.paletteOpen = false;
    this.saveDialog = null;
    this.saveCaseDialog = null;
    this.confirmClose = null;
    this.tabs = [];
    this.activeTabKey = null;

    // Phase C：变量 / 公共参数 / 数据模型与公共响应（各自捕获错误，避免拖垮项目切换）
    await Promise.all([this.loadVariables(), this.loadProjectCommon(), this.loadDocsData()]);

    this.restoreTabs(id);
    if (this.popoutKey && id === this.popoutProjectId) {
      // 独立窗口只保留被拖出的那一个标签：优先读取拖出时保存的单标签快照，
      // 避免主窗口关闭标签后重写 localStorage 列表导致新窗口读不到目标标签的竞态。
      let only: TabState | null = null;
      const snapKey = "pulse.popout." + this.popoutKey;
      const snap = loadJson<{ projectId?: string; tab?: unknown }>(snapKey, {});
      if (snap.tab && snap.projectId === id) only = this.parseStoredTab(snap.tab, id, new Set());
      if (!only) only = this.tabs.find((t) => t.key === this.popoutKey) ?? null;
      this.tabs = only ? [only] : [];
      this.activeTabKey = only ? only.key : null;
      this.resetResponseState();
      // 快照已被消费，清理避免占用 localStorage
      try {
        localStorage.removeItem(snapKey);
      } catch {
        /* ignore */
      }
      if (!only) await this.newQuickRequest();
      return;
    }
    if (this.tabs.length === 0 && this.interfaces.length > 0) {
      this.openInterfaceTab(this.interfaces[0], "run", false);
    }
  }

  /** Reload folders + interfaces of the active project, pruning tabs of deleted interfaces. */
  async reloadTree(projectId: string | null = this.activeProjectId) {
    if (!projectId) return;
    const tree = await api.listTree(projectId);
    if (this.activeProjectId !== projectId) return;
    this.folders = tree.folders;
    this.interfaces = tree.interfaces;
    // 目录可能被删除：同步刷新目录级/全局变量与用例层级
    void this.loadVariables();
    void this.loadProjectCases();
    const alive = new Set(this.interfaces.map((i) => i.id));
    const before = this.tabs.length;
    const oldIndex = this.tabs.findIndex((t) => t.key === this.activeTabKey);
    const kept = this.tabs.filter((t) => t.kind === "quick" || alive.has(t.draft.interfaceId));
    if (kept.length !== before) {
      this.tabs = kept;
      if (oldIndex >= 0 && !kept.some((t) => t.key === this.activeTabKey)) {
        const next = kept[Math.min(oldIndex, kept.length - 1)] ?? null;
        this.activeTabKey = next?.key ?? null;
        this.resetResponseState();
      }
      if (!this.activeTabKey && this.interfaces.length > 0) {
        this.openInterfaceTab(this.interfaces[0], "run", false);
      }
      this.persistTabs();
    }
  }

  async createProject(name: string) {
    try {
      const p = await api.createProject(name);
      await this.saveDraft();
      await this.reloadProjects();
      this.modal = null;
      await this.selectProject(p.id);
      this.toast(`已创建项目「${p.name}」`, "ok");
    } catch (e) {
      this.toast(errorText(e), "err");
    }
  }

  async updateProjectFields(update: ProjectUpdate) {
    try {
      const saved = await api.updateProject(update);
      await this.reloadProjects();
      this.modal = null;
      this.toast(`项目「${saved.name}」已更新`, "ok");
    } catch (e) {
      this.toast("保存项目设置失败：" + errorText(e), "err");
    }
  }

  async deleteActiveProject() {
    const p = this.activeProject;
    if (!p) return;
    try {
      await api.deleteProject(p.id);
      localStorage.removeItem("pulse.tabs." + p.id);
      this.tabs = [];
      this.activeTabKey = null;
      this.folders = [];
      this.interfaces = [];
      this.activeProjectId = null;
      await this.reloadProjects();
      if (this.projects.length === 0) {
        const fresh = await api.createProject("我的项目");
        await this.reloadProjects();
        this.activeProjectId = fresh.id;
      }
      this.modal = null;
      const next = this.projects[0];
      if (next) await this.selectProject(next.id, true);
      this.toast(`已删除项目「${p.name}」`, "ok");
    } catch (e) {
      this.toast(errorText(e), "err");
    }
  }

  // ===================== folders =====================

  async createFolder(parentId: string | null, name: string) {
    const pid = this.activeProjectId;
    if (!pid) return;
    try {
      const folder = await api.saveFolder({
        id: "",
        projectId: pid,
        parentId,
        name,
        sortOrder: 0,
        createdAt: 0,
        updatedAt: 0,
      });
      this.folders = [...this.folders, folder];
      if (parentId) this.expandFolder(parentId);
      this.promptState = null;
      void this.reloadProjects();
      this.toast(`已创建目录「${folder.name}」`, "ok");
    } catch (e) {
      this.toast("创建目录失败：" + errorText(e), "err");
    }
  }

  async renameFolder(id: string, name: string) {
    const f = this.folders.find((x) => x.id === id);
    if (!f) return;
    try {
      const saved = await api.saveFolder({ ...($state.snapshot(f) as Folder), name });
      this.folders = this.folders.map((x) => (x.id === id ? saved : x));
      this.promptState = null;
      this.toast("目录已重命名", "ok");
    } catch (e) {
      this.toast("重命名失败：" + errorText(e), "err");
    }
  }

  async deleteFolder(id: string, deleteInterfaces: boolean) {
    try {
      const res = await api.deleteFolder(id, deleteInterfaces);
      this.folderDeleteTarget = null;
      await this.reloadTree();
      // prune collapse flags of folders that no longer exist
      const alive = new Set(this.folders.map((f) => f.id));
      const next: Record<string, true> = {};
      let changed = false;
      for (const k of Object.keys(this.collapsedIds)) {
        if (alive.has(k)) next[k] = true;
        else changed = true;
      }
      if (changed) {
        this.collapsedIds = next;
        this.saveCollapsed();
      }
      void this.reloadProjects();
      const parts = [`已删除 ${res.foldersDeleted} 个目录`];
      if (res.interfacesMoved > 0) parts.push(`${res.interfacesMoved} 个接口移回根目录`);
      if (res.interfacesDeleted > 0) parts.push(`${res.interfacesDeleted} 个接口已删除`);
      this.toast(parts.join("，"), "ok");
    } catch (e) {
      this.toast("删除目录失败：" + errorText(e), "err");
    }
  }

  // ===================== drag & drop / moves =====================

  private async applyDrop(parentId: string | null, folderIds: string[], ifaceIds: string[]) {
    const pid = this.activeProjectId;
    if (!pid) return;
    const foldersSnap = this.folders;
    const ifacesSnap = this.interfaces;
    const fPos = new Map(folderIds.map((id, i) => [id, i]));
    const iSet = new Set(ifaceIds);
    this.folders = this.folders.map((f) =>
      fPos.has(f.id) ? { ...f, parentId, sortOrder: fPos.get(f.id) as number } : f,
    );
    const byId = new Map(this.interfaces.map((i) => [i.id, i]));
    const rest = this.interfaces.filter((i) => !iSet.has(i.id));
    const moved = ifaceIds
      .map((id) => byId.get(id))
      .filter((i): i is ApiSpec => !!i)
      .map((i) => ({ ...i, folderId: parentId }));
    this.interfaces = [...rest, ...moved];
    if (parentId) this.expandFolder(parentId);
    try {
      await api.reorderNodes(pid, parentId, folderIds, ifaceIds);
      void this.reloadProjects();
    } catch (e) {
      this.folders = foldersSnap;
      this.interfaces = ifacesSnap;
      this.toast("移动失败：" + errorText(e), "err");
    }
  }

  /** Handle a drop of `drag` onto a row: "into" folders, "before"/"after" rows to reorder. */
  async dropOnNode(drag: DragItem, target: DropTargetInfo, zone: DropZone) {
    if (drag.kind === target.kind && drag.id === target.id) return;
    if (zone === "into" && target.kind !== "folder") return;
    const parentId: string | null = zone === "into" ? target.id : target.parentId;
    if (drag.kind === "folder" && parentId && isDescendantOrSelf(this.folders, drag.id, parentId)) {
      this.toast("不能把目录移动到它自己的子目录下", "err");
      return;
    }
    const sibFolders = childrenFolders(this.folders, parentId)
      .map((f) => f.id)
      .filter((id) => !(drag.kind === "folder" && id === drag.id));
    const sibIfaces = childrenInterfaces(this.interfaces, parentId)
      .map((i) => i.id)
      .filter((id) => !(drag.kind === "iface" && id === drag.id));
    let folderIds = sibFolders;
    let ifaceIds = sibIfaces;
    if (zone === "into") {
      if (drag.kind === "folder") folderIds = [...sibFolders, drag.id];
      else ifaceIds = [...sibIfaces, drag.id];
    } else if (target.kind === "folder") {
      if (drag.kind === "folder") {
        const idx = sibFolders.indexOf(target.id);
        const at = idx < 0 ? sibFolders.length : zone === "before" ? idx : idx + 1;
        folderIds = [...sibFolders.slice(0, at), drag.id, ...sibFolders.slice(at)];
      } else {
        ifaceIds = zone === "before" ? [drag.id, ...sibIfaces] : [...sibIfaces, drag.id];
      }
    } else {
      if (drag.kind === "iface") {
        const idx = sibIfaces.indexOf(target.id);
        const at = idx < 0 ? sibIfaces.length : zone === "before" ? idx : idx + 1;
        ifaceIds = [...sibIfaces.slice(0, at), drag.id, ...sibIfaces.slice(at)];
      } else {
        folderIds = [...sibFolders, drag.id];
      }
    }
    await this.applyDrop(parentId, folderIds, ifaceIds);
  }

  async moveFolderTo(id: string, parentId: string | null) {
    const f = this.folders.find((x) => x.id === id);
    if (!f) return;
    if ((f.parentId ?? null) === parentId) return;
    if (parentId && isDescendantOrSelf(this.folders, id, parentId)) {
      this.toast("不能把目录移动到它自己的子目录下", "err");
      return;
    }
    const folderIds = [...childrenFolders(this.folders, parentId).map((x) => x.id), id];
    const ifaceIds = childrenInterfaces(this.interfaces, parentId).map((x) => x.id);
    await this.applyDrop(parentId, folderIds, ifaceIds);
  }

  async moveInterfaceTo(id: string, folderId: string | null) {
    const s = this.interfaces.find((x) => x.id === id);
    if (!s) return;
    if ((s.folderId ?? null) === folderId) return;
    const folderIds = childrenFolders(this.folders, folderId).map((x) => x.id);
    const ifaceIds = [
      ...childrenInterfaces(this.interfaces, folderId)
        .map((x) => x.id)
        .filter((x) => x !== id),
      id,
    ];
    await this.applyDrop(folderId, folderIds, ifaceIds);
  }

  // ===================== tabs =====================

  private resetResponseState() {
    this.response = null;
    this.respError = null;
    this.respCancelled = false;
  }

  /** 把标签序列化为可写入 localStorage / 独立窗口快照的普通对象。 */
  private serializeTab(t: TabState) {
    if (t.kind === "interface") return { kind: "interface", key: t.key, interfaceId: t.draft.interfaceId, view: t.view };
    if (t.kind === "case") {
      return {
        kind: "case",
        key: t.key,
        view: "run",
        draft: $state.snapshot(t.draft),
        caseMeta: $state.snapshot(t.caseMeta ?? null),
        caseBaseSig: t.caseBaseSig ?? "",
      };
    }
    if (t.kind === "model") {
      return { kind: "model", key: t.key, view: "run", modelMeta: $state.snapshot(t.modelMeta ?? null), modelBaseSig: t.modelBaseSig ?? "" };
    }
    return { kind: "quick", key: t.key, view: "run", draft: $state.snapshot(t.draft) };
  }

  persistTabs() {
    if (!this.activeProjectId) return;
    // 独立窗口不改写主窗口的标签持久化，避免只含单标签的快照覆盖主窗口标签列表
    if (this.popoutKey && this.activeProjectId === this.popoutProjectId) return;
    const payload = {
      activeKey: this.activeTabKey,
      tabs: this.tabs.map((t) => this.serializeTab(t)),
    };
    try {
      localStorage.setItem("pulse.tabs." + this.activeProjectId, JSON.stringify(payload));
    } catch {
      /* quota exceeded: ignore */
    }
  }

  schedulePersistTabs() {
    if (this.persistTimer !== null) return;
    this.persistTimer = window.setTimeout(() => {
      this.persistTimer = null;
      this.persistTabs();
    }, 300);
  }

  /** 解析单条持久化的标签条目（供主窗口恢复与独立窗口单标签快照共用）。 */
  private parseStoredTab(entry: unknown, projectId: string, seen: Set<string>): TabState | null {
    if (!entry || typeof entry !== "object") return null;
    const raw = entry as Record<string, unknown>;
    const view: TabView = raw.view === "doc" || raw.view === "design" || raw.view === "changes" ? raw.view : "run";
    if (raw.kind === "interface" && typeof raw.interfaceId === "string") {
      const spec = this.interfaces.find((i) => i.id === raw.interfaceId);
      if (!spec) return null;
      const key = "if:" + spec.id;
      if (seen.has(key)) return null;
      seen.add(key);
      return { key, kind: "interface", view, draft: draftFromSpec(spec), saved: cloneSpec(spec) };
    }
    if (raw.kind === "quick" && raw.draft && typeof raw.draft === "object") {
      const key = typeof raw.key === "string" && raw.key.startsWith("quick:") ? raw.key : "quick:" + uid();
      if (seen.has(key)) return null;
      seen.add(key);
      const draft = normalizeDraftFromStorage(raw.draft, projectId, key);
      return { key, kind: "quick", view: "run", draft, saved: null };
    }
    if (raw.kind === "case" && raw.draft && typeof raw.draft === "object" && raw.caseMeta && typeof raw.caseMeta === "object") {
      const cm = raw.caseMeta as Partial<CaseTabMeta>;
      const key = typeof raw.key === "string" && raw.key.startsWith("case:") ? raw.key : "case:new:" + uid();
      if (seen.has(key)) return null;
      seen.add(key);
      const rawD = raw.draft as Partial<Draft>;
      const draft = normalizeDraftFromStorage(raw.draft, projectId, typeof rawD.interfaceId === "string" && rawD.interfaceId ? rawD.interfaceId : key);
      draft.interfaceId = draft.interfaceId.startsWith("case:") ? "" : draft.interfaceId;
      const ifaceId = typeof rawD.interfaceId === "string" ? rawD.interfaceId : "";
      draft.interfaceId = ifaceId;
      if (!ifaceId || !this.interfaces.some((i) => i.id === ifaceId)) return null;
      const meta: CaseTabMeta = {
        caseId: typeof cm.caseId === "string" && cm.caseId ? cm.caseId : null,
        name: typeof cm.name === "string" ? cm.name : "",
        category: typeof cm.category === "string" && cm.category ? cm.category : "正向",
        tags: Array.isArray(cm.tags) ? cm.tags.filter((x): x is string => typeof x === "string") : [],
        note: typeof cm.note === "string" ? cm.note : "",
        enabled: cm.enabled !== false,
        variants: Array.isArray(cm.variants) ? (cm.variants as CaseVariant[]) : [],
        assertions: Array.isArray(cm.assertions) ? (cm.assertions as Assertion[]) : [],
        extracts: Array.isArray(cm.extracts) ? (cm.extracts as ExtractRule[]) : [],
        sortOrder: typeof cm.sortOrder === "number" ? cm.sortOrder : 0,
        createdAt: typeof cm.createdAt === "number" ? cm.createdAt : 0,
      };
      const sig = typeof raw.caseBaseSig === "string" ? raw.caseBaseSig : caseSig(meta, draft);
      return { key, kind: "case", view: "run", draft, saved: this.interfaces.find((i) => i.id === ifaceId) ?? null, caseMeta: meta, caseBaseSig: sig };
    }
    if (raw.kind === "model" && raw.modelMeta && typeof raw.modelMeta === "object") {
      const mm = raw.modelMeta as Partial<ModelTabMeta>;
      const key = typeof raw.key === "string" && raw.key.startsWith("model:") ? raw.key : "model:new:" + uid();
      if (seen.has(key)) return null;
      seen.add(key);
      const meta: ModelTabMeta = {
        modelId: typeof mm.modelId === "string" && mm.modelId ? mm.modelId : null,
        name: typeof mm.name === "string" ? mm.name : "",
        description: typeof mm.description === "string" ? mm.description : "",
        schemaJson: typeof mm.schemaJson === "string" && mm.schemaJson.trim() ? mm.schemaJson : '{"type":"object","properties":{}}',
        createdAt: typeof mm.createdAt === "number" ? mm.createdAt : 0,
      };
      const draft = newQuickDraft(projectId, key);
      draft.name = meta.name || "数据模型";
      const sig = typeof raw.modelBaseSig === "string" ? raw.modelBaseSig : modelMetaSig(meta);
      return { key, kind: "model", view: "run", draft, saved: null, modelMeta: meta, modelBaseSig: sig };
    }
    return null;
  }

  restoreTabs(projectId: string) {
    const stored = loadJson<{ activeKey?: string | null; tabs?: unknown[] }>("pulse.tabs." + projectId, {});
    const list = Array.isArray(stored.tabs) ? stored.tabs : [];
    const tabs: TabState[] = [];
    const seen = new Set<string>();
    for (const entry of list) {
      const tab = this.parseStoredTab(entry, projectId, seen);
      if (tab) tabs.push(tab);
    }
    this.tabs = tabs;
    const storedActive = typeof stored.activeKey === "string" ? stored.activeKey : null;
    this.activeTabKey = tabs.find((t) => t.key === storedActive)?.key ?? tabs[tabs.length - 1]?.key ?? null;
  }

  private activateTabSync(key: string) {
    this.activeTabKey = key;
    this.resetResponseState();
    this.singlePane = "req";
  }

  openInterfaceTab(spec: ApiSpec, view: TabView = "run", persist = true) {
    const key = "if:" + spec.id;
    const existing = this.tabs.find((t) => t.key === key);
    if (existing) {
      if (this.activeTabKey !== key) this.activateTabSync(key);
      existing.view = view;
      this.persistTabs();
      return;
    }
    const tab: TabState = {
      key,
      kind: "interface",
      view,
      draft: draftFromSpec(spec),
      saved: cloneSpec(spec),
    };
    this.tabs = [...this.tabs, tab];
    this.activateTabSync(key);
    if (persist) this.persistTabs();
  }

  async activateTab(key: string) {
    if (this.activeTabKey === key) return;
    if (!this.tabs.some((t) => t.key === key)) return;
    await this.saveDraft();
    this.activateTabSync(key);
    this.persistTabs();
  }

  private quickHasContent(tab: TabState): boolean {
    const d = tab.draft;
    return (
      (d.url.trim() !== "" && d.url.trim() !== "https://") ||
      d.params.some((p) => p.key.trim() || p.value.trim()) ||
      d.headers.some((p) => p.key.trim() || p.value.trim()) ||
      (d.bodyType !== "none" &&
        (d.body.trim() !== "" || d.bodyFields.length > 0 || d.bodyFile !== "" || d.graphqlVariables.trim() !== "")) ||
      d.auth.kind !== "none" ||
      (d.name.trim() !== "" && d.name.trim() !== "快捷请求")
    );
  }

  closeTabs(keys: string[]) {
    const set = new Set(keys);
    if (set.size === 0) return;
    const oldIndex = this.tabs.findIndex((t) => t.key === this.activeTabKey);
    const kept = this.tabs.filter((t) => !set.has(t.key));
    this.tabs = kept;
    this.confirmClose = null;
    if (this.activeTabKey && set.has(this.activeTabKey)) {
      const next = kept[Math.min(Math.max(oldIndex, 0), kept.length - 1)] ?? null;
      this.activeTabKey = next?.key ?? null;
      this.resetResponseState();
      this.singlePane = "req";
    }
    this.persistTabs();
  }

  private nonIfaceTabDirty(tab: TabState): boolean {
    if (tab.kind === "case") return caseSig(tab.caseMeta, tab.draft) !== (tab.caseBaseSig ?? "");
    if (tab.kind === "model") return modelMetaSig(tab.modelMeta) !== (tab.modelBaseSig ?? "");
    return false;
  }

  isTabDirtyForUi(tab: TabState): boolean {
    if (tab.kind === "interface") {
      if (!tab.saved) return false;
      return specSignature(tab.draft) !== specSignature(tab.saved);
    }
    if (tab.kind === "quick") return tab.key === this.activeTabKey && this.dirty;
    return this.nonIfaceTabDirty(tab);
  }

  async requestCloseTab(key: string) {
    const tab = this.tabs.find((t) => t.key === key);
    if (!tab) return;
    if (tab.kind === "interface") {
      if (this.activeTabKey === key) await this.saveDraft();
      this.closeTabs([key]);
      return;
    }
    if (this.nonIfaceTabDirty(tab) || (tab.kind === "quick" && this.quickHasContent(tab))) {
      this.confirmClose = { keys: [key] };
    } else {
      this.closeTabs([key]);
    }
  }

  async requestCloseTabs(keys: string[]) {
    const set = new Set(keys);
    const targets = this.tabs.filter((t) => set.has(t.key));
    if (targets.length === 0) return;
    if (this.activeTab?.kind === "interface" && this.activeTabKey && set.has(this.activeTabKey)) {
      await this.saveDraft();
    }
    const dirtySome = targets.some((t) => (t.kind === "quick" && this.quickHasContent(t)) || this.nonIfaceTabDirty(t));
    if (dirtySome) {
      this.confirmClose = { keys: targets.map((t) => t.key) };
    } else {
      this.closeTabs(targets.map((t) => t.key));
    }
  }

  confirmCloseTabs() {
    if (!this.confirmClose) return;
    this.closeTabs([...this.confirmClose.keys]);
  }

  cancelCloseTabs() {
    this.confirmClose = null;
  }

  cycleTab(delta = 1) {
    if (this.tabs.length < 2) return;
    const idx = this.tabs.findIndex((t) => t.key === this.activeTabKey);
    const next = this.tabs[(idx + delta + this.tabs.length) % this.tabs.length];
    if (next) void this.activateTab(next.key);
  }

  /**
   * 把某个标签拖出为独立窗口：先保证草稿快照写入（接口草稿落库 / 其它标签由 persistTabs 写入 localStorage），
   * 再通知后端创建 `?popout=<key>&project=<id>` 新窗口，最后从当前窗口移除该标签。
   */
  async popoutTab(key: string) {
    if (!this.activeProjectId) return;
    const tab = this.tabs.find((t) => t.key === key);
    if (!tab) return;
    if (tab.kind === "interface") {
      if (this.activeTabKey === key) {
        await this.saveDraft();
      } else {
        const prev = this.activeTabKey;
        this.activeTabKey = key;
        this.resetResponseState();
        await this.saveDraft();
        this.activeTabKey = prev;
      }
    }
    this.persistTabs();
    // 为独立窗口保存单标签快照：主窗口随后会关闭该标签并重写 pulse.tabs.<pid>，
    // 新窗口若直接读主列表可能因时序拿不到被拖出的标签。
    const storedTab = this.tabs.find((t) => t.key === key);
    if (storedTab) {
      try {
        localStorage.setItem(
          "pulse.popout." + key,
          JSON.stringify({ projectId: this.activeProjectId, tab: this.serializeTab(storedTab) }),
        );
      } catch {
        /* quota exceeded: 仅影响独立窗口首次恢复，会回退到读取主标签列表 */
      }
    }
    try {
      await api.openPopoutWindow(key, this.activeProjectId);
      this.closeTabs([key]);
      this.toast("已在新窗口打开该标签", "ok");
    } catch (e) {
      // 打开失败时清理快照，避免残留
      try {
        localStorage.removeItem("pulse.popout." + key);
      } catch {
        /* ignore */
      }
      this.toast("打开独立窗口失败：" + errorText(e), "err");
    }
  }

  setView(view: TabView) {
    const tab = this.activeTab;
    if (!tab || tab.kind !== "interface") return;
    tab.view = view;
    this.schedulePersistTabs();
  }

  async newQuickRequest(seed?: Partial<Draft>) {
    if (!this.activeProjectId) return;
    await this.saveDraft();
    const key = "quick:" + uid();
    const base = newQuickDraft(this.activeProjectId, key);
    const draft: Draft = { ...base, ...(seed ?? {}), interfaceId: key, projectId: this.activeProjectId };
    // 快捷请求的 query 只随 URL 一起发送：种子只给了 params 时同步回写 URL，避免丢参数。
    if (seed && Array.isArray(seed.params) && seed.params.length > 0) {
      draft.url = applyParamsToUrl(draft.url, draft.params);
    }
    const tab: TabState = { key, kind: "quick", view: "run", draft, saved: null };
    this.tabs = [...this.tabs, tab];
    this.activateTabSync(key);
    this.persistTabs();
  }

  openSaveDialog(kind: "quick" | "history", history?: HistoryItem) {
    if (kind === "quick") {
      const d = this.draft;
      if (!d) return;
      this.saveDialog = {
        kind: "quick",
        name: d.name.trim() && d.name.trim() !== "快捷请求" ? d.name.trim() : "快捷请求",
        folderId: d.folderId,
      };
    } else if (history) {
      let fallback = "历史请求";
      try {
        fallback = new URL(history.url).pathname.split("/").filter(Boolean).pop() || "历史请求";
      } catch {
        /* keep fallback */
      }
      const n = history.name?.trim();
      this.saveDialog = {
        kind: "history",
        name: n && n !== "快捷请求" ? n : fallback,
        folderId: null,
        history,
      };
    }
  }

  closeSaveDialog() {
    this.saveDialog = null;
  }

  async saveQuickAsInterface(name: string, folderId: string | null) {
    const tab = this.activeTab;
    if (!tab || !this.activeProjectId) return;
    const d = tab.draft;
    const spec: ApiSpec = {
      id: "",
      projectId: this.activeProjectId,
      folderId,
      name: name.trim() || "未命名接口",
      method: d.method,
      url: d.url,
      params: $state.snapshot(d.params) as KV[],
      headers: $state.snapshot(d.headers) as KV[],
      auth: $state.snapshot(d.auth) as AuthConfig,
      bodyType: d.bodyType,
      bodyRawLang: d.bodyRawLang,
      body: d.body,
      bodyFields: $state.snapshot(d.bodyFields) as BodyField[],
      bodyFile: d.bodyFile,
      graphqlVariables: d.graphqlVariables,
      description: d.description,
      reqTimeoutMs: d.reqTimeoutMs,
      reqFollowRedirects: d.reqFollowRedirects,
      reqSslVerify: d.reqSslVerify,
      status: d.status,
      tags: [...d.tags],
      owner: d.owner,
      designParams: $state.snapshot(d.designParams) as ApiDesignParams,
      createdAt: 0,
      updatedAt: 0,
    };
    try {
      const saved = await api.saveInterface(spec);
      this.interfaces = [...this.interfaces, saved];
      if (saved.folderId) this.revealFolderChain(saved.folderId);
      const key = "if:" + saved.id;
      const idx = this.tabs.findIndex((t) => t.key === tab.key);
      const nextTab: TabState = { key, kind: "interface", view: tab.view, draft: draftFromSpec(saved), saved: cloneSpec(saved) };
      if (idx >= 0) {
        const copy = [...this.tabs];
        copy[idx] = nextTab;
        this.tabs = copy;
      } else {
        this.tabs = [...this.tabs, nextTab];
      }
      this.activeTabKey = key;
      this.saveDialog = null;
      this.persistTabs();
      void this.reloadProjects();
      this.toast(`已保存为接口「${saved.name}」`, "ok");
    } catch (e) {
      this.toast("保存失败：" + errorText(e), "err");
    }
  }

  async saveHistoryAsInterface(name: string, folderId: string | null) {
    const dlg = this.saveDialog;
    if (!dlg || dlg.kind !== "history" || !dlg.history || !this.activeProjectId) return;
    const req = dlg.history.request;
    const body = normalizeBody(req);
    const spec: ApiSpec = {
      id: "",
      projectId: this.activeProjectId,
      folderId,
      name: name.trim() || "未命名接口",
      method: req.method || "GET",
      url: req.url ?? "",
      params: paramsFromUrl(req.url ?? "").map(normalizeKV),
      headers: (req.headers ?? []).map(normalizeKV),
      auth: normalizeAuth(req.auth),
      bodyType: body.bodyType,
      bodyRawLang: body.bodyRawLang,
      body: req.body ?? "",
      bodyFields: body.bodyFields,
      bodyFile: body.bodyFile,
      graphqlVariables: body.graphqlVariables,
      description: "",
      reqTimeoutMs: null,
      reqFollowRedirects: null,
      reqSslVerify: null,
      status: "",
      tags: [],
      owner: "",
      createdAt: 0,
      updatedAt: 0,
    };
    try {
      const saved = await api.saveInterface(spec);
      this.interfaces = [...this.interfaces, saved];
      if (saved.folderId) this.revealFolderChain(saved.folderId);
      await this.saveDraft();
      this.saveDialog = null;
      this.openInterfaceTab(saved, "run", true);
      void this.reloadProjects();
      this.toast(`已另存为接口「${saved.name}」`, "ok");
    } catch (e) {
      this.toast("另存为接口失败：" + errorText(e), "err");
    }
  }

  // ===================== interfaces =====================

  async selectInterface(id: string, force = false) {
    const spec = this.interfaces.find((i) => i.id === id);
    if (!spec) return;
    const key = "if:" + id;
    if (!force && this.activeTabKey === key) return;
    if (this.activeTabKey !== key) await this.saveDraft();
    const existing = this.tabs.find((t) => t.key === key);
    if (existing) {
      if (force) {
        existing.draft = draftFromSpec(spec);
        existing.saved = cloneSpec(spec);
      }
      this.activateTabSync(key);
      this.persistTabs();
      return;
    }
    this.openInterfaceTab(spec, "run", true);
  }

  async createInterface(folderId: string | null = null) {
    if (!this.activeProjectId) return;
    if (folderId && this.collapsedIds[folderId]) this.expandFolder(folderId);
    await this.saveDraft();
    try {
      const spec = await api.saveInterface({
        id: "",
        projectId: this.activeProjectId,
        folderId,
        name: `新建接口 ${this.interfaces.length + 1}`,
        method: "GET",
        url: "",
        params: [],
        headers: [],
        auth: emptyAuth(),
        bodyType: "none",
        bodyRawLang: "",
        body: "",
        bodyFields: [],
        bodyFile: "",
        graphqlVariables: "",
        description: "",
        reqTimeoutMs: null,
        reqFollowRedirects: null,
        reqSslVerify: null,
        status: "",
        tags: [],
        owner: "",
        createdAt: 0,
        updatedAt: 0,
      });
      this.interfaces = [...this.interfaces, spec];
      if (spec.folderId) this.revealFolderChain(spec.folderId);
      this.openInterfaceTab(spec, "run", true);
      void this.reloadProjects();
    } catch (e) {
      this.toast(errorText(e), "err");
    }
  }

  async duplicateInterface(id: string) {
    try {
      const copy = await api.duplicateInterface(id);
      this.interfaces = [...this.interfaces, copy];
      if (copy.folderId) this.revealFolderChain(copy.folderId);
      await this.saveDraft();
      this.openInterfaceTab(copy, "run", true);
      void this.reloadProjects();
      this.toast(`已复制为「${copy.name}」`, "ok");
    } catch (e) {
      this.toast("复制接口失败：" + errorText(e), "err");
    }
  }

  async deleteInterface(id: string) {
    try {
      await api.deleteInterface(id);
      this.interfaces = this.interfaces.filter((i) => i.id !== id);
      const key = "if:" + id;
      const idx = this.tabs.findIndex((t) => t.key === key);
      if (idx >= 0) {
        const wasActive = this.activeTabKey === key;
        const kept = this.tabs.filter((t) => t.key !== key);
        this.tabs = kept;
        if (wasActive) {
          const next = kept[Math.min(idx, kept.length - 1)] ?? null;
          this.activeTabKey = next?.key ?? null;
          this.resetResponseState();
        }
        if (!this.activeTabKey && this.interfaces.length > 0) {
          this.openInterfaceTab(this.interfaces[0], "run", false);
        }
        this.persistTabs();
      }
      void this.reloadProjects();
    } catch (e) {
      this.toast(errorText(e), "err");
    }
  }

  /** 生成与当前请求等价的代码（curl / fetch / axios / python），不发送请求。 */
  async generateCode(lang: string): Promise<string | null> {
    const payload = this.snapshotPayload();
    if (!payload) {
      this.toast("请先打开一个请求", "err");
      return null;
    }
    try {
      return await api.buildCode(payload, lang);
    } catch (e) {
      this.toast("生成代码失败：" + errorText(e), "err");
      return null;
    }
  }

  /** 打开「保存为用例」命名弹窗（对齐 Apifox：命名、分组/标签、同时保存响应、另存为新用例）。 */
  openSaveCaseDialog(tabKey?: string, forceNew = false) {
    const key = tabKey ?? this.activeTabKey ?? "";
    const tab = this.tabs.find((t) => t.key === key);
    if (!tab) {
      this.toast("请先打开一个接口或用例", "err");
      return;
    }
    if (tab.kind === "case" && tab.caseMeta) {
      const meta = tab.caseMeta;
      const spec = this.interfaces.find((i) => i.id === tab.draft.interfaceId);
      const isNew = forceNew || !meta.caseId;
      this.saveCaseDialog = {
        tabKey: tab.key,
        interfaceId: tab.draft.interfaceId,
        isInterfaceSource: false,
        isNew,
        defaultName: isNew && forceNew ? (spec?.name || "接口") : meta.name.trim() || (spec?.name || "接口"),
        category: meta.category || "正向",
        tags: [...meta.tags],
        note: meta.note,
        saveResponse: !!this.saveRespByTabKey[tab.key],
      };
      return;
    }
    if (tab.kind === "interface") {
      const spec = this.interfaces.find((i) => i.id === tab.draft.interfaceId);
      if (!spec) {
        this.toast("请先保存接口后再保存为用例", "err");
        return;
      }
      this.saveCaseDialog = {
        tabKey: tab.key,
        interfaceId: spec.id,
        isInterfaceSource: true,
        isNew: true,
        defaultName: spec.name || tab.draft.name || "接口",
        category: "正向",
        tags: [],
        note: "",
        saveResponse: false,
      };
      return;
    }
    this.toast("请先保存为接口后再保存为用例", "err");
  }

  closeSaveCaseDialog() {
    this.saveCaseDialog = null;
  }

  async confirmSaveCaseDialog(
    form: { name: string; category: string; tags: string[]; note: string; saveResponse: boolean },
    asNew = false,
    silent = false,
  ): Promise<TestCase | null> {
    const dlg = this.saveCaseDialog;
    if (!dlg) return null;
    const name = form.name.trim();
    if (!name) {
      this.toast("请填写用例名称", "err");
      return null;
    }
    const tab = this.tabs.find((t) => t.key === dlg.tabKey);
    const meta = tab?.kind === "case" ? tab.caseMeta : undefined;
    const tags: string[] = [];
    for (const raw of form.tags) {
      const t = (raw ?? "").trim();
      if (t && !tags.includes(t)) tags.push(t);
    }
    const override: RequestOverride = tab ? overrideFromDraftSnapshot(tab.draft) : {
      method: "GET", url: "", baseUrlOverride: "", headers: [], params: [], bodyType: "none", body: "", bodyRawLang: "", auth: normalizeAuth(undefined),
    };
    const payload: TestCase = {
      id: asNew || !meta?.caseId ? "" : meta.caseId,
      projectId: this.activeProjectId ?? "",
      interfaceId: dlg.interfaceId,
      name,
      groupName: "",
      category: form.category.trim() || "正向",
      tags,
      channel: tags[0] ?? "",
      variants: meta ? JSON.parse(JSON.stringify(meta.variants)) : [],
      note: form.note,
      requestOverride: override,
      assertions: meta ? JSON.parse(JSON.stringify(meta.assertions)) : [],
      extracts: meta ? JSON.parse(JSON.stringify(meta.extracts)) : [],
      enabled: meta ? meta.enabled !== false : true,
      sortOrder: meta?.sortOrder ?? 0,
      createdAt: meta?.createdAt ?? 0,
      updatedAt: 0,
    };
    try {
      const saved = await api.saveCase(payload);
      let extraMsg = "";
      if (form.saveResponse && this.response && (this.response.bodyPreview || "").trim()) {
        try {
          const body = this.response.bodyPreview;
          const sk = schemaFromSampleJson(body);
          await api.saveResponseExample({
            id: uid(),
            projectId: this.activeProjectId ?? "",
            interfaceId: dlg.interfaceId,
            name: `${saved.name}（${this.response.status}）`,
            statusCode: this.response.status || 200,
            contentType: this.response.contentType || "application/json",
            body,
            schemaJson: sk.schema || "",
            createdAt: 0,
            updatedAt: 0,
          });
          extraMsg = "，并已保存当前响应为参考响应";
        } catch {
          extraMsg = "（保存响应快照未成功，但用例已保存）";
        }
      }

      const sourceCaseTab = tab && tab.kind === "case" ? tab : null;
      if (sourceCaseTab && !asNew) {
        // 覆盖保存当前用例 Tab：原地更新自身元数据与快照，不动接口 Tab
        const nextMeta = caseMetaFromTestCase(saved);
        const nextKey = "case:" + saved.id;
        const oldKey = sourceCaseTab.key;
        sourceCaseTab.key = nextKey;
        sourceCaseTab.caseMeta = nextMeta;
        sourceCaseTab.caseBaseSig = caseSig(nextMeta, sourceCaseTab.draft);
        if (this.activeTabKey === oldKey) this.activeTabKey = nextKey;
        this.tabs = [...this.tabs];
      }
      this.saveCaseDialog = null;
      this.ensureIfaceCasesExpanded(dlg.interfaceId);
      await this.loadProjectCases();
      if (dlg.isInterfaceSource || asNew || !sourceCaseTab) {
        // 从接口保存为用例 或 另存为新用例：保留源 Tab，新开独立的用例 Tab
        await this.openCaseTabById(saved.id);
      }
      this.persistTabs();
      if (!silent) this.toast(`已保存用例「${saved.name}」${extraMsg}`, "ok");
      return saved;
    } catch (e) {
      this.toast("保存用例失败：" + errorText(e), "err");
      return null;
    }
  }

  /** 用例 Tab 点「保存」（或 Ctrl+S）：已有落库用例直接静默写入当前用例不弹窗；未落库的新用例先弹命名框。 */
  async saveCaseTabDirect(tabKey?: string): Promise<TestCase | null> {
    const key = tabKey ?? this.activeTabKey ?? "";
    const tab = this.tabs.find((t) => t.key === key);
    if (!tab || tab.kind !== "case" || !tab.caseMeta) return null;
    const meta = tab.caseMeta;
    if (!meta.caseId) {
      this.openSaveCaseDialog(tab.key);
      return null;
    }
    const form = {
      name: meta.name.trim() || "未命名用例",
      category: meta.category || "正向",
      tags: [...meta.tags],
      note: meta.note,
      saveResponse: this.saveRespFlagFor(tab.key),
    };
    const dlgBefore = this.saveCaseDialog;
    this.saveCaseDialog = {
      tabKey: tab.key,
      interfaceId: tab.draft.interfaceId,
      isInterfaceSource: false,
      isNew: false,
      defaultName: form.name,
      category: form.category,
      tags: form.tags,
      note: form.note,
      saveResponse: form.saveResponse,
    };
    const saved = await this.confirmSaveCaseDialog(form, false, false);
    if (!saved) this.saveCaseDialog = dlgBefore;
    return saved;
  }

  async openCaseTabById(caseId: string, interfaceId?: string) {
    const key = "case:" + caseId;
    const existing = this.tabs.find((t) => t.key === key);
    if (existing) {
      if (this.activeTabKey !== key) this.activateTabSync(key);
      if (this.module !== "api") this.setModule("api");
      this.persistTabs();
      return;
    }
    let tc = this.projectCases.find((c) => c.id === caseId && c.projectId === this.activeProjectId);
    if (!tc && interfaceId) {
      try {
        const list = await api.listCases(interfaceId);
        tc = list.find((c) => c.id === caseId);
      } catch {
        /* ignore */
      }
    }
    if (!tc) {
      await this.loadProjectCases();
      tc = this.projectCases.find((c) => c.id === caseId);
    }
    if (!tc) {
      this.toast("未找到该用例（可能已被删除）", "err");
      return;
    }
    const spec = this.interfaces.find((i) => i.id === tc.interfaceId);
    if (!spec) {
      this.toast("用例所属接口不存在，请先刷新接口列表", "err");
      return;
    }
    const meta = caseMetaFromTestCase(tc);
    const draft = draftFromSpecAndCase(spec, tc);
    const tab: TabState = {
      key,
      kind: "case",
      view: "run",
      draft,
      saved: cloneSpec(spec),
      caseMeta: meta,
      caseBaseSig: caseSig(meta, draft),
    };
    this.tabs = [...this.tabs, tab];
    this.ensureIfaceCasesExpanded(tc.interfaceId);
    this.activateTabSync(key);
    if (this.module !== "api") this.setModule("api");
    this.persistTabs();
  }

  openNewCaseTab(interfaceId?: string, seedDraft?: Draft) {
    const spec = interfaceId
      ? this.interfaces.find((i) => i.id === interfaceId)
      : (this.activeTab?.kind === "interface" ? this.interfaces.find((i) => i.id === this.activeTab?.draft?.interfaceId) : null) ?? this.interfaces[0];
    if (!spec) {
      this.toast("请先保存一个接口，再为它新建用例", "err");
      return;
    }
    const blankCase = this.tabs.find(
      (t) => t.kind === "case" && !t.caseMeta?.caseId && !(t.caseMeta?.name ?? "").trim() && t.draft.interfaceId === spec.id,
    );
    if (blankCase) {
      this.activateTabSync(blankCase.key);
      if (this.module !== "api") this.setModule("api");
      this.persistTabs();
      return;
    }
    const key = "case:new:" + uid();
    let draft = draftFromSpec(spec);
    if (seedDraft) {
      draft = JSON.parse(JSON.stringify(seedDraft)) as Draft;
      draft.interfaceId = spec.id;
      draft.projectId = spec.projectId;
      draft.folderId = spec.folderId;
    }
    const meta: CaseTabMeta = {
      caseId: null,
      name: "",
      category: "正向",
      tags: [],
      note: "",
      enabled: true,
      variants: [],
      assertions: [],
      extracts: [],
      sortOrder: 0,
      createdAt: 0,
    };
    const tab: TabState = {
      key,
      kind: "case",
      view: "run",
      draft,
      saved: cloneSpec(spec),
      caseMeta: meta,
      caseBaseSig: "",
    };
    this.tabs = [...this.tabs, tab];
    this.ensureIfaceCasesExpanded(spec.id);
    this.activateTabSync(key);
    if (this.module !== "api") this.setModule("api");
    this.persistTabs();
  }

  /** 用例 Tab 内保存（不弹窗，已有名称时静默保存）并执行后端断言/提取，返回执行结果。 */
  async runCaseTabByKey(tabKey: string): Promise<CaseRunResult | null> {
    const tab = this.tabs.find((t) => t.key === tabKey);
    if (!tab || tab.kind !== "case" || !tab.caseMeta) return null;
    if (!tab.caseMeta.name.trim()) {
      this.openSaveCaseDialog(tabKey);
      return null;
    }
    const dlgBefore = this.saveCaseDialog;
    this.saveCaseDialog = {
      tabKey: tab.key,
      interfaceId: tab.draft.interfaceId,
      isInterfaceSource: false,
      isNew: !tab.caseMeta.caseId,
      defaultName: tab.caseMeta.name,
      category: tab.caseMeta.category,
      tags: [...tab.caseMeta.tags],
      note: tab.caseMeta.note,
      saveResponse: false,
    };
    const saved = await this.confirmSaveCaseDialog(
      { name: tab.caseMeta.name, category: tab.caseMeta.category, tags: tab.caseMeta.tags, note: tab.caseMeta.note, saveResponse: false },
      false,
      true,
    );
    if (!saved) {
      this.saveCaseDialog = dlgBefore;
      return null;
    }
    try {
      return await api.runCase(saved.id, this.activeEnvId ?? null);
    } catch (e) {
      this.toast("运行用例失败：" + errorText(e), "err");
      return null;
    }
  }

  async deleteCaseEverywhere(caseId: string) {
    try {
      await api.deleteCase(caseId);
      await this.loadProjectCases();
      this.closeTabs(["case:" + caseId]);
      this.toast("用例已删除", "ok");
    } catch (e) {
      this.toast("删除用例失败：" + errorText(e), "err");
    }
  }

  setSaveRespFlag(tabKey: string, val: boolean) {
    this.saveRespByTabKey = { ...this.saveRespByTabKey, [tabKey]: val };
  }

  saveRespFlagFor(tabKey: string): boolean {
    return !!this.saveRespByTabKey[tabKey];
  }

  // ---------- 数据模型主 Tab ----------
  openModelTab(model?: DataModel) {
    if (!this.activeProjectId) {
      this.toast("请先选择项目", "err");
      return;
    }
    if (model) {
      const key = "model:" + model.id;
      const existing = this.tabs.find((t) => t.key === key);
      if (existing) {
        if (this.activeTabKey !== key) this.activateTabSync(key);
        if (this.module !== "api") this.setModule("api");
        this.persistTabs();
        return;
      }
      const meta: ModelTabMeta = {
        modelId: model.id,
        name: model.name ?? "",
        description: model.description ?? "",
        schemaJson: model.schemaJson || '{"type":"object","properties":{}}',
        createdAt: model.createdAt ?? 0,
      };
      const draft = newQuickDraft(this.activeProjectId, key);
      draft.name = meta.name || "数据模型";
      const tab: TabState = { key, kind: "model", view: "run", draft, saved: null, modelMeta: meta, modelBaseSig: modelMetaSig(meta) };
      this.tabs = [...this.tabs, tab];
      this.activateTabSync(key);
    } else {
      const blank = this.tabs.find((t) => t.kind === "model" && !t.modelMeta?.modelId && !(t.modelMeta?.name ?? "").trim());
      if (blank) {
        this.activateTabSync(blank.key);
        if (this.module !== "api") this.setModule("api");
        this.persistTabs();
        return;
      }
      const key = "model:new:" + uid();
      const meta: ModelTabMeta = {
        modelId: null,
        name: "",
        description: "",
        schemaJson: '{"type":"object","properties":{}}',
        createdAt: 0,
      };
      const draft = newQuickDraft(this.activeProjectId, key);
      draft.name = "新建数据模型";
      const tab: TabState = { key, kind: "model", view: "run", draft, saved: null, modelMeta: meta, modelBaseSig: "" };
      this.tabs = [...this.tabs, tab];
      this.activateTabSync(key);
    }
    if (this.module !== "api") this.setModule("api");
    void this.loadDocsData();
    this.persistTabs();
  }

  async saveModelTab(tabKey: string, meta: ModelTabMeta): Promise<boolean> {
    const tab = this.tabs.find((t) => t.key === tabKey);
    if (!tab || tab.kind !== "model" || !this.activeProjectId) return false;
    const name = meta.name.trim();
    if (!name) {
      this.toast("请填写数据模型名称", "err");
      return false;
    }
    try {
      JSON.parse(meta.schemaJson || "{}");
    } catch {
      this.toast("模型的 JSON Schema 不是合法 JSON，请检查后再保存", "err");
      return false;
    }
    const payload: DataModel = {
      id: meta.modelId ?? "",
      projectId: this.activeProjectId,
      name,
      description: meta.description ?? "",
      schemaJson: meta.schemaJson,
      createdAt: meta.createdAt || 0,
      updatedAt: 0,
    };
    try {
      const saved = await api.saveDataModel(payload);
      const nextMeta: ModelTabMeta = {
        modelId: saved.id,
        name: saved.name,
        description: saved.description ?? "",
        schemaJson: saved.schemaJson || meta.schemaJson,
        createdAt: saved.createdAt ?? Date.now(),
      };
      const nextKey = "model:" + saved.id;
      const oldKey = tab.key;
      tab.key = nextKey;
      tab.modelMeta = nextMeta;
      tab.modelBaseSig = modelMetaSig(nextMeta);
      tab.draft.name = saved.name;
      if (this.activeTabKey === oldKey) this.activeTabKey = nextKey;
      this.tabs = [...this.tabs];
      const { ifaceCount, exCount } = await this.refreshModelCascadeInUi(saved.id);
      this.persistTabs();
      const syncNote = ifaceCount + exCount > 0 ? `，已级联同步 ${ifaceCount} 个接口请求结构、${exCount} 个参考响应` : "";
      this.toast(`数据模型「${saved.name}」已保存${syncNote}`, "ok");
      return true;
    } catch (e) {
      this.toast("保存数据模型失败：" + errorText(e), "err");
      return false;
    }
  }

  /** 模型保存/删除后：后端已完成 $ref 级联落库，这里同步内存列表、已打开接口 Tab 与参考响应面板。 */
  async refreshModelCascadeInUi(changedModelId?: string): Promise<{ ifaceCount: number; exCount: number }> {
    const pid = this.activeProjectId;
    await this.loadDocsData();
    if (!pid) return { ifaceCount: 0, exCount: 0 };
    let refs: ModelReferenceItem[] = [];
    if (changedModelId) {
      try {
        refs = await api.listModelReferences(pid, changedModelId);
      } catch {
        refs = [];
      }
    }
    try {
      const tree = await api.listTree(pid);
      if (this.activeProjectId !== pid) return { ifaceCount: 0, exCount: 0 };
      this.interfaces = tree.interfaces;
      this.folders = tree.folders;
      for (const t of this.tabs) {
        if (t.kind === "model" && changedModelId && t.modelMeta?.modelId === changedModelId) {
          const freshModel = this.dataModels.find((m) => m.id === changedModelId);
          if (freshModel && modelMetaSig(t.modelMeta) === (t.modelBaseSig ?? "")) {
            t.modelMeta = {
              modelId: freshModel.id,
              name: freshModel.name,
              description: freshModel.description ?? "",
              schemaJson: freshModel.schemaJson || t.modelMeta.schemaJson,
              createdAt: freshModel.createdAt ?? t.modelMeta.createdAt,
            };
            t.modelBaseSig = modelMetaSig(t.modelMeta);
            t.draft.name = freshModel.name;
          }
          continue;
        }
        if (t.kind !== "interface" || !t.saved) continue;
        const fresh = tree.interfaces.find((s) => s.id === t.draft.interfaceId);
        if (!fresh) continue;
        if (specSignature(t.draft) === specSignature(t.saved)) {
          Object.assign(t.draft, draftFromSpec(fresh));
          t.saved = cloneSpec(fresh);
        } else if (changedModelId && modelIdFromSchema(fresh.designParams?.bodySchema) === changedModelId) {
          // 有本地未保存修改时，只跟随刷新受影响的引用 Schema，不覆盖用户正在改的 Body 等报文
          t.draft.designParams.bodySchema = fresh.designParams?.bodySchema ?? t.draft.designParams.bodySchema;
        }
      }
      this.tabs = [...this.tabs];
      this.modelCascadeVersion += 1;
      this.persistTabs();
    } catch {
      /* ignore tree refresh errors */
    }
    return {
      ifaceCount: refs.filter((r) => r.kind === "requestBody").length,
      exCount: refs.filter((r) => r.kind === "responseExample").length,
    };
  }

  /** 打开引用某模型的位置（接口设计-Body 或接口设计-参考响应） */
  openModelReference(ref: ModelReferenceItem) {
    const spec = this.interfaces.find((i) => i.id === ref.interfaceId);
    if (!spec) {
      this.toast("未找到引用该模型的接口，请先刷新接口列表", "err");
      return;
    }
    this.openInterfaceTab(spec, "design", true);
    this.designFocusSection = {
      interfaceId: ref.interfaceId,
      section: ref.kind === "responseExample" ? "response" : "requestBody",
      exampleId: ref.exampleId || undefined,
      ts: Date.now(),
    };
  }

  async deleteModelById(modelId: string) {
    try {
      await api.deleteDataModel(modelId);
      await this.refreshModelCascadeInUi();
      this.closeTabs(["model:" + modelId]);
      this.toast("数据模型已删除，原引用位置已自动转为本地快照", "ok");
    } catch (e) {
      this.toast("删除数据模型失败：" + errorText(e), "err");
    }
  }

  async saveDraft(notify = false): Promise<boolean> {
    const tab = this.activeTab;
    if (!tab) return false;
    if (tab.kind !== "interface") {
      if (tab.kind === "quick" && notify) this.openSaveDialog("quick");
      return false;
    }
    if (!tab.saved) return false;
    if (!this.dirty) {
      if (notify) this.toast("已是最新", "ok");
      return false;
    }
    const d = tab.draft;
    const spec: ApiSpec = {
      id: tab.saved.id,
      projectId: d.projectId,
      folderId: d.folderId,
      name: d.name.trim() || "未命名接口",
      method: d.method,
      url: d.url,
      params: $state.snapshot(d.params) as KV[],
      headers: $state.snapshot(d.headers) as KV[],
      auth: $state.snapshot(d.auth) as AuthConfig,
      bodyType: d.bodyType,
      bodyRawLang: d.bodyRawLang,
      body: d.body,
      bodyFields: $state.snapshot(d.bodyFields) as BodyField[],
      bodyFile: d.bodyFile,
      graphqlVariables: d.graphqlVariables,
      description: d.description,
      reqTimeoutMs: d.reqTimeoutMs,
      reqFollowRedirects: d.reqFollowRedirects,
      reqSslVerify: d.reqSslVerify,
      status: d.status,
      tags: [...d.tags],
      owner: d.owner,
      designParams: $state.snapshot(d.designParams) as ApiDesignParams,
      createdAt: tab.saved.createdAt,
      updatedAt: 0,
    };
    try {
      const savedSpec = await api.saveInterface(spec);
      const idx = this.interfaces.findIndex((i) => i.id === savedSpec.id);
      if (idx >= 0) this.interfaces[idx] = savedSpec;
      else this.interfaces = [...this.interfaces, savedSpec];
      tab.saved = cloneSpec(savedSpec);
      if (d.name.trim() === "") d.name = savedSpec.name;
      if (notify) this.toast("已保存", "ok");
      this.schedulePersistTabs();
      return true;
    } catch (e) {
      this.toast("保存失败：" + errorText(e), "err");
      return false;
    }
  }

  // ===================== selftest real-run & generation =====================
  selftestRun = $state({
    running: false,
    done: 0,
    total: 0,
    currentLabel: "",
    cancelRequested: false,
  });

  cancelSelftestRun() {
    this.selftestRun.cancelRequested = true;
  }

  /** 批量实测自测条目中的接口/用例步骤（跑 run_case 带断言/脚本，或裸接口状态码），自动汇总场景状态并落库返回最新 items。 */
  async runSelftestItems(
    sourceItems: SelfTestItem[],
    itemIds?: string[],
  ): Promise<{ updated: SelfTestItem[]; ranSteps: number; failSteps: number; skippedManual: number }> {
    if (this.selftestRun.running) {
      this.toast("已有自测任务正在执行中，请稍候或先点「停止」", "err");
      return { updated: [], ranSteps: 0, failSteps: 0, skippedManual: 0 };
    }
    const idSet = itemIds ? new Set(itemIds) : null;
    const targets = sourceItems.filter((it) => it.id && !it.id.startsWith("draft-") && (!idSet || idSet.has(it.id)));
    const routeLabel = this.envStack.routeId === "gateway" ? "网关" : this.envStack.routeId === "direct" ? "直连" : this.envStack.routeId === "sidecar" ? "边车" : "默认";
    const envSnapshot = `${this.activeEnv?.name || "默认环境"} · ${routeLabel}`;

    let totalSteps = 0;
    for (const it of targets) for (const s of it.steps ?? []) if (s.caseId || s.interfaceId) totalSteps++;

    this.selftestRun = { running: true, done: 0, total: totalSteps, currentLabel: "准备执行…", cancelRequested: false };
    const updated: SelfTestItem[] = [];
    let ranSteps = 0;
    let failSteps = 0;
    let skippedManual = 0;
    let ifaceList = this.interfaces;
    const envId = this.activeEnvId || null;

    try {
      for (const src of targets) {
        if (this.selftestRun.cancelRequested) break;
        const it = $state.snapshot(src) as SelfTestItem;
        this.selftestRun.currentLabel = `正在自测：${it.title}`;
        for (const s of it.steps ?? []) {
          if (this.selftestRun.cancelRequested) break;
          if (!s.caseId && !s.interfaceId) {
            skippedManual++;
            continue;
          }
          this.selftestRun.currentLabel = `执行 ${ranSteps + skippedManual + 1}/${totalSteps + skippedManual}：${it.title}`;
          if (s.caseId) {
            try {
              const res = await api.runCase(s.caseId, envId);
              const asserts = res.assertions ?? [];
              const passA = asserts.filter((a) => a.passed).length;
              const failedA = asserts.filter((a) => !a.passed);
              s.caseId = res.caseId || s.caseId;
              s.interfaceId = res.interfaceId || s.interfaceId;
              s.execSource = "case";
              s.httpStatus = res.status ?? 0;
              s.durationMs = Math.round((res.totalMs ?? 0) * 10) / 10;
              s.assertTotal = asserts.length;
              s.assertPass = passA;
              s.assertFailMsg = failedA.map((a) => a.message).filter(Boolean).join("；").slice(0, 240);
              s.lastRunAt = Date.now();
              s.finalUrl = res.actualUrl || "";
              s.envSnapshot = envSnapshot;
              s.status = res.ok ? "pass" : "fail";
              const method = (res.method || "GET").toUpperCase();
              if (!s.action.trim()) s.action = `调用 ${method} 验证（用例「${res.name}」）`;
              s.actual = res.ok
                ? `HTTP ${s.httpStatus} · ${Math.round(s.durationMs)}ms${asserts.length ? ` · 断言 ${passA}/${asserts.length} 通过` : " · 未配断言按状态码通过"}`
                : `未通过：${res.error || s.assertFailMsg || `HTTP ${s.httpStatus}`}（断言 ${passA}/${asserts.length}）`;
              s.evidence = [
                `执行方式：测试用例实测（含前置/后置脚本与断言）`,
                `用例名称：${res.name}`,
                `实际请求：${method} ${s.finalUrl}`,
                `执行环境：${envSnapshot}`,
                `HTTP 状态：${s.httpStatus} ｜ 耗时：${Math.round(s.durationMs)} ms`,
                `断言结果：${passA} / ${asserts.length} 通过`,
                ...(asserts.length
                  ? ["--- 断言明细 ---", ...asserts.map((a) => `${a.passed ? "[PASS]" : "[FAIL]"} ${a.kind}：${a.message}${!a.passed && (a.expected || a.actual) ? `（预期=${a.expected} 实际=${a.actual}）` : ""}`)]
                  : []),
                "--- 响应片段 ---",
                (res.responseBody || res.responsePreview || "").slice(0, 1600),
              ].join("\n");
            } catch (e) {
              s.execSource = "case";
              s.status = "fail";
              s.httpStatus = 0;
              s.lastRunAt = Date.now();
              s.envSnapshot = envSnapshot;
              s.actual = "用例执行异常：" + errorText(e).slice(0, 120);
              s.evidence = `用例执行异常：\n${errorText(e)}\n执行环境：${envSnapshot}`;
            }
            if (s.status === "fail") failSteps++;
            ranSteps++;
          } else if (s.interfaceId) {
            let spec = ifaceList.find((x) => x.id === s.interfaceId);
            if (!spec && this.activeProjectId) {
              try {
                ifaceList = await api.listInterfaces(this.activeProjectId);
                this.interfaces = ifaceList;
                spec = ifaceList.find((x) => x.id === s.interfaceId);
              } catch {
                /* ignore */
              }
            }
            if (!spec) {
              s.status = "fail";
              s.execSource = "interface";
              s.lastRunAt = Date.now();
              s.envSnapshot = envSnapshot;
              s.actual = "关联接口不存在或已删除";
              s.evidence = `未找到接口 ID：${s.interfaceId}`;
              failSteps++;
              ranSteps++;
            } else {
              try {
                const res = await api.sendRequest({
                  requestId: uid(),
                  projectId: this.activeProjectId ?? spec.projectId,
                  interfaceId: spec.id,
                  baseUrlOverride: (spec.designParams?.baseUrlOverride ?? "").trim(),
                  name: spec.name,
                  method: spec.method,
                  url: spec.url,
                  headers: spec.headers.map((h) => ({ ...h })),
                  auth: spec.auth,
                  bodyType: spec.bodyType,
                  body: spec.body,
                  bodyRawLang: spec.bodyRawLang,
                  bodyFields: spec.bodyFields ?? [],
                  bodyFile: spec.bodyFile ?? "",
                  graphqlVariables: spec.graphqlVariables ?? "",
                  envId,
                  saveHistory: true,
                  timeoutMs: null,
                  followRedirects: null,
                  sslVerify: null,
                });
                const isOk = res.status >= 200 && res.status < 300;
                s.execSource = "interface";
                s.httpStatus = res.status;
                s.durationMs = Math.round((res.totalMs ?? 0) * 10) / 10;
                s.assertTotal = 0;
                s.assertPass = 0;
                s.assertFailMsg = "";
                s.lastRunAt = Date.now();
                s.finalUrl = res.finalUrl || spec.url;
                s.envSnapshot = envSnapshot;
                s.status = isOk ? "pass" : "fail";
                s.actual = `HTTP ${res.status} · ${Math.round(s.durationMs)}ms（裸接口直跑，仅按状态码判定）`;
                s.evidence = [
                  `执行方式：接口直接执行（未绑定测试用例断言）`,
                  `实际请求：${spec.method} ${s.finalUrl}`,
                  `执行环境：${envSnapshot}`,
                  `HTTP 状态：${res.status} ｜ 耗时：${Math.round(s.durationMs)} ms`,
                  "--- 响应片段 ---",
                  (res.bodyPreview || "").slice(0, 1200),
                ].join("\n");
              } catch (e) {
                s.execSource = "interface";
                s.status = "fail";
                s.httpStatus = 0;
                s.lastRunAt = Date.now();
                s.envSnapshot = envSnapshot;
                s.actual = "接口调用失败：" + errorText(e).slice(0, 120);
                s.evidence = `接口调用失败：\n${errorText(e)}\n执行环境：${envSnapshot}`;
              }
              if (s.status === "fail") failSteps++;
              ranSteps++;
            }
          }
          this.selftestRun.done++;
          await new Promise((r) => setTimeout(r, 16));
        }

        // 按步骤汇总场景状态（规则与详情页「按步骤汇总」一致）
        const sts = (it.steps ?? []).map((s) => s.status);
        if (sts.length > 0) {
          if (sts.every((x) => x === "pass")) it.status = "pass";
          else if (sts.some((x) => x === "fail")) it.status = "fail";
          else if (sts.some((x) => x === "block")) it.status = "block";
          else if (sts.every((x) => x === "pending")) it.status = "pending";
          else it.status = "partial";
        }
        try {
          const saved = await api.saveSelftestItem(it);
          updated.push(saved);
        } catch (e) {
          this.toast("保存自测实测结果失败：" + errorText(e), "err");
        }
      }
    } finally {
      const wasCancelled = this.selftestRun.cancelRequested;
      this.selftestRun.running = false;
      this.selftestRun.currentLabel = "";
      this.selftestRun.cancelRequested = false;
      if (updated.length > 0) {
        this.toast(
          `${wasCancelled ? "已停止：" : "自测完成："}实测 ${updated.length} 个场景，通过 ${updated.filter((i) => i.status === "pass").length} 个，未通过/待确认 ${updated.filter((i) => i.status !== "pass").length} 个${skippedManual ? `（跳过 ${skippedManual} 个纯手测步骤）` : ""}`,
          failSteps > 0 ? "err" : "ok",
        );
      }
    }
    return { updated, ranSteps, failSteps, skippedManual };
  }

  /** 从候选接口/用例批量生成自测场景并落库；runImmediately 为 true 时紧接着自动实测。 */
  async generateSelftestScenarios(
    reportId: string,
    projectId: string,
    candidates: GenSourceCandidate[],
    opts: { priority: string; fixedCategory?: string; existingItems: SelfTestItem[]; runImmediately?: boolean },
  ): Promise<{ created: SelfTestItem[]; skipped: number }> {
    const { items, skipped } = itemsFromCandidates(candidates, {
      reportId,
      projectId,
      priority: opts.priority,
      fixedCategory: opts.fixedCategory,
      existingItems: opts.existingItems,
      makeStepId: () => uid(),
    });
    const created: SelfTestItem[] = [];
    for (const it of items) {
      try {
        created.push(await api.saveSelftestItem(it));
      } catch (e) {
        this.toast("生成场景落库失败：" + errorText(e), "err");
      }
    }
    if (opts.runImmediately && created.length > 0) {
      const res = await this.runSelftestItems(created);
      const map = new Map(res.updated.map((u) => [u.id, u]));
      return { created: created.map((c) => map.get(c.id) ?? c), skipped };
    }
    return { created, skipped };
  }

  // ===================== environments =====================

  async loadEnvStack(projectId?: string) {
    const pid = projectId ?? this.activeProjectId;
    if (!pid) {
      this.envStack = { overlayIds: [], routeId: "", customRoutes: [] };
      return;
    }
    try {
      const stack = await api.getEnvStack(pid);
      if (this.activeProjectId === pid) this.envStack = stack;
    } catch {
      // 读取失败时保持空组合，不阻塞项目切换
    }
  }

  async setEnvStack(next: EnvStack) {
    const pid = this.activeProjectId;
    const prev = this.envStack;
    const seq = ++this.envStackSaveSeq;
    this.envStack = next;
    if (!pid) return;
    try {
      const saved = await api.saveEnvStack(pid, next);
      // 防并发保存乱序回包覆盖新状态：只应用最新一次保存结果
      if (seq === this.envStackSaveSeq && this.activeProjectId === pid) this.envStack = saved;
    } catch (e) {
      if (seq === this.envStackSaveSeq && this.activeProjectId === pid) this.envStack = prev;
      this.toast("保存环境组合失败：" + errorText(e), "err");
    }
  }

  async setOverlayIds(ids: string[]) {
    await this.setEnvStack({ ...this.envStack, overlayIds: ids });
  }

  async setRouteId(routeId: string) {
    await this.setEnvStack({ ...this.envStack, routeId });
  }

  /** 环境配置页初始聚焦区域（main=主视图 / ports=端口表 / vars=原始变量） */
  envModalFocus = $state<"main" | "ports" | "vars">("main");

  openEnvConfig(focus: "main" | "ports" | "vars" = "main") {
    this.envModalFocus = focus;
    this.modal = "envStack";
  }

  /** 选择请求入口：选网关/直连/边车时自动开启 IP+端口组合模式（无需用户手动勾开关）。 */
  async selectChannelQuick(routeId: string) {
    const needCompose = routeId === "gateway" || routeId === "direct" || routeId === "sidecar";
    await this.setEnvStack({
      ...this.envStack,
      routeId,
      hostCompose: needCompose ? true : this.envStack.hostCompose,
    });
  }

  /** 输入 IP 即新增一个基础环境（自动写 host 与 scheme://IP 形式的 baseUrl，并开启端口组合模式）。 */
  async addBaseEnvByIp(ipRaw: string, nameRaw = ""): Promise<Environment | null> {
    const pid = this.activeProjectId;
    if (!pid) return null;
    const hs = extractHostAndScheme(ipRaw, "");
    if (!hs || !hs.host) {
      this.toast("请输入有效 IP（如 192.168.10.20）", "err");
      return null;
    }
    try {
      const saved = await api.saveEnvironment({
        id: uid(),
        projectId: pid,
        name: nameRaw.trim() || hs.host,
        kind: "base",
        variables: [
          { key: "host", value: hs.host, enabled: true, description: "本环境 IP" },
          { key: "baseUrl", value: `${hs.scheme}://${hs.host}`, enabled: true, description: "默认地址（切网关/直连/边车时按端口表自动拼端口）" },
        ],
        createdAt: 0,
        updatedAt: 0,
      });
      await this.reloadEnvironments();
      await this.setEnvStack({ ...this.envStack, hostCompose: true });
      this.setActiveEnv(saved.id);
      this.toast(`已添加环境「${saved.name}」（${hs.host}）`, "ok");
      return saved;
    } catch (e) {
      this.toast("添加环境失败：" + errorText(e), "err");
      return null;
    }
  }

  /** 直接修改某基础环境的名称与 IP（同步写回 host 与 baseUrl 主机部分，保留其他自定义变量）。 */
  async updateBaseEnvIpName(envId: string, nameRaw: string, ipRaw: string): Promise<boolean> {
    const env = this.environments.find((e) => e.id === envId);
    if (!env || (env.kind ?? "base") === "overlay") return false;
    const oldBase = env.variables.find((v) => v.enabled && v.key.trim() === "baseUrl")?.value || "";
    const hs = extractHostAndScheme(ipRaw, oldBase);
    if (!hs || !hs.host) {
      this.toast("IP 格式不正确，未保存", "err");
      return false;
    }
    const vars = env.variables.map((v) => ({ ...v }));
    const upsert = (k: string, value: string, desc: string) => {
      const i = vars.findIndex((v) => v.key.trim() === k);
      if (i >= 0) vars[i] = { ...vars[i], value, enabled: true };
      else vars.push({ key: k, value, enabled: true, description: desc });
    };
    upsert("host", hs.host, "本环境 IP");
    upsert("baseUrl", `${hs.scheme}://${hs.host}`, "默认地址（按端口表自动拼端口）");
    try {
      await api.saveEnvironment({
        ...env,
        name: nameRaw.trim() || hs.host,
        kind: "base",
        variables: vars,
      });
      await this.reloadEnvironments();
      return true;
    } catch (e) {
      this.toast("保存环境 IP 失败：" + errorText(e), "err");
      return false;
    }
  }

  /** 删除环境并清理引用它的叠加层引用。 */
  async removeEnvironmentById(envId: string): Promise<void> {
    try {
      await api.deleteEnvironment(envId);
      const st = this.envStack;
      if (st.overlayIds.includes(envId)) {
        await this.setEnvStack({ ...st, overlayIds: st.overlayIds.filter((x) => x !== envId) });
      }
      await this.reloadEnvironments();
      this.toast("已删除该配置", "ok");
    } catch (e) {
      this.toast("删除环境失败：" + errorText(e), "err");
    }
  }

  /** 将搜索选中的前置 URL 指定给当前接口/用例（写入 baseUrlOverride，只影响当前请求，不改动全局环境与通道）。 */
  async applyPrefixUrlToCurrent(baseUrl: string, tabKey?: string): Promise<boolean> {
    const key = tabKey ?? this.activeTabKey ?? "";
    const tab = this.tabs.find((t) => t.key === key);
    if (!tab || (tab.kind !== "interface" && tab.kind !== "case" && tab.kind !== "quick")) return false;
    const clean = baseUrl.trim().replace(/\/+$/, "");
    if (!clean) return false;
    if (!tab.draft.designParams) {
      tab.draft.designParams = { query: [], headers: [], path: [], bodySchema: "", baseUrlOverride: clean };
    } else {
      tab.draft.designParams.baseUrlOverride = clean;
    }
    if (tab.kind === "interface" && tab.saved) {
      const wasActive = this.activeTabKey === tab.key;
      if (wasActive) await this.saveDraft(false);
      else {
        // 非激活 Tab 也落库其覆盖字段，避免切回丢失
        const spec: ApiSpec = { ...cloneSpec(tab.saved), designParams: $state.snapshot(tab.draft.designParams) as ApiDesignParams };
        try {
          await api.saveInterface(spec);
        } catch (e) {
          this.toast("前置地址已暂存到草稿，保存接口后生效：" + errorText(e), "err");
        }
      }
      this.toast(`已指定当前接口前置地址：${clean}`, "ok");
    } else if (tab.kind === "case") {
      if (tab.caseMeta?.caseId) {
        await this.saveCaseTabDirect(tab.key);
      }
      this.toast(`已指定当前用例前置地址：${clean}`, "ok");
    } else {
      this.schedulePersistTabs();
      this.toast(`已指定前置地址：${clean}`, "ok");
    }
    return true;
  }

  /** 清除当前请求的前置 URL 覆盖，恢复跟随环境与请求入口。 */
  async clearPrefixUrlOverride(tabKey?: string): Promise<void> {
    const key = tabKey ?? this.activeTabKey ?? "";
    const tab = this.tabs.find((t) => t.key === key);
    if (!tab) return;
    if (tab.draft.designParams) tab.draft.designParams.baseUrlOverride = "";
    if (tab.kind === "interface" && tab.saved) {
      if (this.activeTabKey === tab.key) await this.saveDraft(false);
    } else if (tab.kind === "case" && tab.caseMeta?.caseId) {
      await this.saveCaseTabDirect(tab.key);
    } else {
      this.schedulePersistTabs();
    }
    this.toast("已恢复跟随当前环境与请求入口的前置地址", "ok");
  }

  /** 全局切换环境与请求入口（影响项目内所有跟随默认配置的接口）。 */
  async applyGlobalPrefixTarget(envId: string, channelId: string, clearOverrideTabKey?: string) {
    await this.setActiveEnv(envId);
    await this.setRouteId(channelId);
    if (clearOverrideTabKey) {
      const tab = this.tabs.find((t) => t.key === clearOverrideTabKey);
      if (tab?.draft.designParams) tab.draft.designParams.baseUrlOverride = "";
      if (tab?.kind === "interface" && tab.saved) {
        if (this.activeTabKey === tab.key) await this.saveDraft(false);
      } else if (tab?.kind === "case" && tab.caseMeta?.caseId) {
        await this.saveCaseTabDirect(tab.key);
      }
    }
    this.toast(`已全局切换环境与请求入口`, "ok");
  }

  /** 直接写入当前主环境的某个变量（供网关/直连等入口地址在下拉里直接填写，免配置“变量骨架”） */
  async upsertActiveBaseEnvVar(key: string, value: string): Promise<boolean> {
    const env = this.activeEnv && (this.activeEnv.kind ?? "base") !== "overlay" ? this.activeEnv : (this.baseEnvs[0] ?? null);
    if (!env) {
      this.toast("请先选择一个环境再填写入口地址", "err");
      return false;
    }
    const k = key.trim();
    if (!k) return false;
    const vars = env.variables.map((v) => ({ ...v }));
    const idx = vars.findIndex((v) => v.key.trim() === k);
    if (idx >= 0) vars[idx] = { ...vars[idx], value, enabled: true };
    else vars.push({ key: k, value, enabled: true, description: "" });
    try {
      await api.saveEnvironment({ ...env, kind: env.kind ?? "base", variables: vars });
      await this.reloadEnvironments();
      return true;
    } catch (e) {
      this.toast("保存入口地址失败：" + errorText(e), "err");
      return false;
    }
  }

  setActiveEnv(id: string) {
    // 防止把叠加层选为主环境；若传入叠加层则忽略并选中第一个主环境
    const env = this.environments.find((e) => e.id === id);
    const isOverlay = env?.kind === "overlay";
    const val = isOverlay ? (this.baseEnvs[0]?.id ?? null) : id || null;
    this.activeEnvId = val;
    if (this.activeProjectId) {
      localStorage.setItem("pulse.env." + this.activeProjectId, val ?? "");
    }
  }

  async saveEnvironments(next: Environment[], removedIds: string[]) {
    const pid = this.activeProjectId;
    if (!pid) return;
    try {
      for (const id of removedIds) await api.deleteEnvironment(id);
      for (const env of next) {
        await api.saveEnvironment({
          id: env.id,
          projectId: pid,
          name: env.name.trim() || "未命名环境",
          kind: env.kind ?? "base",
          variables: env.variables,
          createdAt: env.createdAt,
          updatedAt: env.updatedAt,
        });
      }
      this.environments = await api.listEnvironments(pid);
      if (!this.environments.some((e) => e.id === this.activeEnvId && (e.kind ?? "base") !== "overlay")) {
        this.activeEnvId = this.baseEnvs[0]?.id ?? null;
      }
      await this.loadEnvStack(pid);
      this.modal = null;
      this.toast("环境已保存", "ok");
    } catch (e) {
      this.toast("保存环境失败：" + errorText(e), "err");
    }
  }

  /** Re-read environments from SQLite (used after OAuth 2.0 token write-back mutates env variables). */
  async reloadEnvironments() {
    const pid = this.activeProjectId;
    if (!pid) return;
    try {
      const envs = await api.listEnvironments(pid);
      if (this.activeProjectId !== pid) return;
      this.environments = envs;
      if (!envs.some((e) => e.id === this.activeEnvId && (e.kind ?? "base") !== "overlay")) {
        this.activeEnvId = envs.find((e) => (e.kind ?? "base") !== "overlay")?.id ?? null;
      }
      await this.loadEnvStack(pid);
    } catch {
      /* ignore */
    }
  }

  // ===================== cookies =====================

  async reloadCookies() {
    const pid = this.activeProjectId;
    if (!pid) {
      this.cookies = [];
      return;
    }
    try {
      const list = await api.listCookies(pid);
      if (this.activeProjectId === pid) this.cookies = list;
    } catch {
      /* ignore */
    }
  }

  /** Persist the cookie table edited in CookiesModal: deletions, identity changes, then upserts. */
  async saveCookies(next: Cookie[]): Promise<boolean> {
    const pid = this.activeProjectId;
    if (!pid) return false;
    for (const c of next) {
      if (!c.domain.trim() || !c.name.trim()) {
        this.toast("Cookie 的域和名称不能为空", "err");
        return false;
      }
    }
    try {
      const orig = $state.snapshot(this.cookies) as Cookie[];
      const nextById = new Map(next.map((c) => [c.id, c]));
      for (const o of orig) {
        const n = nextById.get(o.id);
        const changed =
          !!n &&
          (o.domain.trim().toLowerCase() !== n.domain.trim().toLowerCase() ||
            o.name !== n.name ||
            (o.path || "/") !== (n.path || "/"));
        if (!n || changed) await api.deleteCookie(o.id);
      }
      for (const c of next) {
        await api.saveCookie({ ...c, projectId: pid });
      }
      this.cookies = await api.listCookies(pid);
      this.modal = null;
      this.toast("Cookies 已保存", "ok");
      return true;
    } catch (e) {
      this.toast("保存 Cookies 失败：" + errorText(e), "err");
      return false;
    }
  }

  async clearOAuthTokens() {
    try {
      const n = await api.clearOAuthTokens(this.activeEnvId);
      this.toast(n > 0 ? `已清除 ${n} 个 OAuth 令牌缓存` : "当前没有缓存的 OAuth 令牌", "ok");
    } catch (e) {
      this.toast("清除令牌缓存失败：" + errorText(e), "err");
    }
  }

  // ===================== sending =====================

  private startTimer(started: number) {
    this.stopTimer();
    this.timer = window.setInterval(() => {
      this.elapsedMs = performance.now() - started;
    }, 80);
  }

  private stopTimer() {
    if (this.timer !== null) {
      window.clearInterval(this.timer);
      this.timer = null;
    }
  }

  private snapshotPayload(reqId?: string): RequestPayload | null {
    const d = this.draft;
    if (!d) return null;
    const tab = this.activeTab;
    return {
      requestId: reqId ?? uid(),
      projectId: this.activeProjectId ?? d.projectId,
      interfaceId: tab?.kind === "interface" ? d.interfaceId : null,
      name: d.name || (tab?.kind === "quick" ? "快捷请求" : "未命名接口"),
      method: d.method,
      url: d.url,
      baseUrlOverride: (d.designParams?.baseUrlOverride ?? "").trim(),
      headers: $state.snapshot(d.headers) as KV[],
      auth: $state.snapshot(d.auth) as AuthConfig,
      bodyType: d.bodyType,
      bodyRawLang: d.bodyRawLang,
      body: d.body,
      bodyFields: $state.snapshot(d.bodyFields) as BodyField[],
      bodyFile: d.bodyFile,
      graphqlVariables: d.graphqlVariables,
      envId: this.activeEnvId,
      timeoutMs: d.reqTimeoutMs,
      followRedirects: d.reqFollowRedirects,
      sslVerify: d.reqSslVerify,
      saveHistory: true,
      tempVars: this.payloadTempVars(),
    };
  }

  async copyCurl() {
    const payload = this.snapshotPayload();
    if (!payload) return;
    try {
      const curl = await api.buildCurl(payload);
      if (await copyText(curl)) this.toast("已复制 cURL 命令", "ok");
      else this.toast("复制失败：剪贴板不可用", "err");
    } catch (e) {
      this.toast("生成 cURL 失败：" + errorText(e), "err");
    }
  }

  async copyUrl() {
    const d = this.draft;
    if (!d || !d.url.trim()) {
      this.toast("URL 为空，无法复制", "err");
      return;
    }
    let out = d.url;
    try {
      out = await api.resolveRequestUrl(d.url, this.activeProjectId, this.activeEnvId, d.interfaceId);
    } catch {
      // 解析失败（如未配置 baseUrl）时仍复制原文
    }
    if (await copyText(out)) this.toast("已复制 URL", "ok");
    else this.toast("复制失败：剪贴板不可用", "err");
  }

  async copyHistoryCurl(item: HistoryItem) {
    const req = item.request;
    const body = normalizeBody(req);
    const payload: RequestPayload = {
      requestId: uid(),
      projectId: this.activeProjectId,
      interfaceId: null,
      name: item.name || "历史请求",
      method: req.method || "GET",
      url: req.url ?? "",
      headers: (req.headers ?? []).map(normalizeKV),
      auth: normalizeAuth(req.auth),
      bodyType: body.bodyType,
      bodyRawLang: body.bodyRawLang,
      body: req.body ?? "",
      bodyFields: body.bodyFields,
      bodyFile: body.bodyFile,
      graphqlVariables: body.graphqlVariables,
      envId: this.activeEnvId,
      timeoutMs: null,
      followRedirects: null,
      sslVerify: null,
      saveHistory: false,
      tempVars: this.payloadTempVars(),
    };
    try {
      const curl = await api.buildCurl(payload);
      if (await copyText(curl)) this.toast("已复制 cURL 命令", "ok");
      else this.toast("复制失败：剪贴板不可用", "err");
    } catch (e) {
      this.toast("生成 cURL 失败：" + errorText(e), "err");
    }
  }

  async send() {
    const tab = this.activeTab;
    if (!tab || this.sending) return;
    await this.saveDraft();
    const draft = this.draft;
    if (!draft) return;

    const reqId = uid();
    const payload = this.snapshotPayload(reqId);
    if (!payload) return;
    this.requestId = reqId;
    this.sending = true;
    this.elapsedMs = 0;
    this.response = null;
    this.respError = null;
    this.respCancelled = false;
    if (this.splitMode === "none") this.singlePane = "resp";
    const started = performance.now();
    this.startTimer(started);

    try {
      const res = await api.sendRequest(payload);
      if (this.requestId === reqId) {
        this.elapsedMs = performance.now() - started;
        this.response = res;
        this.sending = false;
      }
      void this.refreshHistory();
      void this.reloadCookies();
      if (draft.auth.kind === "oauth2" && draft.auth.writeBackEnv) void this.reloadEnvironments();
    } catch (e) {
      const msg = errorText(e);
      if (draft.auth.kind === "oauth2" && draft.auth.writeBackEnv) void this.reloadEnvironments();
      if (this.requestId === reqId) {
        this.elapsedMs = performance.now() - started;
        this.sending = false;
        if (msg.includes("取消")) this.respCancelled = true;
        else {
          this.respError = msg;
          if (msg.includes("未找到 Node.js")) this.openNodeGuide();
        }
      }
    } finally {
      if (this.requestId === reqId) this.stopTimer();
    }
  }

  async cancel() {
    if (this.requestId) {
      try {
        await api.cancelRequest(this.requestId);
      } catch {
        /* ignore */
      }
    }
  }

  // ===================== history & favorites (P1-5) =====================

  /** 把界面筛选状态翻译成后端查询条件：状态段 / 时间范围在本地换算为状态码上下限与起始时间。 */
  private historyQueryFilter(): {
    keyword: string;
    method: string;
    statusMin: number | null;
    statusMax: number | null;
    errorOnly: boolean;
    from: number | null;
    to: number | null;
  } {
    const f = this.historyFilter;
    let statusMin: number | null = null;
    let statusMax: number | null = null;
    let errorOnly = false;
    if (f.statusKey === "error") errorOnly = true;
    else if (f.statusKey === "ok") {
      statusMin = 200;
      statusMax = 299;
    } else if (f.statusKey === "redirect") {
      statusMin = 300;
      statusMax = 399;
    } else if (f.statusKey === "client") {
      statusMin = 400;
      statusMax = 499;
    } else if (f.statusKey === "server") {
      statusMin = 500;
      statusMax = 599;
    }
    let from: number | null = null;
    const now = Date.now();
    if (f.timeKey === "1h") from = now - 3_600_000;
    else if (f.timeKey === "today") {
      const d = new Date();
      d.setHours(0, 0, 0, 0);
      from = d.getTime();
    } else if (f.timeKey === "7d") from = now - 7 * 86_400_000;
    else if (f.timeKey === "30d") from = now - 30 * 86_400_000;
    return { keyword: f.keyword.trim(), method: f.method, statusMin, statusMax, errorOnly, from, to: null };
  }

  /** 服务端分页加载历史：reset=true 从第一页重载，否则追加下一页。 */
  async loadHistoryPage(reset = true) {
    if (!this.activeProjectId) {
      this.history = [];
      this.historyTotal = 0;
      this.historyHasMore = false;
      return;
    }
    if (this.historyLoading && !reset) return;
    this.historyLoading = true;
    try {
      const page = await api.listHistoryPage({
        projectId: this.activeProjectId,
        ...this.historyQueryFilter(),
        offset: reset ? 0 : this.history.length,
        limit: 100,
      });
      this.history = reset ? page.items : [...this.history, ...page.items];
      this.historyTotal = page.total;
      this.historyHasMore = this.history.length < page.total;
    } catch {
      /* ignore */
    } finally {
      this.historyLoading = false;
    }
  }

  async setHistoryFilter(patch: Partial<{ keyword: string; method: string; statusKey: string; timeKey: string }>) {
    this.historyFilter = { ...this.historyFilter, ...patch };
    await this.loadHistoryPage(true);
  }

  async loadMoreHistory() {
    await this.loadHistoryPage(false);
  }

  async refreshHistory() {
    await this.loadHistoryPage(true);
  }

  /** 把一条请求快照开成新的快捷标签（历史与收藏共用）。 */
  async openSnapshotAsQuick(name: string, req: HistoryRequest, createdAt = Date.now()) {
    if (!this.activeProjectId) return;
    const r = $state.snapshot(req) as HistoryRequest;
    const body = normalizeBody(r);
    const key = "quick:" + uid();
    const draft: Draft = {
      interfaceId: key,
      projectId: this.activeProjectId,
      folderId: null,
      name: name?.trim() && name.trim() !== "快捷请求" ? name.trim() : "快捷请求",
      method: r.method || "GET",
      url: r.url ?? "",
      params: paramsFromUrl(r.url ?? "").map(normalizeKV),
      headers: (r.headers ?? []).map(normalizeKV),
      auth: normalizeAuth(r.auth),
      bodyType: body.bodyType,
      bodyRawLang: body.bodyRawLang,
      body: r.body ?? "",
      bodyFields: body.bodyFields,
      bodyFile: body.bodyFile,
      graphqlVariables: body.graphqlVariables,
      description: "",
      reqTimeoutMs: null,
      reqFollowRedirects: null,
      reqSslVerify: null,
      status: "",
      tags: [],
      owner: "",
      designParams: defaultDesignParams(),
      createdAt,
    };
    await this.saveDraft();
    const tab: TabState = { key, kind: "quick", view: "run", draft, saved: null };
    this.tabs = [...this.tabs, tab];
    this.activateTabSync(key);
    this.persistTabs();
  }

  async openHistoryAsQuick(item: HistoryItem) {
    await this.openSnapshotAsQuick(
      item.name?.trim() && item.name.trim() !== "快捷请求" ? item.name.trim() : "历史请求",
      item.request,
      item.createdAt || Date.now(),
    );
    this.toast("已载入历史请求到快捷标签", "ok");
  }

  async restoreHistory(item: HistoryItem) {
    await this.openHistoryAsQuick(item);
  }

  async resendHistory(item: HistoryItem) {
    await this.openHistoryAsQuick(item);
    await this.send();
  }

  async deleteHistoryItem(id: string) {
    try {
      await api.deleteHistoryItem(id);
      this.history = this.history.filter((h) => h.id !== id);
      this.historyTotal = Math.max(0, this.historyTotal - 1);
    } catch (e) {
      this.toast(errorText(e), "err");
    }
  }

  /** 按当前筛选清空历史（无筛选条件等价于清空当前项目全部历史）。 */
  async clearHistory() {
    if (!this.activeProjectId) return;
    try {
      const n = await api.clearHistoryFiltered({ projectId: this.activeProjectId, ...this.historyQueryFilter() });
      await this.loadHistoryPage(true);
      this.toast(`已清空 ${n} 条历史记录`, "ok");
    } catch (e) {
      this.toast(errorText(e), "err");
    }
  }

  // ---- favorites ----

  async loadFavorites() {
    if (!this.activeProjectId) {
      this.favorites = [];
      return;
    }
    try {
      this.favorites = await api.listFavorites(this.activeProjectId);
    } catch {
      /* ignore */
    }
  }

  async saveFavorite(input: Partial<Favorite> & { projectId: string }): Promise<Favorite | null> {
    try {
      const now = Date.now();
      const payload: Favorite = {
        id: input.id ?? "",
        projectId: input.projectId,
        kind: input.kind ?? "request",
        refId: input.refId ?? "",
        name: (input.name ?? "").trim(),
        groupName: (input.groupName ?? "默认").trim() || "默认",
        method: (input.method ?? "").toUpperCase(),
        url: input.url ?? "",
        payloadJson: input.payloadJson ?? "",
        note: input.note ?? "",
        createdAt: input.createdAt ?? 0,
        updatedAt: now,
      };
      const saved = await api.saveFavorite(payload);
      const exists = this.favorites.some((f) => f.id === saved.id);
      this.favorites = exists ? this.favorites.map((f) => (f.id === saved.id ? saved : f)) : [saved, ...this.favorites];
      return saved;
    } catch (e) {
      this.toast("保存收藏失败：" + errorText(e), "err");
      return null;
    }
  }

  async deleteFavorite(id: string) {
    try {
      await api.deleteFavorite(id);
      this.favorites = this.favorites.filter((f) => f.id !== id);
    } catch (e) {
      this.toast(errorText(e), "err");
    }
  }

  /** 收藏一条历史记录（保存请求快照，历史被清理后仍可复用）。 */
  async favoriteHistory(item: HistoryItem) {
    if (!this.activeProjectId) return;
    const payloadJson = JSON.stringify({ name: item.name || item.url, request: item.request, baseUrlOverride: "" });
    const saved = await this.saveFavorite({
      projectId: this.activeProjectId,
      kind: "request",
      refId: item.id,
      name: item.name?.trim() || item.url,
      groupName: "默认",
      method: item.method,
      url: item.url,
      payloadJson,
      note: "",
    });
    if (saved) this.toast("已收藏到「默认」分组", "ok");
  }

  /** 收藏当前正在编辑的请求。 */
  async favoriteCurrentRequest(groupName = "默认") {
    const payload = this.snapshotPayload();
    if (!payload || !this.activeProjectId) return;
    const name = this.draft?.name?.trim() || "快捷请求";
    const request: HistoryRequest = {
      method: payload.method,
      url: payload.url,
      headers: payload.headers,
      auth: payload.auth,
      bodyType: payload.bodyType,
      bodyRawLang: payload.bodyRawLang ?? "",
      body: payload.body,
      bodyFields: payload.bodyFields ?? [],
      bodyFile: payload.bodyFile ?? "",
      graphqlVariables: payload.graphqlVariables ?? "",
    };
    const payloadJson = JSON.stringify({ name, request, baseUrlOverride: payload.baseUrlOverride ?? "" });
    const saved = await this.saveFavorite({
      projectId: this.activeProjectId,
      kind: "request",
      name,
      groupName,
      method: payload.method,
      url: payload.url,
      payloadJson,
    });
    if (saved) this.toast(`已收藏到「${saved.groupName}」`, "ok");
  }

  async openFavorite(fav: Favorite) {
    if (fav.kind === "interface") {
      const spec = this.interfaces.find((i) => i.id === fav.refId);
      if (spec) this.openInterfaceTab(spec, "run");
      else this.toast("收藏的接口已不存在", "err");
      return;
    }
    if (fav.kind === "case" && fav.refId) {
      await this.openCaseTabById(fav.refId);
      return;
    }
    if (!fav.payloadJson) {
      this.toast("该收藏没有可载入的请求快照", "err");
      return;
    }
    try {
      const snap = JSON.parse(fav.payloadJson) as { name?: string; request?: HistoryRequest; baseUrlOverride?: string };
      if (!snap.request) throw new Error("缺少请求快照");
      await this.openSnapshotAsQuick(snap.name || fav.name || "收藏请求", snap.request, fav.createdAt || Date.now());
      if (snap.baseUrlOverride && this.draft) {
        this.draft.designParams.baseUrlOverride = snap.baseUrlOverride;
      }
      this.toast("已从收藏载入请求", "ok");
    } catch (e) {
      this.toast("载入收藏失败：" + errorText(e), "err");
    }
  }

  async openRunModal() {
    if (!this.activeProjectId) return;
    await this.saveDraft();
    this.modal = "run";
  }

  // ===================== global search (Ctrl+K) =====================

  openPalette() {
    if (!this.ready) return;
    this.paletteOpen = true;
  }

  closePalette() {
    this.paletteOpen = false;
  }

  async searchInterfaces(query: string): Promise<SearchHit[]> {
    const pid = this.activeProjectId;
    if (!pid || !query.trim()) return [];
    try {
      return await api.searchInterfaces(pid, query.trim(), 50);
    } catch {
      return [];
    }
  }

  openSearchHit(hit: SearchHit) {
    this.paletteOpen = false;
    if (hit.folderId) this.revealFolderChain(hit.folderId);
    void this.selectInterface(hit.interfaceId);
  }

  // ===================== Phase C: import / export / cURL =====================

  /** 导入外部格式（postman / openapi / apifox / yapi）到当前项目；失败时抛错由调用方展示。 */
  async importData(format: string, content: string, conflict = "skip"): Promise<ImportResult> {
    const pid = this.activeProjectId;
    if (!pid) throw new Error("请先选择项目");
    const res = await api.importData(pid, format, content, conflict);
    await Promise.all([
      this.reloadTree(pid).catch(() => {}),
      this.loadVariables(),
      this.loadProjectCommon(),
      this.loadDocsData(),
      this.reloadProjects().catch(() => {}),
    ]);
    this.toast(
      `导入完成：新增 ${res.imported} · 更新 ${res.updated} · 跳过 ${res.skipped} · 新建目录 ${res.foldersCreated}`,
      "ok",
    );
    return res;
  }

  /** 导出当前项目（或指定目录 / 接口）为指定格式，返回写入的文件路径。 */
  async saveExport(
    format: string,
    targetPath: string,
    scope?: { folderId?: string | null; interfaceIds?: string[] | null },
  ): Promise<string | null> {
    const pid = this.activeProjectId;
    if (!pid) {
      this.toast("请先选择项目", "err");
      return null;
    }
    try {
      const out = await api.exportData(pid, format, targetPath, scope);
      this.toast(`已导出到 ${out}`, "ok");
      return out;
    } catch (e) {
      this.toast("导出失败：" + errorText(e), "err");
      return null;
    }
  }

  /** 解析 cURL 命令并打开为新的快捷请求标签。 */
  async createQuickFromCurl(content: string): Promise<boolean> {
    if (!this.activeProjectId) {
      this.toast("请先选择项目", "err");
      return false;
    }
    const text = content.trim();
    if (!text) {
      this.toast("请粘贴 cURL 命令", "err");
      return false;
    }
    try {
      const parsed: ParsedCurl = await api.parseCurl(text);
      const rawBodyType = parsed.bodyType || "none";
      let body = parsed.body ?? "";
      let bodyFields: BodyField[] = [];
      if (rawBodyType === "urlencoded" || rawBodyType === "formData") {
        try {
          const raw: unknown = JSON.parse(body || "[]");
          const list: unknown[] = Array.isArray(raw) ? raw : [];
          bodyFields = list.map((entry) => {
            const item = (entry ?? {}) as Partial<BodyField>;
            const kind = rawBodyType === "formData" && item.kind === "file" ? "file" : "text";
            return {
              key: item.key ?? "",
              value: kind === "file" ? "" : (item.value ?? ""),
              kind,
              files: kind === "file" && Array.isArray(item.files) ? item.files.map((f) => String(f)) : [],
              enabled: item.enabled !== false,
            };
          });
          body = "";
        } catch {
          bodyFields = [];
        }
      }
      const bodyState = normalizeBody({
        bodyType: rawBodyType,
        bodyRawLang: parsed.bodyRawLang,
        bodyFields,
      });
      const url = parsed.url ?? "";
      const params = (parsed.params ?? []).map(normalizeKV);
      const headers = (parsed.headers ?? []).map(normalizeKV);
      await this.newQuickRequest({
        method: (parsed.method || "GET").toUpperCase(),
        url,
        params: params.length > 0 ? params : paramsFromUrl(url).map(normalizeKV),
        headers,
        bodyType: bodyState.bodyType,
        bodyRawLang: bodyState.bodyRawLang,
        body,
        bodyFields: bodyState.bodyFields,
      });
      this.toast("已解析 cURL 并打开为快捷请求", "ok");
      return true;
    } catch (e) {
      this.toast("解析 cURL 失败：" + errorText(e), "err");
      return false;
    }
  }

  // ===================== .pulse import / export =====================

  async exportProject(options?: { includeSecrets?: boolean; password?: string }) {
    const p = this.activeProject;
    if (!p) return;
    try {
      const path = await save({
        defaultPath: `${p.name}.pulse`,
        filters: [{ name: "Pulse 项目", extensions: ["pulse"] }],
      });
      if (!path) return;
      const out = await api.exportPulse(p.id, path, options?.password ?? null, options?.includeSecrets ?? false);
      this.toast(`已导出 ${out.split(/[\\/]/).pop()}`, "ok");
    } catch (e) {
      this.toast("导出失败：" + errorText(e), "err");
    }
  }

  async importProject(password?: string) {
    try {
      const picked = await open({
        multiple: false,
        filters: [{ name: "Pulse 项目", extensions: ["pulse"] }],
      });
      if (!picked || Array.isArray(picked)) return;
      await this.saveDraft();
      const project = await api.importPulse(picked, password ?? null);
      await this.reloadProjects();
      await this.selectProject(project.id);
      this.toast(`已导入项目「${project.name}」`, "ok");
    } catch (e) {
      this.toast("导入失败：" + errorText(e), "err");
    }
  }
}

export const app = new PulseStore();

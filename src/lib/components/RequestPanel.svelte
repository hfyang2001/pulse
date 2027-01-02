<script lang="ts">
  import { tick, type Snippet } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { app, BUILTIN_VARS } from "../store.svelte";
  import { api, errorText } from "../api";
  import Icon from "./Icon.svelte";
  import KVEditor from "./KVEditor.svelte";
  import BodyFieldsEditor from "./BodyFieldsEditor.svelte";
  import PathParamsEditor from "./PathParamsEditor.svelte";
  import CodeEditor from "./CodeEditor.svelte";
  import ScriptPanel from "./ScriptPanel.svelte";
  import PrefixSearchModal from "./PrefixSearchModal.svelte";
  import SchemaAutoGenModal from "./SchemaAutoGenModal.svelte";
  import { requestPathSuffix } from "../prefixSearch";
  import { HEADER_PRESETS } from "../headerPresets";
  import Select from "./Select.svelte";
  import { applyParamsToUrl, expandUrlVars, fmtMs, formatXml, methodSlug, paramsFromUrl } from "../format";
  import { MOCK_GROUPS } from "../mockData";
  import { stripJsonComments } from "../jsonFix";
  import { schemaFromSampleJson } from "../schemaTree";
  import { exampleJson, loadSchemaGenMode, schemaGenModeDef, type SchemaGenerateMode } from "../schemaExample";

  interface Props {
    /** interface（默认，原接口调试）或 case（用例工作台：标题为用例名、含断言提取与参数组页签、支持注入保存按钮） */
    mode?: "interface" | "case";
    caseTitleLabel?: string;
    casePostCount?: number;
    caseVarCount?: number;
    casePostPanel?: Snippet;
    caseVariantsPanel?: Snippet;
    urlActions?: Snippet;
  }
  let {
    mode = "interface",
    caseTitleLabel = "",
    casePostCount = 0,
    caseVarCount = 0,
    casePostPanel,
    caseVariantsPanel,
    urlActions,
  }: Props = $props();

  type Tab = "params" | "headers" | "auth" | "body" | "settings" | "scripts" | "casePost" | "caseVar";

  const METHODS = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];
  const BODY_TYPES: Array<[string, string]> = [
    ["none", "无"],
    ["formData", "form-data"],
    ["urlencoded", "urlencoded"],
    ["raw", "raw"],
    ["binary", "binary"],
    ["graphql", "GraphQL"],
  ];
  const RAW_LANGS: Array<[string, string]> = [
    ["json", "JSON"],
    ["xml", "XML"],
    ["html", "HTML"],
    ["plain", "Text"],
    ["javascript", "JavaScript"],
  ];
  const PRESET_HEADERS: Array<{ key: string; value: string }> = [
    { key: "Content-Type", value: "application/json" },
    { key: "Content-Type", value: "application/x-www-form-urlencoded" },
    { key: "Content-Type", value: "text/plain; charset=utf-8" },
    { key: "Accept", value: "application/json" },
    { key: "Accept", value: "*/*" },
    { key: "Authorization", value: "Bearer {{token}}" },
    { key: "User-Agent", value: "Pulse/0.1.2" },
    { key: "X-Request-Id", value: "{{$uuid}}" },
    { key: "Cache-Control", value: "no-cache" },
    { key: "Accept-Language", value: "zh-CN,zh;q=0.9" },
  ];

  const METHOD_OPTIONS = METHODS.map((m) => ({ value: m, label: m, tone: `m-${m.toLowerCase()}` }));
  const RAW_LANG_OPTIONS = RAW_LANGS.map(([value, label]) => ({ value, label }));
  const AUTH_KIND_OPTIONS = [
    { value: "none", label: "无认证", hint: "不注入凭证" },
    { value: "inherit", label: "继承目录认证", hint: "沿目录树向上查找目录鉴权" },
    { value: "bearer", label: "Bearer Token", hint: "Authorization 头" },
    { value: "basic", label: "Basic Auth", hint: "用户名 / 密码" },
    { value: "apiKey", label: "API Key", hint: "Header 或 Query" },
    { value: "digest", label: "Digest Auth", hint: "401 挑战重试" },
    { value: "oauth2", label: "OAuth 2.0", hint: "三种授权类型" },
    { value: "jwt", label: "JWT 自动签发", hint: "HS256 / HS384 / HS512" },
    { value: "hmac", label: "HMAC 签名", hint: "模板签名" },
  ];
  const JWT_ALG_OPTIONS = [
    { value: "HS256", label: "HS256" },
    { value: "HS384", label: "HS384" },
    { value: "HS512", label: "HS512" },
  ];
  const APIKEY_IN_OPTIONS = [
    { value: "header", label: "请求头（Header）" },
    { value: "query", label: "查询参数（Query）" },
  ];
  const GRANT_OPTIONS = [
    { value: "client_credentials", label: "Client Credentials", hint: "客户端凭证" },
    { value: "authorization_code", label: "Authorization Code + PKCE", hint: "授权码" },
    { value: "refresh_token", label: "Refresh Token", hint: "刷新令牌" },
  ];
  const HMAC_ALG_OPTIONS = [
    { value: "sha256", label: "HMAC-SHA256" },
    { value: "sha1", label: "HMAC-SHA1" },
    { value: "sha512", label: "HMAC-SHA512" },
    { value: "md5", label: "HMAC-MD5" },
  ];
  const HMAC_ENC_OPTIONS = [
    { value: "hex", label: "hex", hint: "小写十六进制" },
    { value: "base64", label: "base64" },
  ];

  let tab = $state<Tab>("params");
  let formatting = $state(false);
  let formatError = $state<string | null>(null);
  let presetOpen = $state(false);
  // 「动态值」面板与 Body 编辑器实例（用于在光标处插入变量 / 数据生成器 / 固定值 / 自定义表达式）
  let rawEditor = $state<{ insertAtCursor: (text: string) => void } | undefined>();
  let dynMenuOpen = $state(false);
  let dynMenuPos = $state({ left: 0, top: 0 });
  let dynView = $state<"root" | "vars" | "mock" | "fixed" | "expr">("root");
  let dynFixedText = $state("");
  let dynExprText = $state("");
  // 「自动生成」主按钮 + 下拉（策略持久化在本地存储，设置弹窗复用 SchemaAutoGenModal）
  let autoGenMenuOpen = $state(false);
  let autoGenMenuPos = $state({ left: 0, top: 0 });
  let autoGenModalOpen = $state(false);
  let autoGenSchema = $state("");
  let autoGenMode = $state<SchemaGenerateMode>(loadSchemaGenMode());
  let urlFocused = $state(false);
  let suggestIndex = $state(-1);
  let urlInputEl = $state<HTMLInputElement | undefined>();

  const draft = $derived(app.draft!);
  const autoGenModeInfo = $derived(schemaGenModeDef(autoGenMode));
  const dynViewTitle = $derived(
    dynView === "vars"
      ? "读取变量"
      : dynView === "mock"
        ? "数据生成器"
        : dynView === "fixed"
          ? "固定值"
          : dynView === "expr"
            ? "自定义表达式"
            : "",
  );
  const redirectOptions = $derived([
    { value: "inherit", label: `跟随全局（${app.settings.followRedirects ? "开启" : "关闭"}）` },
    { value: "on", label: "开启", hint: "最多 10 次" },
    { value: "off", label: "关闭" },
  ]);
  const sslOptions = $derived([
    { value: "inherit", label: `跟随全局（${app.settings.sslVerify ? "开启" : "关闭"}）` },
    { value: "on", label: "开启校验" },
    { value: "off", label: "跳过校验", hint: "仅自签名调试" },
  ]);
  const hmacPlaceholder = "{{method}}\n{{path}}\n{{timestamp}}";
  const enabledParams = $derived(draft.params.filter((p) => p.enabled && p.key.trim() !== "").length);
  const enabledHeaders = $derived(draft.headers.filter((p) => p.enabled && p.key.trim() !== "").length);
  const envVars = $derived.by(() => {
    const out: Array<{ key: string; value: string }> = [];
    for (const v of (app.activeEnv?.variables ?? []).filter((v) => v.enabled && v.key.trim() !== "")) out.push(v);
    for (const ov of app.activeOverlayEnvs) {
      for (const v of ov.variables.filter((v) => v.enabled && v.key.trim() !== "")) {
        const i = out.findIndex((x) => x.key.trim() === v.key.trim());
        if (i >= 0) out[i] = v;
        else out.push(v);
      }
    }
    for (const rv of app.routeVars) {
      const i = out.findIndex((x) => x.key.trim() === rv.key);
      if (i >= 0) out[i] = rv;
      else out.push(rv);
    }
    return out;
  });
  /** 当前接口所属目录及其祖先链（用于判断目录级变量是否生效）。 */
  const folderChain = $derived.by(() => {
    const ids = new Set<string>();
    let cur: string | null = draft.folderId ?? null;
    let guard = 0;
    while (cur && guard++ < 64) {
      ids.add(cur);
      cur = app.folders.find((f) => f.id === cur)?.parentId ?? null;
    }
    return ids;
  });
  /** 环境 + 生效的全局/目录变量 + 临时变量（高优先级在后，仅用于展示与补全）。 */
  const scopedVars = $derived.by(() => {
    const out: Array<{ key: string; value: string }> = [];
    for (const v of envVars) out.push({ key: v.key.trim(), value: v.value });
    for (const v of app.variables) {
      const key = v.key.trim();
      if (!v.enabled || !key) continue;
      if (v.scope === "global" || (v.scope === "folder" && folderChain.has(v.ownerId))) out.push({ key, value: v.value });
    }
    for (const v of app.tempVars) {
      const key = (v.key ?? "").trim();
      if (v.enabled && key) out.push({ key, value: v.value ?? "" });
    }
    return out;
  });
  const editorVariables = $derived.by(() => {
    const keys = new Set<string>();
    for (const b of BUILTIN_VARS) keys.add(b.key);
    for (const v of scopedVars) keys.add(v.key);
    return Array.from(keys);
  });
  /** 解析后的真实请求 URL 预览：严格按后端优先级合并变量（全局 → 主环境 → 叠加层 → 路由通道 → 目录 → 临时），并展开嵌套 {{}}。 */
  /** 与后端 resolve_for_request 一致优先级的变量映射（全局 → 主环境 → 叠加层 → 路由通道 → 目录 → 临时） */
  const urlVarMap = $derived.by(() => {
    const map = new Map<string, string>();
    for (const v of app.variables) {
      if (v.enabled && v.scope === "global" && v.key.trim()) map.set(v.key.trim(), v.value);
    }
    for (const v of (app.activeEnv?.variables ?? [])) {
      if (v.enabled && v.key.trim()) map.set(v.key.trim(), v.value);
    }
    for (const ov of app.activeOverlayEnvs) {
      for (const v of ov.variables) {
        if (v.enabled && v.key.trim()) map.set(v.key.trim(), v.value);
      }
    }
    for (const rv of app.routeVars) map.set(rv.key, rv.value);
    const prefixOv = (draft.designParams?.baseUrlOverride ?? "").trim();
    if (prefixOv) {
      map.set("baseUrl", prefixOv);
      map.set("__pulseChannelBase", prefixOv);
    }
    const folderIds = Array.from(folderChain).reverse();
    for (const fid of folderIds) {
      for (const v of app.variables) {
        if (v.enabled && v.scope === "folder" && v.ownerId === fid && v.key.trim()) map.set(v.key.trim(), v.value);
      }
    }
    for (const kv of app.tempVars) {
      if (kv.enabled && kv.key.trim()) map.set(kv.key.trim(), kv.value);
    }
    return map;
  });

  /** 只读前置标签显示文本（解析后的真实 IP/端口，不含尾斜杠） */
  const basePrefixInfo = $derived.by(() => {
    const overrideVal = (draft.designParams?.baseUrlOverride ?? "").trim();
    const raw = urlVarMap.get("baseUrl") ?? "";
    const expanded = raw.trim() ? expandUrlVars(raw, urlVarMap).result.trim() : "";
    const clean = expanded.replace(/\/+$/, "");
    return {
      text: clean && !clean.includes("{{") ? clean : overrideVal || "{{baseUrl}}",
      missing: !clean || clean.includes("{{"),
      overridden: Boolean(overrideVal),
      tip: overrideVal
        ? `已单独指定当前${mode === "case" ? "用例" : "接口"}的前置地址：\n${clean}\n点击可搜索切换其他 URL，或在弹窗顶部「恢复跟随环境/通道」。`
        : `当前前置地址：${clean || "（未设置）"}\n点击弹出搜索弹窗：输入 SIT、IP、中文服务名、端口等关键词（空格或逗号分隔，需同时满足）自动匹配 URL。`,
    };
  });

  const resolvedUrlPreview = $derived.by(() => {
    const chActive = basePrefixInfo.overridden || (app.envStack.hostCompose && ["gateway", "direct", "sidecar"].includes(app.envStack.routeId));
    const chBaseRaw = chActive ? (urlVarMap.get("baseUrl") ?? "") : "";
    const chBase = chBaseRaw.trim() && !chBaseRaw.includes("{{") ? expandUrlVars(chBaseRaw.trim(), urlVarMap).result.replace(/\/+$/, "") : "";
    if (chBase) {
      const expanded = expandUrlVars(draft.url.trim(), urlVarMap).result.trim();
      let full: string;
      if (expanded.startsWith("/") && !expanded.startsWith("//")) full = `${chBase}${expanded}`;
      else if (/^https?:\/\//i.test(expanded)) full = expanded.replace(/^https?:\/\/[^/]+/i, chBase);
      else full = `${chBase}/${expanded.replace(/^\/+/, "")}`;
      return expandUrlVars(full, urlVarMap);
    }
    let full = draft.url;
    if (full.startsWith("/") && !full.startsWith("//")) {
      const base = basePrefixInfo.missing ? "{{baseUrl}}" : basePrefixInfo.text;
      full = `${base}${full}`;
    }
    return expandUrlVars(full, urlVarMap);
  });

  async function copyResolvedUrl() {
    try {
      const text = showBasePrefix || draft.url.includes("{{")
        ? await api.resolveRequestUrl(draft.url, app.activeProjectId, app.activeEnvId, app.isQuick ? null : draft.interfaceId, (draft.designParams?.baseUrlOverride ?? "").trim() || null).catch(() => resolvedUrlPreview.result)
        : resolvedUrlPreview.result;
      await navigator.clipboard.writeText(text);
      app.toast("已复制解析后的真实 URL", "ok");
    } catch {
      app.toast("复制失败，请手动选择复制", "err");
    }
  }

  /** 只读环境 + 目标服务标签信息（随主环境、叠加层、通道路由切换实时更新）。 */
  const scopeBadgeInfo = $derived.by(() => {
    const baseName = app.activeEnv?.name?.trim() || "";
    const ovNames = app.activeOverlayEnvs.map((e) => e.name.trim()).filter(Boolean);
    let envLabel = baseName || "未选环境";
    if (ovNames.length > 0) {
      const baseLower = baseName.toLowerCase();
      const allContainBase = baseLower && ovNames.every((n) => n.toLowerCase().includes(baseLower));
      envLabel = allContainBase ? ovNames.join("+") : `${baseName}·${ovNames.join("+")}`;
    }
    const hay = `${baseName} ${ovNames.join(" ")}`.toLowerCase();
    const envTone = hay.includes("prod") || hay.includes("生产") || hay.includes("线上")
      ? "prod"
      : hay.includes("uat")
        ? "uat"
        : hay.includes("sit")
          ? "sit"
          : "other";

    let channelKind = "default";
    let channelLabel = "默认入口";
    let channelIcon = "globe";
    const routeId = app.envStack.routeId;
    if (routeId === "gateway") {
      channelKind = "gateway";
      channelLabel = "网关入口";
      channelIcon = "server";
    } else if (routeId === "direct") {
      channelKind = "direct";
      channelLabel = "服务直连";
      channelIcon = "grid";
    } else if (routeId === "sidecar") {
      channelKind = "sidecar";
      channelLabel = "边车 Sidecar";
      channelIcon = "layers";
    } else if (routeId !== "") {
      const cr = app.envStack.customRoutes.find((r) => r.id === routeId);
      channelKind = "custom";
      channelLabel = cr?.label?.trim() || "自定义入口";
      channelIcon = "route";
    }

    // 展开目标 baseUrl（或入口映射变量）用于悬停提示
    const map = new Map<string, string>();
    for (const v of app.variables) if (v.enabled && v.scope === "global" && v.key.trim()) map.set(v.key.trim(), v.value);
    for (const v of app.activeEnv?.variables ?? []) if (v.enabled && v.key.trim()) map.set(v.key.trim(), v.value);
    for (const ov of app.activeOverlayEnvs) for (const v of ov.variables) if (v.enabled && v.key.trim()) map.set(v.key.trim(), v.value);
    for (const rv of app.routeVars) map.set(rv.key, rv.value);
    const targetExpr = app.envStack.hostCompose && routeId !== ""
      ? "{{baseUrl}}"
      : routeId === "gateway" ? "{{gatewayUrl}}" : routeId === "direct" ? "{{directUrl}}" : routeId === "sidecar" ? "{{sidecarUrl}}" : "{{baseUrl}}";
    const targetUrl = expandUrlVars(targetExpr, map).result;
    const envFull = `当前环境：${baseName || "无"}${ovNames.length ? " + 差异覆盖：" + ovNames.join("、") : ""}`;

    if (basePrefixInfo.overridden) {
      return {
        envLabel,
        envTone,
        channelLabel: "已指定前缀",
        channelIcon: "pin",
        channelKind: "custom",
        targetUrl: basePrefixInfo.text,
        envTip: `当前${mode === "case" ? "用例" : "接口"}已单独指定前置 URL：\n${basePrefixInfo.text}\n（不跟随上方通道标签变化；点击前缀标签可更换或恢复跟随）`,
      };
    }

    return {
      envLabel,
      envTone,
      channelLabel,
      channelIcon,
      channelKind,
      targetUrl,
      envTip: `只读标签 · ${envFull}\n目标入口：${channelLabel}${targetUrl ? `（${targetUrl}）` : ""}`,
    };
  });

  const hasReqOverride = $derived(
    draft.reqTimeoutMs !== null || draft.reqFollowRedirects !== null || draft.reqSslVerify !== null,
  );
  const tempVarCount = $derived(app.tempVars.filter((v) => v.enabled && v.key.trim() !== "").length);

  function onTimeoutInput(e: Event) {
    const raw = (e.currentTarget as HTMLInputElement).value.trim();
    if (raw === "") {
      draft.reqTimeoutMs = null;
      return;
    }
    const n = Number(raw);
    if (!Number.isFinite(n)) return;
    draft.reqTimeoutMs = Math.max(0, Math.min(600000, Math.round(n)));
  }

  function triBoolChange(field: "reqFollowRedirects" | "reqSslVerify", v: string) {
    draft[field] = v === "inherit" ? null : v === "on";
  }

  const rawPlaceholder = $derived.by(() => {
    if (draft.bodyRawLang === "xml") return "<root>\n  <item>value</item>\n</root>";
    if (draft.bodyRawLang === "javascript") return 'const data = { key: "value" };';
    if (draft.bodyRawLang === "html") return "<div>HTML</div>";
    if (draft.bodyRawLang === "plain") return "输入纯文本请求体…";
    return '{\n  "key": "value"\n}';
  });

  const bodyMeta = $derived.by(() => {
    const t = draft.bodyType;
    if (t === "raw") {
      const lines = draft.body ? draft.body.split("\n").length : 0;
      return `${lines} 行 · ${draft.body.length} 字符`;
    }
    if (t === "formData") {
      const fields = draft.bodyFields.filter((f) => f.enabled && f.key.trim() !== "");
      const files = fields.reduce((n, f) => n + (f.kind === "file" ? f.files.length : 0), 0);
      return `${fields.length} 个字段${files ? ` · ${files} 个文件` : ""}`;
    }
    if (t === "urlencoded") {
      return `${draft.bodyFields.filter((f) => f.enabled && f.key.trim() !== "").length} 个字段`;
    }
    if (t === "binary") return draft.bodyFile ? basename(draft.bodyFile) : "未选择文件";
    if (t === "graphql") return `Variables ${draft.graphqlVariables.length} 字符`;
    return "";
  });

  const suggestList = $derived.by(() => {
    const q = draft.url.trim().toLowerCase();
    const seen = new Set<string>();
    const out: Array<{ url: string; method: string }> = [];
    for (const h of app.history) {
      const u = (h.url ?? "").trim();
      if (!u || seen.has(u)) continue;
      if (q && !u.toLowerCase().includes(q)) continue;
      seen.add(u);
      out.push({ url: u, method: h.method || "GET" });
      if (out.length >= 8) break;
    }
    return out;
  });
  const suggestVisible = $derived(
    urlFocused && suggestList.length > 0 && !(suggestList.length === 1 && suggestList[0].url === draft.url),
  );

  function basename(p: string): string {
    const parts = p.split(/[\\/]/);
    return parts[parts.length - 1] || p;
  }

  /** 输入框中展示的路径/完整地址：剥掉旧的 {{baseUrl}} 前缀，统一显示为相对路径或完整 URL。 */
  const urlInputValue = $derived(draft.url.startsWith("{{baseUrl}}") ? draft.url.slice("{{baseUrl}}".length) : draft.url);
  /** 是否显示只读前置前缀：仅当以单个 / 开头（非 //）时显示；输入 http/https/域名等非 / 开头一律不显示也不拼接 */
  const showBasePrefix = $derived(urlInputValue.startsWith("/") && !urlInputValue.startsWith("//"));
  let prefixSearchOpen = $state(false);

  function onUrlInput(e: Event) {
    const el = e.currentTarget as HTMLInputElement;
    const val = el.value;
    // 不在输入框文本中插入 {{baseUrl}}；相对路径原样存为 /api/...，非 / 开头（http...）原样存储
    draft.url = val;
    draft.params = paramsFromUrl(val);
    suggestIndex = -1;
    urlFocused = true;
  }

  // 新建接口（初始 URL 为空）自动聚焦 URL 输入框，用户可直接敲 /api/...
  let autoFocusedIfaceId = "";
  $effect(() => {
    const id = draft.interfaceId;
    if (id && draft.url === "" && autoFocusedIfaceId !== id) {
      autoFocusedIfaceId = id;
      void tick().then(() => urlInputEl?.focus());
    }
  });

  function pickSuggestion(u: string) {
    draft.url = u;
    draft.params = paramsFromUrl(u);
    urlFocused = false;
    suggestIndex = -1;
  }

  function onUrlKeydown(e: KeyboardEvent) {
    if (!suggestVisible) {
      if (e.key === "Escape") urlFocused = false;
      return;
    }
    if (e.key === "ArrowDown") {
      e.preventDefault();
      suggestIndex = (suggestIndex + 1) % suggestList.length;
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      suggestIndex = suggestIndex <= 0 ? suggestList.length - 1 : suggestIndex - 1;
    } else if (e.key === "Enter") {
      if (suggestIndex >= 0 && suggestList[suggestIndex]) {
        e.preventDefault();
        pickSuggestion(suggestList[suggestIndex].url);
      }
    } else if (e.key === "Escape") {
      e.preventDefault();
      urlFocused = false;
      suggestIndex = -1;
    }
  }

  function clearUrl() {
    draft.url = "";
    draft.params = [];
    formatError = null;
    suggestIndex = -1;
    urlFocused = true;
    urlInputEl?.focus();
  }

  function onParamsChange() {
    const next = applyParamsToUrl(draft.url, draft.params);
    if (next !== draft.url) draft.url = next;
  }

  function onPathUrl(next: string) {
    draft.url = next;
  }

  function setBodyType(val: string) {
    draft.bodyType = val;
    if (val === "raw" && !draft.bodyRawLang) draft.bodyRawLang = "json";
    formatError = null;
  }

  function onRawLangChange(v: string) {
    draft.bodyRawLang = v;
    formatError = null;
  }

  function addPreset(h: { key: string; value: string }) {
    const existing = draft.headers.find((x) => x.key.trim().toLowerCase() === h.key.toLowerCase());
    if (existing) {
      existing.key = h.key;
      existing.value = h.value;
      existing.enabled = true;
    } else {
      draft.headers.push({ key: h.key, value: h.value, enabled: true });
    }
    presetOpen = false;
  }

  async function pickBinaryFile() {
    try {
      const picked = await open({ multiple: false, title: "选择请求体文件" });
      if (typeof picked === "string" && picked) draft.bodyFile = picked;
    } catch {
      /* cancelled */
    }
  }

  async function formatBody() {
    if (formatting) return;
    formatError = null;
    if (!draft.body.trim()) return;
    formatting = true;
    try {
      if (draft.bodyRawLang === "xml") draft.body = formatXml(draft.body);
      else {
        // 开启「支持带注释的 JSON」时先移除 // 与 /* */ 注释再交给格式化器
        const src = app.settings.jsonComments ? stripJsonComments(draft.body) : draft.body;
        draft.body = await api.formatJson(src, 2);
      }
    } catch (e) {
      formatError = errorText(e).replace(/^JSON 解析失败：/, "解析失败：");
    } finally {
      formatting = false;
    }
  }

  function portal(node: HTMLElement) {
    document.body.appendChild(node);
    return () => node.remove();
  }

  function openDynMenu(e: MouseEvent) {
    e.stopPropagation();
    autoGenMenuOpen = false;
    if (dynMenuOpen) {
      dynMenuOpen = false;
      return;
    }
    const btn = e.currentTarget as HTMLElement;
    const r = btn.getBoundingClientRect();
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    const width = Math.min(404, vw - 16);
    const height = Math.min(470, Math.max(220, vh - 24));
    const left = Math.max(8, Math.min(r.left, vw - width - 8));
    const below = r.bottom + 6;
    const top = below + height > vh - 8 && r.top - height - 8 > 0 ? Math.max(8, r.top - height - 6) : below;
    dynMenuPos = { left, top };
    dynView = "root";
    dynMenuOpen = true;
  }

  function closeDynMenu() {
    dynMenuOpen = false;
    dynView = "root";
  }

  /** 在 Body 光标处插入文本并收起动态值面板。 */
  function insertDynamicToken(token: string) {
    rawEditor?.insertAtCursor(token);
    closeDynMenu();
  }

  /** 固定值：原样插入用户输入的文本。 */
  function insertFixedValue() {
    if (!dynFixedText) return;
    insertDynamicToken(dynFixedText);
    dynFixedText = "";
  }

  /** 自定义表达式：插入含 {{变量}} / {{$动态值}} 的模板，发送时由后端解析。 */
  function insertCustomExpr() {
    if (!dynExprText.trim()) return;
    insertDynamicToken(dynExprText);
    dynExprText = "";
  }

  /** 取当前接口的字段结构：优先「设计」里维护的 bodySchema，否则从运行 Body 的 JSON 示例反推。 */
  function resolveAutoGenSchema(): string {
    const designed = (draft.designParams?.bodySchema ?? "").trim();
    if (designed) return designed;
    if (draft.body.trim()) {
      // 开启注释兼容时也要能从带 // 或 /* */ 的 JSON 示例反推字段结构
      const inferred = schemaFromSampleJson(stripJsonComments(draft.body));
      if (!inferred.error && inferred.schema) return inferred.schema;
    }
    return "";
  }

  /** 统一以 raw/json 写入运行 Body 并提示本次使用的策略。 */
  function fillGeneratedBody(json: string, mode: SchemaGenerateMode) {
    draft.bodyType = "raw";
    draft.bodyRawLang = "json";
    draft.body = json;
    app.toast(`已按「${schemaGenModeDef(mode).short}」自动生成并填入 Body`, "ok");
  }

  /** 点击「自动生成」主按钮：直接用上次保存的策略生成，无需打开设置弹窗。 */
  function runAutoGenerate() {
    autoGenMenuOpen = false;
    const mode = loadSchemaGenMode();
    autoGenMode = mode;
    const schema = resolveAutoGenSchema();
    if (!schema) {
      app.toast("当前没有可用的 Body 字段结构：请先到「设计」定义字段，或填入一段示例 JSON", "err");
      return;
    }
    try {
      fillGeneratedBody(exampleJson(schema, mode), mode);
    } catch (e) {
      app.toast("自动生成失败：" + errorText(e), "err");
    }
  }

  /** 展开「自动生成」下拉菜单（自动生成设置 + 当前策略）。 */
  function toggleAutoGenMenu(e: MouseEvent) {
    e.stopPropagation();
    if (autoGenMenuOpen) {
      autoGenMenuOpen = false;
      return;
    }
    dynMenuOpen = false;
    const btn = e.currentTarget as HTMLElement;
    const r = btn.getBoundingClientRect();
    const width = 208;
    const height = 80;
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    const left = Math.max(8, Math.min(r.left, vw - width - 8));
    const below = r.bottom + 4;
    const top = below + height > vh - 8 && r.top - height - 8 > 0 ? Math.max(8, r.top - height - 4) : below;
    autoGenMode = loadSchemaGenMode();
    autoGenMenuPos = { left, top };
    autoGenMenuOpen = true;
  }

  /** 打开自动生成设置弹窗（策略选择 + 实时预览）。 */
  function openAutoGenSettings(e: MouseEvent) {
    e.stopPropagation();
    autoGenMenuOpen = false;
    autoGenSchema = resolveAutoGenSchema();
    autoGenModalOpen = true;
  }

  function applyAutoGenerated(json: string, mode: SchemaGenerateMode) {
    autoGenModalOpen = false;
    autoGenMode = mode;
    fillGeneratedBody(json, mode);
  }
</script>

<svelte:window
  onclick={() => {
    presetOpen = false;
  }}
  onkeydown={(e) => {
    if (e.key === "Escape") {
      presetOpen = false;
      autoGenMenuOpen = false;
      if (dynMenuOpen) closeDynMenu();
    }
  }}
/>

<section class="req">
  <div class="title-row">
    {#if mode === "case"}
      <div class="case-title-inline">
        <span class="flask-ico"><Icon name="flask" size={15} /></span>
        <strong class="ct-label">{caseTitleLabel || "未命名用例"}</strong>
        <button
          type="button"
          class="icon-btn sm case-rename-btn"
          data-testid="case-title-rename-btn"
          onclick={() => app.openSaveCaseDialog(app.activeTab?.key)}
          title="重命名 / 修改用例分组与标签"
          aria-label="重命名用例"
        >
          <Icon name="edit" size={12} />
        </button>
      </div>
      <span class={["state", { dirty: app.dirty }]} title={app.dirty ? "有未保存的修改" : "与已保存用例一致"}>{#if app.dirty}未保存{:else}已保存{/if}</span>
    {:else}
    <input class="name-input" bind:value={draft.name} placeholder="接口名称" maxlength="80" spellcheck="false" />
    {#if app.isQuick}
      <span class="quick-mode-label">临时请求</span>
    {:else}
      <span class={["state", { dirty: app.dirty }]}>
        {#if app.dirty}未保存{:else}已保存{/if}
      </span>
      <button class="btn btn-ghost save-as-btn" data-testid="save-as-case-btn" onclick={() => app.openSaveCaseDialog()} title="把当前请求保存为一条测试用例（弹出命名弹窗，可另存为独立用例 Tab）">
        <Icon name="flask" size={13} /> 存为用例
      </button>
      <button class="icon-btn" onclick={() => app.saveDraft(true)} title="保存 (Ctrl+S)" aria-label="保存接口">
        <Icon name="save" size={15} />
      </button>
    {/if}
    {/if}
  </div>

  <div class="url-row">
    <div class="url-combo">
    <Select
      value={draft.method}
      options={METHOD_OPTIONS}
      variant="method"
      size="lg"
      width="112px"
      searchable={false}
      ariaLabel="请求方法"
      onchange={(v) => (draft.method = v)}
    />
    {#if showBasePrefix || basePrefixInfo.overridden}
      <button
        type="button"
        class={["url-prefix", { missing: basePrefixInfo.missing, overridden: basePrefixInfo.overridden }]}
        title={basePrefixInfo.tip}
        onclick={() => (prefixSearchOpen = true)}
        data-testid="url-prefix-btn"
        aria-label="前置 URL（点击搜索匹配的前置地址）"
      >
        <Icon name={basePrefixInfo.overridden ? "pin" : "search"} size={11} />
        <span class="up-text mono">{basePrefixInfo.text}</span>
      </button>
    {/if}
<div class="url-wrap">
      <input
        class={["url-input mono", { "has-clear": draft.url }]}
        bind:this={urlInputEl}
        value={urlInputValue}
        oninput={onUrlInput}
        onfocus={() => {
          urlFocused = true;
          suggestIndex = -1;
        }}
        onblur={() => {
          urlFocused = false;
          suggestIndex = -1;
        }}
        onkeydown={onUrlKeydown}
        placeholder={"输入 /api/... 自动带前置地址，或 http(s):// 完整地址"}
        spellcheck="false"
        autocomplete="off"
      />
      {#if draft.url}
        <button class="url-clear" onclick={clearUrl} title="清空 URL" aria-label="清空 URL">
          <Icon name="close" size={13} />
        </button>
      {/if}
      {#if suggestVisible}
        <div class="url-suggest" role="listbox" aria-label="历史 URL 联想">
          {#each suggestList as s, i (s.url)}
            <button
              class={["suggest-item", { active: i === suggestIndex }]}
              role="option"
              aria-selected={i === suggestIndex}
              onmousedown={(e) => {
                e.preventDefault();
                pickSuggestion(s.url);
              }}
              onmouseenter={() => (suggestIndex = i)}
              title={s.url}
            >
              <span class={["badge", methodSlug(s.method)]}>{s.method}</span>
              <span class="suggest-url mono">{s.url}</span>
            </button>
          {/each}
        </div>
      {/if}
    </div>
    </div>

    {#if app.sending}
      <button class="send-btn cancel" onclick={() => app.cancel()} title="取消请求">
        <Icon name="stop" size={14} /> 取消 <span class="elapsed mono">{fmtMs(app.elapsedMs)}</span>
      </button>
    {:else}
      <button class="send-btn" onclick={() => app.send()} title="发送请求 (Ctrl+Enter)">
        <Icon name="send" size={14} /> 发送
      </button>
    {/if}
    {#if urlActions}
      <div class="url-extra-actions">{@render urlActions()}</div>
    {/if}
  </div>

  {#if app.activeEnv || draft.url.trim()}
    <div class={["resolved-bar", { warn: resolvedUrlPreview.missing.length > 0 }]} aria-label="当前环境与真实请求地址（只读）">
      <div class="scope-badges">
        <span class={["scope-tag", "env", "t-" + scopeBadgeInfo.envTone]} title={scopeBadgeInfo.envTip}>{scopeBadgeInfo.envLabel}</span>
        <span class={["scope-tag", "svc", "c-" + scopeBadgeInfo.channelKind]} title={scopeBadgeInfo.envTip}>
          <Icon name={scopeBadgeInfo.channelIcon} size={10.5} />
          {scopeBadgeInfo.channelLabel}
        </span>
      </div>
      {#if draft.url.trim()}
        <span class="ru-url mono" title={resolvedUrlPreview.result}>{resolvedUrlPreview.result}</span>
      {:else}
        <span class="ru-url ru-empty">输入 /api/... 预览解析后的真实地址</span>
      {/if}
      {#if resolvedUrlPreview.missing.length > 0}
        <button
          type="button"
          class="ru-missing"
          onclick={() => (app.modal = "variables")}
          title="存在未定义变量，点击管理变量"
        >未定义：{resolvedUrlPreview.missing.join("、")}</button>
      {/if}
      {#if draft.url.trim()}
      <button type="button" class="icon-btn sm ru-copy" onclick={() => void copyResolvedUrl()} title="复制解析后的真实 URL" aria-label="复制解析后的真实 URL">
        <Icon name="copy" size={12} />
      </button>
      {/if}
    </div>
  {/if}
  <div class="tabs" role="tablist">
    <button type="button" class={{ active: tab === "params" }} onclick={() => (tab = "params")}>
      Params {#if enabledParams}<span class="pill">{enabledParams}</span>{/if}
    </button>
    <button type="button" class={{ active: tab === "headers" }} onclick={() => (tab = "headers")}>
      Headers {#if enabledHeaders}<span class="pill">{enabledHeaders}</span>{/if}
    </button>
    <button type="button" class={{ active: tab === "auth" }} onclick={() => (tab = "auth")}>
      Auth {#if draft.auth.kind !== "none"}<span class="dot-ind"></span>{/if}
    </button>
    <button type="button" class={{ active: tab === "body" }} onclick={() => (tab = "body")}>
      Body {#if draft.bodyType !== "none"}<span class="dot-ind"></span>{/if}
    </button>
    {#if mode === "case"}
      <button type="button" class={{ active: tab === "casePost" }} onclick={() => (tab = "casePost")}>
        断言与提取 {#if casePostCount}<span class="pill">{casePostCount}</span>{/if}
      </button>
      <button type="button" class={{ active: tab === "caseVar" }} onclick={() => (tab = "caseVar")}>
        参数组 {#if caseVarCount}<span class="pill">{caseVarCount}</span>{/if}
      </button>
      <button type="button" class={{ active: tab === "settings" }} onclick={() => (tab = "settings")}>
        设置 {#if hasReqOverride}<span class="dot-ind"></span>{/if}
      </button>
    {:else}
      <button type="button" class={{ active: tab === "settings" }} onclick={() => (tab = "settings")}>
        设置 {#if hasReqOverride}<span class="dot-ind"></span>{/if}
      </button>
      <button type="button" class={{ active: tab === "scripts" }} onclick={() => (tab = "scripts")}>
        脚本
      </button>
    {/if}
    <span class="tab-hint">
      {#if tab === "params"}与 URL 查询串双向同步
      {:else if tab === "headers"}{"支持 {{变量}} 替换"}
      {:else if tab === "auth"}凭证自动注入 · 挑战摘要 · 模板签名 · OAuth 2.0
      {:else if tab === "settings"}本接口独立于全局的超时 / 重定向 / 证书校验
      {:else if tab === "casePost"}用例专属断言与变量提取，点「运行断言」执行后端完整校验
      {:else if tab === "caseVar"}多组命名参数覆盖，批量运行时逐组展开执行
      {:else if tab === "scripts"}前置 / 后置脚本（内置 JS 引擎，超时 8 秒）
      {:else}{"支持 {{变量}} 替换"}{/if}
    </span>
    <div class="tab-tools">
      <button type="button" class="icon-btn sm url-act" onclick={() => app.copyCurl()} title="复制 cURL 命令" aria-label="复制 cURL">
        <Icon name="terminal" size={14} />
      </button>
      <button type="button" class="icon-btn sm url-act" onclick={() => app.copyUrl()} title="复制 URL" aria-label="复制 URL">
        <Icon name="link" size={14} />
      </button>
      <button type="button" class="icon-btn sm url-act" onclick={() => (app.modal = "code")} title="生成代码（cURL / fetch / axios / Python）" aria-label="生成代码">
        <Icon name="code" size={14} />
      </button>
    </div>
  </div>

  <div class={["path-holder", { show: tab === "params" }]}>
    {#key draft.interfaceId}
      <PathParamsEditor url={draft.url} onUrl={onPathUrl} />
    {/key}
  </div>

  <div class={["tab-body", { "body-mode": tab === "body", "scripts-body": tab === "scripts", "case-scroll": tab === "casePost" || tab === "caseVar" }]}>
    {#if tab === "casePost" && mode === "case"}
      {#if casePostPanel}{@render casePostPanel()}{/if}
    {:else if tab === "caseVar" && mode === "case"}
      {#if caseVariantsPanel}{@render caseVariantsPanel()}{/if}
    {:else if tab === "params"}
      <KVEditor
        rows={draft.params}
        keyPlaceholder="参数名"
        valuePlaceholder="参数值"
        showDescription={true}
        descriptionPlaceholder="参数描述（可选）"
        onChange={onParamsChange}
      
        variables={editorVariables}
      />
    {:else if tab === "headers"}
      <div class="headers-tab">
        <div class="headers-bar">
          <div class="preset-wrap">
            <button
              class="btn btn-ghost preset-btn"
              onclick={(e) => {
                e.stopPropagation();
                presetOpen = !presetOpen;
              }}
              aria-haspopup="menu"
              aria-expanded={presetOpen}
            >
              <Icon name="plus" size={12} /> 预设 Header <Icon name="chevronDown" size={12} />
            </button>
            {#if presetOpen}
              <div class="preset-menu" role="menu">
                {#each PRESET_HEADERS as h (h.key + "=" + h.value)}
                  <button class="preset-item" role="menuitem" onclick={() => addPreset(h)} title={h.key + ": " + h.value}>
                    <span class="preset-key mono">{h.key}</span>
                    <span class="preset-val mono">{h.value}</span>
                  </button>
                {/each}
              </div>
            {/if}
          </div>
          <span class="headers-tip">{"输入名称/值自动提示（含 tenant-id、渠道、Token 等），支持 {{变量}} 补全"}</span>
        </div>
        <KVEditor
          rows={draft.headers}
          keyPlaceholder="Header 名称（输入字母智能提示）"
          valuePlaceholder={"Header 值（支持 {{变量}}）"}
          showDescription={true}
          descriptionPlaceholder="Header 描述（可选）"
          presets={HEADER_PRESETS}
          variables={editorVariables}
        />
      </div>
    {:else if tab === "auth"}
      <div class="auth">
        <div class="auth-row">
          <label for="auth-kind">认证方式</label>
          <Select
            id="auth-kind"
            value={draft.auth.kind}
            options={AUTH_KIND_OPTIONS}
            width="100%"
            searchable={false}
            ariaLabel="认证方式"
            onchange={(v) => (draft.auth.kind = v)}
          />
        </div>
        {#if draft.auth.kind === "inherit"}
          <p class="hint">
            继承目录级认证：发送时沿当前接口所在目录向上查找最近一套「目录鉴权与脚本」配置并自动注入；找不到时等同无认证。可在左侧目录右键「目录鉴权与脚本…」中设置。
          </p>
        {:else if draft.auth.kind === "bearer"}
          <div class="auth-row">
            <label for="auth-token">Token</label>
            <input
              id="auth-token"
              class="input mono"
              bind:value={draft.auth.token}
              placeholder={"例如 {{token}}，发送时替换为环境变量"}
              spellcheck="false"
            />
          </div>
          <p class="hint">请求头将自动附加 <code>Authorization: Bearer &lt;token&gt;</code>；若 Headers 中已手动设置 Authorization 则以手动为准。</p>
        {:else if draft.auth.kind === "basic"}
          <div class="auth-row">
            <label for="auth-user">用户名</label>
            <input id="auth-user" class="input mono" bind:value={draft.auth.username} placeholder="username" spellcheck="false" />
          </div>
          <div class="auth-row">
            <label for="auth-pass">密码</label>
            <input id="auth-pass" class="input mono" type="password" bind:value={draft.auth.password} placeholder="password" spellcheck="false" />
          </div>
          <p class="hint">请求头将自动附加 <code>Authorization: Basic base64(username:password)</code>。</p>
        {:else if draft.auth.kind === "apiKey"}
          <div class="auth-row">
            <label for="auth-apikey">Key 名称</label>
            <input id="auth-apikey" class="input mono" bind:value={draft.auth.apiKey} placeholder="例如 X-API-Key" spellcheck="false" />
          </div>
          <div class="auth-row">
            <label for="auth-apikey-value">Key 值</label>
            <input
              id="auth-apikey-value"
              class="input mono"
              bind:value={draft.auth.apiKeyValue}
              placeholder={"例如 {{apiKey}}，发送时替换为环境变量"}
              spellcheck="false"
            />
          </div>
          <div class="auth-row">
            <label for="auth-apikey-in">写入位置</label>
            <Select
              id="auth-apikey-in"
              value={draft.auth.apiKeyIn}
              options={APIKEY_IN_OPTIONS}
              width="100%"
              searchable={false}
              ariaLabel="API Key 写入位置"
              onchange={(v) => (draft.auth.apiKeyIn = v)}
            />
          </div>
          <p class="hint">
            请求头模式附加 <code>{draft.auth.apiKey || "X-API-Key"}: &lt;值&gt;</code>；查询参数模式追加到 URL（已有同名参数时不重复）。若 Headers 中已手动设置同名项则以手动为准。
          </p>
        {:else if draft.auth.kind === "digest"}
          <div class="auth-row">
            <label for="auth-digest-user">用户名</label>
            <input id="auth-digest-user" class="input mono" bind:value={draft.auth.username} placeholder="username" spellcheck="false" />
          </div>
          <div class="auth-row">
            <label for="auth-digest-pass">密码</label>
            <input id="auth-digest-pass" class="input mono" type="password" bind:value={draft.auth.password} placeholder="password" spellcheck="false" />
          </div>
          <p class="hint">
            发送时先发起请求；若返回 <code>401</code> 且带 <code>WWW-Authenticate: Digest</code> 挑战，自动按挑战计算 <code>MD5</code> / <code>SHA-256</code>（含 <code>qop=auth</code>）摘要并重试一次。字段均支持变量替换。
          </p>
        {:else if draft.auth.kind === "oauth2"}
          <div class="auth-row">
            <label for="auth-grant">授权类型</label>
            <Select
              id="auth-grant"
              value={draft.auth.grantType}
              options={GRANT_OPTIONS}
              width="100%"
              searchable={false}
              ariaLabel="OAuth 授权类型"
              onchange={(v) => (draft.auth.grantType = v)}
            />
          </div>
          {#if draft.auth.grantType === "authorization_code"}
            <div class="auth-row">
              <label for="auth-authurl">Auth URL</label>
              <input id="auth-authurl" class="input mono" bind:value={draft.auth.authUrl} placeholder="https://id.example.com/oauth/authorize" spellcheck="false" />
            </div>
          {/if}
          <div class="auth-row">
            <label for="auth-tokenurl">Token URL</label>
            <input id="auth-tokenurl" class="input mono" bind:value={draft.auth.tokenUrl} placeholder="https://id.example.com/oauth/token" spellcheck="false" />
          </div>
          <div class="auth-row">
            <label for="auth-clientid">Client ID</label>
            <input id="auth-clientid" class="input mono" bind:value={draft.auth.clientId} placeholder="client_id" spellcheck="false" />
          </div>
          <div class="auth-row">
            <label for="auth-clientsecret">Client Secret</label>
            <input id="auth-clientsecret" class="input mono" type="password" bind:value={draft.auth.clientSecret} placeholder="client_secret（可留空）" spellcheck="false" />
          </div>
          <div class="auth-row">
            <label for="auth-scope">Scope</label>
            <input id="auth-scope" class="input mono" bind:value={draft.auth.scope} placeholder="例如 read write（可留空）" spellcheck="false" />
          </div>
          {#if draft.auth.grantType === "refresh_token"}
            <div class="auth-row">
              <label for="auth-refresh">Refresh Token</label>
              <input id="auth-refresh" class="input mono" type="password" bind:value={draft.auth.refreshToken} placeholder={"例如 {{refreshToken}}"} spellcheck="false" />
            </div>
          {:else if draft.auth.grantType === "authorization_code"}
            <label class="auth-check">
              <input type="checkbox" bind:checked={draft.auth.pkce} />
              <span>使用 PKCE（S256，推荐）</span>
            </label>
          {/if}
          <label class="auth-check">
            <input type="checkbox" bind:checked={draft.auth.writeBackEnv} />
            <span>将 access token 回写到环境变量</span>
          </label>
          {#if draft.auth.writeBackEnv}
            <div class="auth-row">
              <label for="auth-envvar">变量名</label>
              <input id="auth-envvar" class="input mono" bind:value={draft.auth.envVarName} placeholder="accessToken" spellcheck="false" />
            </div>
          {/if}
          <div class="auth-actions">
            <button
              class="btn btn-ghost auth-clear"
              onclick={() => app.clearOAuthTokens()}
              title={app.activeEnv ? `清除当前环境「${app.activeEnv.name}」内存中的令牌缓存` : "清除内存中的全部 OAuth 令牌缓存"}
            >
              <Icon name="trash" size={13} /> 清除令牌缓存
            </button>
            {#if draft.auth.grantType === "authorization_code"}
              <span class="hint-inline">发送时将打开系统浏览器完成授权，回调由本机 127.0.0.1 随机端口接收</span>
            {:else}
              <span class="hint-inline">令牌按当前环境缓存在内存，过期自动刷新</span>
            {/if}
          </div>
          <p class="hint">
            获取到的 access token 以 <code>Authorization: Bearer &lt;token&gt;</code> 注入；「回写环境变量」需要先在顶栏选中环境，回写后可在其他接口中用 <code>{"{{变量名}}"}</code> 引用。
          </p>
        {:else if draft.auth.kind === "jwt"}
          <div class="auth-row">
            <label for="auth-jwt-alg">签名算法</label>
            <Select
              id="auth-jwt-alg"
              value={draft.auth.jwtAlgorithm || "HS256"}
              options={JWT_ALG_OPTIONS}
              width="100%"
              searchable={false}
              ariaLabel="JWT 签名算法"
              onchange={(v) => (draft.auth.jwtAlgorithm = v)}
            />
          </div>
          <div class="auth-row">
            <label for="auth-jwt-secret">签名密钥</label>
            <input
              id="auth-jwt-secret"
              class="input mono"
              type="password"
              bind:value={draft.auth.jwtSecret}
              placeholder={"支持变量，例如 {{jwtSecret}}"}
              spellcheck="false"
            />
          </div>
          <div class="auth-row">
            <label for="auth-jwt-exp">有效期（秒）</label>
            <input
              id="auth-jwt-exp"
              class="input mono"
              type="number"
              min="0"
              bind:value={draft.auth.jwtExpSeconds}
              placeholder="3600（<=0 不写入 exp）"
              spellcheck="false"
            />
          </div>
          <div class="auth-row">
            <label for="auth-jwt-claims">自定义声明</label>
            <textarea
              id="auth-jwt-claims"
              class="input mono auth-area"
              rows="3"
              bind:value={draft.auth.jwtClaims}
              placeholder={'{"sub":"user-1","role":"admin"}（JSON 对象；可含 {{变量}}）'}
              spellcheck="false"
            ></textarea>
          </div>
          <p class="hint">
            每次发送自动签发 JWT：自动写入 <code>iat</code> 与 <code>exp</code>，按所选 HMAC 算法使用密钥签名，并以 <code>Authorization: Bearer &lt;token&gt;</code> 注入（Headers 中手动设置 Authorization 时优先）。
          </p>
        {:else if draft.auth.kind === "hmac"}
          <div class="auth-row">
            <label for="auth-hmac-alg">算法</label>
            <Select
              id="auth-hmac-alg"
              value={draft.auth.hmacAlgorithm}
              options={HMAC_ALG_OPTIONS}
              width="100%"
              searchable={false}
              ariaLabel="HMAC 算法"
              onchange={(v) => (draft.auth.hmacAlgorithm = v)}
            />
          </div>
          <div class="auth-row">
            <label for="auth-hmac-secret">密钥</label>
            <input
              id="auth-hmac-secret"
              class="input mono"
              type="password"
              bind:value={draft.auth.hmacSecret}
              placeholder={"支持变量，例如 {{apiSecret}}"}
              spellcheck="false"
            />
          </div>
          <div class="auth-row">
            <label for="auth-hmac-tpl">签名模板</label>
            <textarea
              id="auth-hmac-tpl"
              class="input mono auth-area"
              rows="3"
              bind:value={draft.auth.hmacTemplate}
              placeholder={hmacPlaceholder}
              spellcheck="false"
            ></textarea>
          </div>
          <p class="hint">
            模板占位符：<code>{"{{method}}"}</code> <code>{"{{url}}"}</code> <code>{"{{path}}"}</code> <code>{"{{query}}"}</code> <code>{"{{host}}"}</code> <code>{"{{body}}"}</code> <code>{"{{timestamp}}"}</code> <code>{"{{timestampMs}}"}</code> <code>{"{{date}}"}</code> 以及环境变量；对渲染结果计算 HMAC。
          </p>
          <div class="auth-row">
            <label for="auth-hmac-enc">输出编码</label>
            <Select
              id="auth-hmac-enc"
              value={draft.auth.hmacEncoding}
              options={HMAC_ENC_OPTIONS}
              width="100%"
              searchable={false}
              ariaLabel="HMAC 输出编码"
              onchange={(v) => (draft.auth.hmacEncoding = v)}
            />
          </div>
          <div class="auth-row">
            <label for="auth-hmac-header">请求头名称</label>
            <input id="auth-hmac-header" class="input mono" bind:value={draft.auth.hmacHeader} placeholder="Authorization" spellcheck="false" />
          </div>
          <div class="auth-row">
            <label for="auth-hmac-hvalue">请求头值模板</label>
            <input id="auth-hmac-hvalue" class="input mono" bind:value={draft.auth.hmacHeaderValue} placeholder={"HMAC-SHA256 {signature}"} spellcheck="false" />
          </div>
          <p class="hint">
            请求头值模板可用 <code>{"{signature}"}</code>（签名）、<code>{"{timestamp}"}</code>（unix 秒）、<code>{"{algorithm}"}</code>（如 HMAC-SHA256）；若 Headers 中已手动设置同名头则以手动为准。
          </p>
        {:else}
          <p class="hint">当前不启用认证。选择继承目录认证、Bearer、Basic、API Key、Digest、OAuth 2.0、JWT 或 HMAC 后会在发送时自动注入凭证。</p>
        {/if}
      </div>
    {:else if tab === "body"}
      <div class="body-tab">
        <div class="body-bar">
          <div class="seg">
            {#each BODY_TYPES as [val, label] (val)}
              <button class={{ active: draft.bodyType === val }} onclick={() => setBodyType(val)}>{label}</button>
            {/each}
          </div>
          {#if draft.bodyType === "raw"}
            <Select
              value={draft.bodyRawLang}
              options={RAW_LANG_OPTIONS}
              size="sm"
              width="112px"
              searchable={false}
              ariaLabel="raw 子格式"
              onchange={onRawLangChange}
            />
            {#if draft.bodyRawLang === "json"}
              <div class="autogen-split" role="group" aria-label="自动生成">
                <button
                  type="button"
                  class="btn btn-ghost fmt autogen-main"
                  onclick={runAutoGenerate}
                  title={`按当前策略「${autoGenModeInfo.short}」根据 Body 字段结构自动生成并填入运行 Body`}
                  data-testid="auto-gen-btn"
                >
                  <Icon name="sparkles" size={13} /> 自动生成
                </button>
                <button
                  type="button"
                  class="btn btn-ghost fmt autogen-caret"
                  onclick={toggleAutoGenMenu}
                  title="自动生成设置"
                  aria-label="自动生成设置"
                  aria-haspopup="menu"
                  aria-expanded={autoGenMenuOpen}
                  data-testid="auto-gen-menu-btn"
                >
                  <Icon name="chevronDown" size={12} />
                </button>
              </div>
            {/if}
            <button
              class="btn btn-ghost fmt"
              onclick={openDynMenu}
              title="插入动态值：读取环境 / 全局变量、数据生成器、固定值或自定义表达式"
              aria-haspopup="dialog"
              aria-expanded={dynMenuOpen}
              data-testid="insert-dynamic-btn"
            >
              <Icon name="bolt" size={13} /> 动态值
            </button>
            {#if draft.bodyRawLang === "json" || draft.bodyRawLang === "xml"}
              <button
                class="btn btn-ghost fmt"
                onclick={formatBody}
                disabled={formatting || !draft.body.trim()}
                title={draft.bodyRawLang === "xml" ? "格式化 XML" : app.settings.jsonComments ? "格式化 JSON（已开启兼容带注释的 JSON：格式化时自动移除注释）" : "在 Rust 侧用 SIMD 解析并格式化 JSON"}
              >
                <Icon name="wand" size={13} /> {formatting ? "格式化中…" : "格式化"}
              </button>
            {/if}
          {/if}
          {#if formatError}
            <span class="ferr" title={formatError}>{formatError}</span>
          {:else}
            <span class="body-meta">{bodyMeta}</span>
          {/if}
        </div>

        {#if draft.bodyType === "none"}
          <div class="no-body">该请求不携带请求体，选择上方类型以编辑内容。</div>
        {:else if draft.bodyType === "raw"}
          <CodeEditor
            bind:this={rawEditor}
            value={draft.body}
            lang={draft.bodyRawLang === "json" || draft.bodyRawLang === "xml" || draft.bodyRawLang === "javascript" ? draft.bodyRawLang : "text"}
            placeholder={rawPlaceholder}
            variables={editorVariables}
            onChange={(v) => (draft.body = v)}
          />
        {:else if draft.bodyType === "formData" || draft.bodyType === "urlencoded"}
          <BodyFieldsEditor rows={draft.bodyFields} mode={draft.bodyType} />
        {:else if draft.bodyType === "binary"}
          <div class="binary-box">
            <div class="binary-row">
              <div class="binary-path" title={draft.bodyFile}>
                {#if draft.bodyFile}
                  <Icon name="doc" size={14} />
                  <span class="mono binary-file">{draft.bodyFile}</span>
                {:else}
                  <span class="binary-none">尚未选择文件，发送时由 Rust 读取文件内容作为请求体</span>
                {/if}
              </div>
              <button class="btn btn-ghost pick-file" onclick={pickBinaryFile}>
                <Icon name="folder" size={13} /> 选择文件…
              </button>
              {#if draft.bodyFile}
                <button class="icon-btn danger" onclick={() => (draft.bodyFile = "")} title="清除文件" aria-label="清除文件">
                  <Icon name="close" size={13} />
                </button>
              {/if}
            </div>
            <p class="hint">
              二进制 Body 将文件原始字节作为请求体；未手动设置 <code>Content-Type</code> 时按文件扩展名自动推断。
            </p>
          </div>
        {:else if draft.bodyType === "graphql"}
          <div class="gql">
            <div class="gql-col">
              <div class="gql-label">Query</div>
              <div class="gql-editor">
                <CodeEditor
                  value={draft.body}
                  lang="text"
                  placeholder={"query {\n  user(id: 1) {\n    id\n    name\n  }\n}"}
                  variables={editorVariables}
                  onChange={(v) => (draft.body = v)}
                />
              </div>
            </div>
            <div class="gql-col">
              <div class="gql-label">Variables (JSON)</div>
              <CodeEditor
                value={draft.graphqlVariables}
                lang="json"
                placeholder={'{\n  "id": 1\n}'}
                variables={editorVariables}
                onChange={(v) => (draft.graphqlVariables = v)}
              />
            </div>
          </div>
        {/if}
      </div>
    {:else if tab === "settings"}
      <div class="settings-tab">
        <div class="set-grid">
          <label class="set-label" for="req-timeout">请求超时（毫秒）</label>
          <div class="set-control">
            <input
              id="req-timeout"
              class="input mono set-input"
              type="number"
              min="0"
              max="600000"
              step="1000"
              value={draft.reqTimeoutMs ?? ""}
              oninput={onTimeoutInput}
              placeholder={String(app.settings.requestTimeoutMs)}
            />
            <span class="set-hint">
              留空跟随全局（{app.settings.requestTimeoutMs === 0 ? "不限制" : app.settings.requestTimeoutMs + " ms"}）；填 0 表示不限制
            </span>
          </div>
          <label class="set-label" for="req-redirect">跟随重定向</label>
          <div class="set-control">
            <Select
              id="req-redirect"
              value={draft.reqFollowRedirects === null ? "inherit" : draft.reqFollowRedirects ? "on" : "off"}
              options={redirectOptions}
              width="240px"
              searchable={false}
              ariaLabel="跟随重定向"
              onchange={(v) => triBoolChange("reqFollowRedirects", v)}
            />
          </div>
          <label class="set-label" for="req-ssl">TLS 证书校验</label>
          <div class="set-control">
            <Select
              id="req-ssl"
              value={draft.reqSslVerify === null ? "inherit" : draft.reqSslVerify ? "on" : "off"}
              options={sslOptions}
              width="240px"
              searchable={false}
              ariaLabel="TLS 证书校验"
              onchange={(v) => triBoolChange("reqSslVerify", v)}
            />
            <span class="set-hint">跳过校验仅用于自签名证书的本地调试</span>
          </div>
        </div>
        <div class="temp-vars-row">
          <span class="set-hint">临时变量：{tempVarCount} 个（仅本次会话，优先级最高）</span>
          <button class="btn btn-ghost" onclick={() => (app.modal = "variables")}>
            <Icon name="sliders" size={13} /> 管理变量
          </button>
        </div>
        <div class="set-foot">
          <button class="btn btn-ghost" onclick={() => app.setModule("settings")}>
            <Icon name="settings" size={13} /> 编辑全局请求设置
          </button>
          {#if hasReqOverride}
            <button
              class="btn btn-ghost"
              onclick={() => {
                draft.reqTimeoutMs = null;
                draft.reqFollowRedirects = null;
                draft.reqSslVerify = null;
              }}
            >
              全部恢复跟随全局
            </button>
          {/if}
        </div>
      </div>
    {:else if tab === "scripts"}
      <ScriptPanel interfaceId={app.activeTab?.kind === "interface" ? draft.interfaceId : ""} />
    {/if}
  </div>
</section>

{#if prefixSearchOpen && app.activeTab}
  <PrefixSearchModal
    tabKey={app.activeTab.key}
    currentPrefix={basePrefixInfo.text}
    currentOverride={draft.designParams?.baseUrlOverride ?? ""}
    currentPath={requestPathSuffix(draft.url)}
    onclose={() => (prefixSearchOpen = false)}
  />
{/if}

{#if autoGenMenuOpen}
  <!-- 透明遮罩：点击面板外部关闭菜单（避免依赖冒泡判断，防止切换子视图时误关） -->
  <button
    {@attach portal}
    type="button"
    class="menu-backdrop"
    tabindex="-1"
    aria-label="关闭自动生成菜单"
    data-testid="auto-gen-backdrop"
    onclick={() => (autoGenMenuOpen = false)}
  ></button>
  <div
    {@attach portal}
    class="autogen-menu"
    role="menu"
    tabindex="-1"
    aria-label="自动生成"
    data-testid="auto-gen-menu"
    style="left:{autoGenMenuPos.left}px; top:{autoGenMenuPos.top}px;"
  >
    <button
      type="button"
      class="autogen-menu-item"
      role="menuitem"
      onclick={openAutoGenSettings}
      data-testid="auto-gen-settings-btn"
    >
      <Icon name="sliders" size={13} />
      <span>自动生成设置</span>
    </button>
    <div class="autogen-menu-cur" data-testid="auto-gen-current-mode">当前：{autoGenModeInfo.short}</div>
  </div>
{/if}

{#if dynMenuOpen}
  <button
    {@attach portal}
    type="button"
    class="menu-backdrop"
    tabindex="-1"
    aria-label="关闭动态值面板"
    data-testid="dyn-backdrop"
    onclick={closeDynMenu}
  ></button>
  <div
    {@attach portal}
    class="dyn-menu"
    role="dialog"
    tabindex="-1"
    aria-label="插入动态值"
    data-testid="insert-dynamic-menu"
    style="left:{dynMenuPos.left}px; top:{dynMenuPos.top}px;"
  >
    <div class="dyn-head">
      {#if dynView === "root"}
        <span class="dyn-title">插入动态值</span>
      {:else}
        <button type="button" class="dyn-back" onclick={() => (dynView = "root")} title="返回" aria-label="返回上一级">
          <Icon name="chevronLeft" size={14} />
        </button>
        <span class="dyn-title">{dynViewTitle}</span>
      {/if}
      <button type="button" class="dyn-close" onclick={closeDynMenu} title="关闭" aria-label="关闭插入动态值面板">
        <Icon name="close" size={12} />
      </button>
    </div>

    {#if dynView === "root"}
      <div class="dyn-cats">
        <button type="button" class="dyn-cat" onclick={() => (dynView = "vars")} data-testid="dyn-cat-vars">
          <span class="dyn-cat-ico ic-var"><Icon name="key" size={15} /></span>
          <span class="dyn-cat-txt">
            <span class="dyn-cat-title">读取变量</span>
            <span class="dyn-cat-sub">读取环境变量 / 全局变量 / 测试数据</span>
          </span>
          <span class="dyn-cat-arrow"><Icon name="chevronRight" size={14} /></span>
        </button>
        <button type="button" class="dyn-cat" onclick={() => (dynView = "mock")} data-testid="dyn-cat-mock">
          <span class="dyn-cat-ico ic-mock"><Icon name="sparkles" size={15} /></span>
          <span class="dyn-cat-txt">
            <span class="dyn-cat-title">数据生成器</span>
            <span class="dyn-cat-sub">生成特定规则 / 随机数据（Mock）</span>
          </span>
          <span class="dyn-cat-arrow"><Icon name="chevronRight" size={14} /></span>
        </button>
        <button type="button" class="dyn-cat" onclick={() => (dynView = "fixed")} data-testid="dyn-cat-fixed">
          <span class="dyn-cat-ico ic-fixed"><Icon name="hash" size={15} /></span>
          <span class="dyn-cat-txt">
            <span class="dyn-cat-title">固定值</span>
            <span class="dyn-cat-sub">写死固定值，可进一步数据处理，如加密</span>
          </span>
          <span class="dyn-cat-arrow"><Icon name="chevronRight" size={14} /></span>
        </button>
        <button type="button" class="dyn-cat" onclick={() => (dynView = "expr")} data-testid="dyn-cat-expr">
          <span class="dyn-cat-ico ic-expr"><Icon name="code" size={15} /></span>
          <span class="dyn-cat-txt">
            <span class="dyn-cat-title">自定义表达式</span>
            <span class="dyn-cat-sub">满足特定复杂的业务场景需求</span>
          </span>
          <span class="dyn-cat-arrow"><Icon name="chevronRight" size={14} /></span>
        </button>
      </div>
    {:else if dynView === "vars"}
      <div class="dyn-scroll" data-testid="dyn-panel-vars">
        {#if scopedVars.length === 0}
          <div class="dyn-empty">当前环境 / 全局变量为空；可在「环境」模块添加变量后插入。</div>
        {:else}
          {#each scopedVars.slice(0, 120) as v, i (i)}
            <button
              type="button"
              class="dyn-var"
              onclick={() => insertDynamicToken(`{{${v.key}}}`)}
              title={`${v.key} = ${v.value || "（空）"}`}
            >
              <span class="dyn-var-key mono">{v.key}</span>
              <span class="dyn-var-val">{v.value || "（空）"}</span>
            </button>
          {/each}
        {/if}
      </div>
      <div class="dyn-foot">点击变量插入 <code>{"{{变量名}}"}</code>，发送时替换为当前环境 / 全局 / 临时变量的值。</div>
    {:else if dynView === "mock"}
      <div class="dyn-scroll" data-testid="dyn-panel-mock">
        {#each MOCK_GROUPS as g (g.label)}
          <div class="dyn-group-title">{g.label}</div>
          {#each g.items as it (it.key)}
            <button
              type="button"
              class="dyn-item"
              onclick={() => insertDynamicToken(it.token)}
              title={`${it.hint}，插入 ${it.token}`}
            >
              <span class="dyn-item-label">{it.label}</span>
              <span class="dyn-item-token mono">{it.token}</span>
            </button>
          {/each}
        {/each}
      </div>
      <div class="dyn-foot">点击生成器插入动态值；发送 JSON 时由后端实时生成新的随机值。</div>
    {:else if dynView === "fixed"}
      <div class="dyn-form" data-testid="dyn-panel-fixed">
        <label class="dyn-field-label" for="dyn-fixed-input">固定值内容</label>
        <textarea
          id="dyn-fixed-input"
          class="dyn-input mono"
          rows="4"
          placeholder="输入要写死在 Body 中的文本"
          spellcheck="false"
          bind:value={dynFixedText}
          onkeydown={(e) => {
            if (e.key === "Enter" && !e.shiftKey) {
              e.preventDefault();
              insertFixedValue();
            }
          }}
        ></textarea>
        <div class="dyn-form-actions">
          <span class="dyn-form-hint">原样插入到 Body 光标处</span>
          <button type="button" class="btn btn-primary btn-sm" onclick={insertFixedValue} disabled={!dynFixedText} data-testid="dyn-fixed-insert">
            插入
          </button>
        </div>
      </div>
    {:else if dynView === "expr"}
      <div class="dyn-form" data-testid="dyn-panel-expr">
        <label class="dyn-field-label" for="dyn-expr-input">自定义表达式 / 模板</label>
        <textarea
          id="dyn-expr-input"
          class="dyn-input mono"
          rows="4"
          placeholder={"例如：{{$randomString}}-{{$timestamp}} 或 {{baseUrl}}/api/{{$uuid}}"}
          spellcheck="false"
          bind:value={dynExprText}
          onkeydown={(e) => {
            if (e.key === "Enter" && !e.shiftKey) {
              e.preventDefault();
              insertCustomExpr();
            }
          }}
        ></textarea>
        <div class="dyn-form-actions">
          <span class="dyn-form-hint">支持 {"{{变量}}"} 与 {"{{$uuid}}"} 等动态值，发送时由后端解析</span>
          <button type="button" class="btn btn-primary btn-sm" onclick={insertCustomExpr} disabled={!dynExprText.trim()} data-testid="dyn-expr-insert">
            插入
          </button>
        </div>
      </div>
    {/if}
  </div>
{/if}

{#if autoGenModalOpen}
  <SchemaAutoGenModal schemaText={autoGenSchema} onClose={() => (autoGenModalOpen = false)} onApply={applyAutoGenerated} />
{/if}

<style>
  .req {
    position: relative;
    z-index: 10;
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 11px 14px 12px;
  }
  .title-row {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .badge {
    display: inline-flex;
    align-items: center;
    height: 20px;
    padding: 0 7px;
    flex-shrink: 0;
    font-family: var(--mono);
    font-size: var(--text-2xs);
    font-weight: 700;
    letter-spacing: 0.05em;
    border-radius: var(--r-sm);
    background: var(--surface-2);
    border: 1px solid var(--border);
  }
  .name-input {
    flex: 1;
    min-width: 0;
    height: 28px;
    padding: 0 8px;
    border-radius: var(--r-md);
    border: 1px solid transparent;
    background: transparent;
    color: var(--text-strong);
    font-size: var(--text-md);
    font-weight: var(--weight-semibold);
    letter-spacing: var(--tracking-tight);
    outline: none;
    transition: background var(--dur-1) var(--ease), border-color var(--dur-1) var(--ease), box-shadow var(--dur-2) var(--ease);
  }
  .name-input::placeholder {
    color: var(--text-faint);
    font-weight: var(--weight-regular);
  }
  .name-input:hover {
    background: var(--surface-1);
  }
  .name-input:focus {
    background: var(--surface-2);
    border-color: rgba(var(--accent-rgb), 0.6);
    box-shadow: var(--ring);
  }
  .state {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 22px;
    padding: 0 8px;
    border-radius: var(--r-full);
    border: 1px solid var(--border);
    background: var(--surface-1);
    font-size: var(--text-xs);
    color: var(--text-faint);
    white-space: nowrap;
    flex-shrink: 0;
  }
  .state.dirty {
    color: var(--warn);
    border-color: rgba(251, 191, 36, 0.32);
    background: rgba(251, 191, 36, 0.08);
  }
  .url-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .url-row :global(.sel-method) {
    flex-shrink: 0;
    height: 38px;
    border-radius: var(--r-lg);
    font-family: var(--mono);
  }
  .url-wrap {
    position: relative;
    flex: 1;
    min-width: 0;
  }
  .url-input.has-clear {
    padding-right: 32px;
  }
  .url-clear {
    position: absolute;
    top: 50%;
    right: 7px;
    transform: translateY(-50%);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 22px;
    height: 22px;
    padding: 0;
    border: none;
    border-radius: 6px;
    background: rgba(var(--tint), 0.05);
    color: var(--text-dim);
    cursor: pointer;
    transition: background 0.15s, color 0.15s;
  }
  .url-clear:hover {
    background: rgba(251, 113, 133, 0.2);
    color: var(--danger);
  }
  .url-suggest {
    position: absolute;
    top: calc(100% + 6px);
    left: 0;
    right: 0;
    z-index: 40;
    display: flex;
    flex-direction: column;
    gap: 1px;
    max-height: 268px;
    overflow-y: auto;
    padding: 5px;
    border-radius: 11px;
    border: 1px solid var(--border-strong);
    background: var(--popover);
    box-shadow: 0 16px 40px rgba(0, 0, 0, 0.55), 0 0 0 1px rgba(var(--accent-rgb), 0.08);
    backdrop-filter: blur(18px);
    animation: suggestIn 0.14s var(--ease);
  }
  @keyframes suggestIn {
    from {
      opacity: 0;
      transform: translateY(-4px);
    }
  }
  .suggest-item {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    min-width: 0;
    height: 30px;
    padding: 0 8px;
    border: none;
    border-radius: 7px;
    background: transparent;
    color: var(--text-dim);
    text-align: left;
    cursor: pointer;
    font-family: inherit;
    transition: background 0.12s, color 0.12s;
  }
  .suggest-item:hover,
  .suggest-item.active {
    background: rgba(var(--accent-rgb), 0.16);
    color: var(--text);
  }
  .suggest-item .badge {
    font-size: calc(9.5px * var(--font-scale));
    padding: 1px 6px;
  }
  .suggest-url {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: calc(11.5px * var(--font-scale));
  }
  .url-input {
    width: 100%;
    height: 38px;
    padding: 0 12px;
    border-radius: var(--r-lg);
    border: 1px solid var(--border);
    background: var(--inset-2);
    color: var(--text);
    font-size: var(--text-base);
    letter-spacing: 0.01em;
    outline: none;
    box-shadow: inset 0 1px 0 rgba(0, 0, 0, 0.14);
    transition: border-color var(--dur-1) var(--ease), box-shadow var(--dur-2) var(--ease), background var(--dur-1) var(--ease);
  }
  .url-input::placeholder {
    color: var(--text-faint);
    font-family: var(--font);
    font-size: var(--text-sm);
  }
  .url-input:hover {
    border-color: var(--border-strong);
  }
  .url-input:focus {
    border-color: rgba(var(--accent-rgb), 0.7);
    background: var(--inset-2);
    box-shadow: var(--ring), inset 0 1px 0 rgba(0, 0, 0, 0.14);
  }
  .send-btn {
    flex-shrink: 0;
    display: inline-flex;
    align-items: center;
    gap: 7px;
    height: 38px;
    padding: 0 12px 0 16px;
    border-radius: var(--r-lg);
    border: 1px solid rgba(var(--tint), 0.18);
    background: var(--grad-btn);
    color: #fff;
    font-size: var(--text-base);
    font-weight: var(--weight-semibold);
    letter-spacing: 0.02em;
    cursor: pointer;
    box-shadow:
      0 8px 22px rgba(var(--accent-rgb), 0.4),
      0 1px 2px rgba(0, 0, 0, 0.25),
      inset 0 1px 0 rgba(255, 255, 255, 0.3);
    transition:
      transform var(--dur-1) var(--ease),
      box-shadow var(--dur-2) var(--ease),
      background var(--dur-1) var(--ease),
      filter var(--dur-1) var(--ease);
  }
  .send-btn:hover {
    background: var(--grad-btn-hover);
    box-shadow:
      0 12px 30px rgba(var(--accent-rgb), 0.5),
      0 2px 4px rgba(0, 0, 0, 0.25),
      inset 0 1px 0 rgba(255, 255, 255, 0.34);
  }
  .send-btn:active {
    transform: translateY(0.5px) scale(0.985);
  }
  .send-btn.cancel {
    background: linear-gradient(135deg, #fb7185, #e11d48);
    box-shadow: 0 6px 22px rgba(225, 29, 72, 0.4), inset 0 1px 0 rgba(var(--tint), 0.25);
  }
  .elapsed {
    font-size: calc(11.5px * var(--font-scale));
    min-width: 46px;
    text-align: right;
    opacity: 0.92;
  }
  .tabs {
    display: flex;
    align-items: center;
    gap: 2px;
    border-bottom: 1px solid var(--border);
    margin-top: 2px;
  }
  .tabs > button {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 32px;
    padding: 0 12px;
    border: none;
    border-radius: var(--r-md) var(--r-md) 0 0;
    background: transparent;
    color: var(--text-dim);
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
    cursor: pointer;
    transition: color var(--dur-1) var(--ease), background var(--dur-1) var(--ease);
  }
  .tabs > button::after {
    content: "";
    position: absolute;
    left: 10px;
    right: 10px;
    bottom: -1px;
    height: 2px;
    border-radius: 2px;
    background: var(--grad-line);
    box-shadow: 0 0 12px rgba(var(--accent-rgb), 0.8);
    opacity: 0;
    transform: scaleX(0.4);
    transition: opacity var(--dur-2) var(--ease), transform var(--dur-3) var(--ease-spring);
  }
  .tabs > button:hover {
    background: var(--hover);
    color: var(--text);
  }
  .tabs > button.active {
    color: var(--ink-1);
  }
  .tabs > button.active::after {
    opacity: 1;
    transform: scaleX(1);
  }
  .pill {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 16px;
    height: 15px;
    padding: 0 4px;
    border-radius: var(--r-full);
    background: var(--surface-3);
    color: var(--text-dim);
    font-size: var(--text-2xs);
    font-weight: var(--weight-semibold);
    font-variant-numeric: tabular-nums;
    line-height: 1;
  }
  .tabs > button.active .pill {
    background: rgba(var(--accent-rgb), 0.22);
    color: var(--accent-ink);
  }
  .dot-ind {
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: var(--accent-2);
    box-shadow: 0 0 6px var(--accent-2);
  }
  .tab-hint {
    margin-left: auto;
    padding-right: 4px;
    font-size: calc(11px * var(--font-scale));
    color: var(--text-faint);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .path-holder {
    display: none;
  }
  .path-holder.show {
    display: block;
  }
  .tab-body {
    height: var(--tab-body-h, 210px);
    overflow-y: auto;
    padding: 8px 2px 2px;
  }
  .case-title-inline {
    display: flex;
    align-items: center;
    gap: 8px;
    flex: 1;
    min-width: 0;
  }
  .flask-ico {
    display: inline-flex;
    color: #a855f7;
    flex-shrink: 0;
  }
  :global([data-theme="light"]) .flask-ico {
    color: #7e22ce;
  }
  .ct-label {
    font-size: var(--text-md);
    font-weight: var(--weight-semibold);
    color: var(--text-strong);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .url-extra-actions {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
    margin-left: 2px;
  }
  .tab-body.case-scroll {
    height: clamp(260px, 38vh, 460px);
    overflow-y: auto;
    padding: 8px 4px 8px 2px;
  }
  .tab-body.scripts-body {
    height: clamp(320px, 46vh, 520px);
  }
  .tab-body.body-mode {
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .tab-body.body-mode :global(.editor-wrap) {
    flex: 1;
    min-height: 0;
    height: auto;
  }
  .headers-tab {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-height: 0;
  }
  .headers-bar {
    position: relative;
    z-index: 2;
    display: flex;
    align-items: center;
    gap: 10px;
    flex-shrink: 0;
  }
  .preset-wrap {
    position: relative;
    flex-shrink: 0;
  }
  .preset-btn {
    height: 26px;
    padding: 0 8px;
    gap: 5px;
    font-size: calc(12px * var(--font-scale));
    color: var(--accent-ink);
    border-color: rgba(var(--accent-rgb), 0.3);
    background: rgba(var(--accent-rgb), 0.1);
  }
  .preset-btn:hover {
    background: rgba(var(--accent-rgb), 0.18);
    border-color: rgba(var(--accent-rgb), 0.5);
  }
  .preset-menu {
    position: absolute;
    top: calc(100% + 5px);
    left: 0;
    width: 316px;
    max-height: 160px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 1px;
    padding: 4px;
    border-radius: 10px;
    border: 1px solid var(--border-strong);
    background: var(--popover);
    box-shadow: 0 14px 34px rgba(0, 0, 0, 0.55);
    backdrop-filter: blur(18px);
    animation: suggestIn 0.14s var(--ease);
  }
  .preset-item {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    min-width: 0;
    height: 27px;
    padding: 0 8px;
    border: none;
    border-radius: 6px;
    background: transparent;
    color: var(--text-dim);
    font-size: calc(11.5px * var(--font-scale));
    text-align: left;
    cursor: pointer;
    transition: background 0.12s, color 0.12s;
  }
  .preset-item:hover {
    background: rgba(var(--accent-rgb), 0.16);
    color: var(--text);
  }
  .preset-key {
    flex-shrink: 0;
    width: 118px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--syn-key);
  }
  .preset-val {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text-dim);
  }
  .headers-tip {
    margin-left: auto;
    font-size: calc(11px * var(--font-scale));
    color: var(--text-faint);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .auth {
    display: flex;
    flex-direction: column;
    gap: 9px;
    max-width: 580px;
    padding: 4px 4px 2px;
  }
  .auth-row {
    display: grid;
    grid-template-columns: 84px 1fr;
    align-items: center;
    gap: 10px;
  }
  .auth-row label {
    font-size: calc(12px * var(--font-scale));
    color: var(--text-dim);
  }
  .auth-row .auth-area {
    height: auto;
    min-height: 58px;
    padding: 7px 10px;
    line-height: 1.55;
    resize: vertical;
  }
  .auth-check {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-left: 94px;
    font-size: calc(12px * var(--font-scale));
    color: var(--text-dim);
    cursor: pointer;
    user-select: none;
  }
  .auth-check input {
    accent-color: var(--accent);
    width: 14px;
    height: 14px;
    margin: 0;
    cursor: pointer;
  }
  .auth-actions {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 10px;
    margin-left: 94px;
  }
  .auth-clear {
    height: 26px;
    padding: 0 10px;
    font-size: calc(12px * var(--font-scale));
    gap: 6px;
    flex-shrink: 0;
  }
  .hint-inline {
    font-size: calc(11.5px * var(--font-scale));
    color: var(--text-faint);
    line-height: 1.5;
  }
  .hint {
    margin: 2px 0 0;
    font-size: calc(11.5px * var(--font-scale));
    line-height: 1.65;
    color: var(--text-faint);
  }
  .hint code {
    font-family: var(--mono);
    font-size: calc(11px * var(--font-scale));
    padding: 1px 5px;
    border-radius: 5px;
    background: rgba(var(--tint), 0.07);
    color: var(--accent-ink);
  }
  .body-tab {
    display: flex;
    flex-direction: column;
    gap: 8px;
    height: 100%;
  }
  .body-bar {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px 8px;
    flex-shrink: 0;
  }
  .seg {
    display: inline-flex;
    flex-shrink: 0;
    gap: 2px;
    padding: 3px;
    border-radius: var(--r-lg);
    background: var(--surface-1);
    border: 1px solid var(--border);
  }
  .seg button {
    height: 24px;
    padding: 0 10px;
    border: none;
    border-radius: var(--r-sm);
    background: transparent;
    color: var(--text-dim);
    font-size: var(--text-xs);
    font-weight: var(--weight-medium);
    cursor: pointer;
    white-space: nowrap;
    transition: background var(--dur-1) var(--ease), color var(--dur-1) var(--ease);
  }
  .seg button:hover {
    color: var(--text);
  }
  .seg button.active {
    background: rgba(var(--accent-rgb), 0.22);
    color: var(--ink-1);
    box-shadow: inset 0 1px 0 rgba(var(--tint), 0.1);
  }
  .fmt {
    height: 26px;
    padding: 0 8px;
    font-size: calc(12px * var(--font-scale));
  }
  .autogen-split {
    display: inline-flex;
    align-items: center;
    flex-shrink: 0;
    height: 26px;
    border-radius: var(--r-md);
    transition: background var(--dur-1) var(--ease);
  }
  .autogen-split:hover,
  .autogen-split:focus-within {
    background: var(--hover);
  }
  .autogen-split .fmt {
    padding: 0;
    background: transparent;
    border-color: transparent;
  }
  .autogen-split .autogen-main {
    padding: 0 4px 0 8px;
    gap: 4px;
  }
  .autogen-split .autogen-caret {
    padding: 0 6px 0 3px;
    color: var(--text-faint);
  }
  .autogen-split:hover .fmt,
  .autogen-split .fmt:hover {
    background: transparent;
    border-color: transparent;
    color: var(--text);
  }
  .autogen-split:hover .autogen-caret {
    color: var(--text-dim);
  }
  .menu-backdrop {
    position: fixed;
    inset: 0;
    z-index: 95;
    margin: 0;
    padding: 0;
    border: 0;
    background: transparent;
    cursor: default;
  }
  .autogen-menu {
    position: fixed;
    z-index: 97;
    width: 208px;
    padding: 4px;
    border: 1px solid var(--border-strong);
    border-radius: var(--r-md);
    background: var(--popover-solid);
    color: var(--text);
    box-shadow: var(--shadow-pop);
    font-size: var(--text-xs);
  }
  .autogen-menu-item {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    height: 32px;
    padding: 0 8px;
    border: 0;
    border-radius: var(--r-sm);
    background: transparent;
    color: var(--text-strong);
    font-size: var(--text-xs);
    font-weight: var(--weight-medium);
    text-align: left;
    cursor: pointer;
  }
  .autogen-menu-item:hover {
    background: var(--accent-soft);
    color: var(--accent-ink);
  }
  .autogen-menu-cur {
    padding: 3px 8px 5px 29px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 11px;
    color: var(--text-faint);
  }
  .body-meta {
    margin-left: auto;
    font-size: calc(11px * var(--font-scale));
    color: var(--text-faint);
    white-space: nowrap;
  }
  .ferr {
    margin-left: auto;
    max-width: 55%;
    font-size: calc(11.5px * var(--font-scale));
    color: var(--danger);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .no-body {
    flex: 1;
    display: flex;
    align-items: center;
    justify-content: center;
    border: 1px dashed var(--border);
    border-radius: 10px;
    color: var(--text-faint);
    font-size: calc(12px * var(--font-scale));
  }
  .binary-box {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .binary-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .binary-path {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 7px;
    height: 34px;
    padding: 0 10px;
    border-radius: 9px;
    border: 1px solid var(--border);
    background: var(--inset);
    color: var(--accent-ink);
  }
  .binary-file {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: calc(12px * var(--font-scale));
    color: var(--text);
  }
  .binary-none {
    font-size: calc(12px * var(--font-scale));
    color: var(--text-faint);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pick-file {
    flex-shrink: 0;
    height: 34px;
    padding: 0 10px;
    gap: 6px;
    font-size: calc(12px * var(--font-scale));
  }
  .gql {
    flex: 1;
    min-height: 0;
    display: flex;
    gap: 10px;
  }
  .gql-col {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .gql-editor {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .gql-editor :global(.editor-wrap) {
    flex: 1;
    min-height: 0;
    height: auto;
  }
  .gql-label {
    flex-shrink: 0;
    padding-left: 2px;
    font-size: calc(10.5px * var(--font-scale));
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--text-faint);
  }
  .url-act {
    flex-shrink: 0;
    width: 32px;
    height: 32px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border-radius: var(--r-md);
    border: 1px solid transparent;
    background: transparent;
    color: var(--text-dim);
    cursor: pointer;
    transition:
      background var(--dur-1) var(--ease),
      color var(--dur-1) var(--ease),
      border-color var(--dur-1) var(--ease),
      transform var(--dur-1) var(--ease);
  }
  .url-act:hover {
    background: var(--hover);
    border-color: var(--border);
    color: var(--accent-ink);
  }
  .url-act:active {
    transform: scale(0.94);
  }
  .quick-tag {
    color: var(--accent-ink);
  }
  .save-as-btn {
    height: 28px;
    padding: 0 9px;
    font-size: calc(11.5px * var(--font-scale));
    flex-shrink: 0;
  }
  .settings-tab {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 2px 4px 6px;
  }
  .set-grid {
    display: grid;
    grid-template-columns: 150px minmax(0, 1fr);
    gap: 10px 14px;
    align-items: center;
  }
  .set-label {
    font-size: calc(12px * var(--font-scale));
    color: var(--text-dim);
  }
  .set-control {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
    min-width: 0;
  }
  .set-input {
    width: 220px;
    max-width: 100%;
  }
  .set-hint {
    font-size: calc(11px * var(--font-scale));
    color: var(--text-faint);
  }
  .temp-vars-row {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    padding-top: 8px;
    border-top: 1px solid var(--border);
  }
  .set-foot {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    padding-top: 2px;
  }

  /* ---------- workbench refinement overrides ---------- */
  .req {
    gap: 6px;
    padding: 8px 14px 0;
    background: var(--panel);
    border: 0;
    border-radius: 0;
    box-shadow: none;
  }
  .title-row {
    gap: 8px;
    min-height: 28px;
  }
  .name-input {
    flex: 0 1 auto;
    width: auto;
    max-width: 46%;
    min-width: 120px;
    font-size: var(--text-md);
    font-weight: var(--weight-semibold);
  }
  .name-input {
    flex: 1;
  }
  .state {
    height: auto;
    padding: 0 4px;
    border: 0;
    background: none;
    font-size: var(--text-xs);
    color: var(--text-faint);
  }
  .state.dirty {
    background: none;
    border-color: transparent;
    color: var(--warn);
  }
  .quick-mode-label {
    font-size: var(--text-xs);
    color: var(--text-faint);
  }
  .save-as-btn {
    height: 26px;
    padding: 0 7px;
    font-size: var(--text-xs);
    color: var(--text-dim);
  }
  .url-combo {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    height: 36px;
    border: 1px solid var(--border-strong);
    border-radius: var(--r-md);
    background: var(--inset-2);
    overflow: visible;
    transition: border-color var(--dur-1) var(--ease), box-shadow var(--dur-1) var(--ease);
  }
  .url-combo:hover {
    border-color: rgba(var(--accent-rgb), 0.38);
  }
  .url-combo:focus-within {
    border-color: var(--accent);
    box-shadow: var(--ring);
  }
  .url-combo :global(.sel-method) {
    height: 34px !important;
    border: 0 !important;
    border-right: 1px solid var(--border) !important;
    border-radius: 5px 0 0 5px !important;
    background: transparent !important;
    box-shadow: none !important;
    padding: 0 9px 0 11px;
    font-family: var(--mono);
  }
  .url-combo :global(.sel-method:hover),
  .url-combo :global(.sel-method.open) {
    background: var(--hover) !important;
  }
  .url-wrap {
    align-self: stretch;
    display: flex;
    align-items: center;
  }
  .url-input {
    height: 34px;
    border: 0;
    border-radius: 0;
    background: transparent;
    box-shadow: none;
    font-size: var(--text-base);
  }
  .url-input:hover,
  .url-input:focus {
    border-color: transparent;
    background: transparent;
    box-shadow: none;
  }
  .send-btn {
    height: 36px;
    padding: 0 18px;
    border-radius: var(--r-md);
    border: 1px solid transparent;
    background: var(--accent);
    color: var(--accent-contrast);
    font-weight: var(--weight-semibold);
    box-shadow: none;
  }
  .send-btn:hover {
    background: var(--accent-hover);
    box-shadow: none;
    transform: none;
  }
  .send-btn:active {
    transform: none;
  }
  .send-btn.cancel {
    background: var(--danger);
    box-shadow: none;
  }
  .tabs {
    margin: 4px -14px 0;
    padding: 0 12px;
    gap: 2px;
  }
  .tabs > button {
    height: 33px;
    padding: 0 11px;
  }
  .tabs > button::after {
    left: 10px;
    right: 10px;
    height: 2px;
    border-radius: 0;
    background: var(--accent);
    box-shadow: none;
    transform: none;
  }
  .tabs > button.active {
    color: var(--accent-ink);
  }
  .dot-ind {
    background: var(--accent);
    box-shadow: none;
  }
  .tab-hint {
    margin-left: auto;
    padding-right: 6px;
  }
  .tab-tools {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    flex-shrink: 0;
    margin-left: 4px;
  }
  .tab-tools .url-act {
    width: 26px;
    height: 26px;
    background: transparent;
    border-color: transparent;
    color: var(--text-dim);
  }
  .tab-tools .url-act:hover {
    background: var(--hover);
    color: var(--text-strong);
    border-color: transparent;
  }
  .tab-body {
    padding-top: 6px;
  }

  /* ---------- narrow pane (left-right split) adaptation ---------- */
  .req {
    container-type: inline-size;
  }
  .tabs {
    flex-wrap: nowrap;
    overflow-x: auto;
    scrollbar-width: none;
  }
  .tabs::-webkit-scrollbar {
    display: none;
  }
  .tabs > button {
    flex-shrink: 0;
    white-space: nowrap;
  }
  @container (max-width: 780px) {
    .tab-hint {
      display: none;
    }
    .tab-tools {
      margin-left: auto;
    }
    .tabs {
      padding: 0 8px;
    }
    .tabs > button {
      padding: 0 8px;
      font-size: var(--text-xs);
    }
  }
  @container (max-width: 500px) {
    .save-as-btn {
      font-size: 0;
      gap: 0;
      padding: 0 6px;
    }
    .name-input {
      min-width: 80px;
      font-size: var(--text-base);
    }
    .send-btn {
      padding: 0 13px;
    }
  }
  .resolved-bar {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 24px;
    margin: 2px 0 0;
    padding: 2px 8px;
    border-radius: var(--r-sm);
    background: var(--panel-inset);
    border: 1px solid var(--border);
  }
  .resolved-bar.warn {
    border-color: rgba(251, 113, 133, 0.35);
    background: rgba(251, 113, 133, 0.06);
  }
  .scope-badges {
    flex-shrink: 0;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding-right: 8px;
    border-right: 1px solid var(--border);
  }
  .scope-tag {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 19px;
    padding: 0 6px;
    border-radius: 3px;
    font-size: 10.5px;
    font-weight: 600;
    letter-spacing: 0.01em;
    white-space: nowrap;
    cursor: default;
    user-select: none;
  }
  .scope-tag.env.t-sit {
    background: rgba(59, 130, 246, 0.14);
    color: #3b82f6;
  }
  .scope-tag.env.t-uat {
    background: rgba(245, 158, 11, 0.15);
    color: #d97706;
  }
  .scope-tag.env.t-prod {
    background: rgba(244, 63, 94, 0.16);
    color: #e11d48;
  }
  :global([data-theme="light"]) .scope-tag.env.t-sit {
    color: #1d4ed8;
  }
  :global([data-theme="light"]) .scope-tag.env.t-uat {
    color: #b45309;
  }
  :global([data-theme="light"]) .scope-tag.env.t-prod {
    color: #be123c;
  }
  .scope-tag.env.t-other {
    background: var(--surface-2);
    color: var(--text-dim);
  }
  .scope-tag.svc {
    font-weight: 500;
    background: var(--surface-2);
    color: var(--text);
    border: 1px solid var(--border);
  }
  .scope-tag.svc.c-gateway {
    color: var(--accent-ink);
    border-color: rgba(var(--accent-rgb), 0.32);
    background: var(--accent-soft);
  }
  .scope-tag.svc.c-sidecar {
    color: #8b5cf6;
    border-color: rgba(139, 92, 246, 0.28);
    background: rgba(139, 92, 246, 0.1);
  }
  :global([data-theme="light"]) .scope-tag.svc.c-sidecar {
    color: #7c3aed;
  }
  .scope-tag.svc.c-direct {
    color: var(--ok);
    border-color: rgba(52, 211, 153, 0.28);
    background: rgba(52, 211, 153, 0.08);
  }
  .scope-tag.svc.c-custom {
    color: var(--accent-ink);
    background: var(--accent-soft);
    border-color: rgba(var(--accent-rgb), 0.3);
  }
  .ru-empty {
    color: var(--text-faint) !important;
    font-family: var(--font) !important;
    font-size: 11px !important;
  }
  .ru-url {
    flex: 1;
    min-width: 0;
    overflow-x: auto;
    white-space: nowrap;
    scrollbar-width: none;
    font-size: 11.5px;
    color: var(--text-strong);
  }
  .ru-url::-webkit-scrollbar {
    display: none;
  }
  .ru-missing {
    flex-shrink: 0;
    border: 0;
    background: none;
    color: var(--danger);
    font-size: 11px;
    cursor: pointer;
    padding: 0;
  }
  .ru-copy {
    flex-shrink: 0;
    width: 22px;
    height: 22px;
    color: var(--text-dim);
  }
  .url-prefix {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    align-self: stretch;
    max-width: 46%;
    padding: 0 10px 0 11px;
    border: 0;
    border-right: 1px solid var(--border);
    background: rgba(var(--accent-rgb), 0.05);
    color: var(--text);
    cursor: pointer;
    flex-shrink: 0;
    text-align: left;
  }
  .url-prefix:hover {
    background: rgba(var(--accent-rgb), 0.1);
  }
  .url-prefix :global(svg) {
    color: var(--text-faint);
    flex-shrink: 0;
  }
  .url-prefix.missing .up-text {
    color: var(--danger);
  }
  .url-prefix.overridden {
    background: rgba(46, 196, 141, 0.09);
    box-shadow: inset 3px 0 0 var(--ok);
  }
  .url-prefix.overridden :global(svg) {
    color: var(--ok);
  }
  .up-text {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 12px;
  }
  .url-prefix + .url-wrap .url-input {
    border-top-left-radius: 0;
    border-bottom-left-radius: 0;
  }
  .dyn-menu {
    position: fixed;
    z-index: 96;
    width: min(404px, calc(100vw - 16px));
    max-height: min(470px, calc(100vh - 24px));
    display: flex;
    flex-direction: column;
    overflow: hidden;
    border: 1px solid var(--border-strong);
    border-radius: var(--r-lg);
    background: var(--popover-solid);
    color: var(--text);
    box-shadow: var(--shadow-pop);
    font-size: var(--text-xs);
  }
  .dyn-head {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: 6px;
    min-height: 42px;
    padding: 0 10px 0 14px;
    border-bottom: 1px solid var(--divider);
  }
  .dyn-title {
    flex: 1;
    min-width: 0;
    font-size: var(--text-sm);
    font-weight: var(--weight-semibold);
    color: var(--text-strong);
  }
  .dyn-back,
  .dyn-close {
    flex-shrink: 0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 24px;
    height: 24px;
    padding: 0;
    border: 0;
    border-radius: var(--r-sm);
    background: transparent;
    color: var(--text-faint);
    cursor: pointer;
  }
  .dyn-back {
    margin-left: -6px;
  }
  .dyn-back:hover,
  .dyn-close:hover {
    background: var(--hover);
    color: var(--text);
  }
  .dyn-close {
    margin-right: -2px;
  }
  .dyn-cats {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 8px;
  }
  .dyn-cat {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    padding: 10px;
    border: 0;
    border-radius: var(--r-md);
    background: transparent;
    color: var(--text);
    text-align: left;
    cursor: pointer;
    transition: background var(--dur-1) var(--ease);
  }
  .dyn-cat:hover {
    background: var(--hover);
  }
  .dyn-cat-ico {
    flex-shrink: 0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 36px;
    height: 36px;
    border-radius: 50%;
  }
  .dyn-cat-ico.ic-var {
    background: rgba(99, 132, 255, 0.16);
    color: #8ea6ff;
  }
  .dyn-cat-ico.ic-mock {
    background: rgba(236, 72, 153, 0.16);
    color: #f472b6;
  }
  .dyn-cat-ico.ic-fixed,
  .dyn-cat-ico.ic-expr {
    background: var(--surface-2);
    color: var(--text-dim);
  }
  :global([data-theme="light"]) .dyn-cat-ico.ic-var {
    background: rgba(79, 70, 229, 0.12);
    color: #4f46e5;
  }
  :global([data-theme="light"]) .dyn-cat-ico.ic-mock {
    background: rgba(219, 39, 119, 0.12);
    color: #be185d;
  }
  .dyn-cat-txt {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .dyn-cat-title {
    font-size: var(--text-sm);
    font-weight: var(--weight-semibold);
    color: var(--text-strong);
    line-height: 1.3;
  }
  .dyn-cat-sub {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 11.5px;
    color: var(--text-dim);
    line-height: 1.4;
  }
  .dyn-cat-arrow {
    flex-shrink: 0;
    display: inline-flex;
    color: var(--text-faint);
    transition: color var(--dur-1) var(--ease), transform var(--dur-1) var(--ease);
  }
  .dyn-cat:hover .dyn-cat-arrow {
    color: var(--text);
    transform: translateX(1px);
  }
  .dyn-scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 6px 6px 8px;
  }
  .dyn-group-title {
    padding: 7px 6px 4px;
    font-size: 10.5px;
    font-weight: var(--weight-semibold);
    color: var(--text-faint);
    letter-spacing: 0.02em;
  }
  .dyn-empty {
    padding: 10px 8px;
    font-size: 11.5px;
    color: var(--text-faint);
    line-height: 1.55;
  }
  .dyn-var {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    width: 100%;
    padding: 6px 8px;
    border: 0;
    border-radius: var(--r-sm);
    background: transparent;
    color: var(--text);
    text-align: left;
    cursor: pointer;
  }
  .dyn-var:hover {
    background: var(--accent-soft);
  }
  .dyn-var-key {
    flex-shrink: 0;
    font-size: 11.5px;
    color: var(--accent-ink);
  }
  .dyn-var-val {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    text-align: right;
    font-size: 10.5px;
    color: var(--text-faint);
  }
  .dyn-item {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    width: 100%;
    padding: 6px 8px;
    border: 0;
    border-radius: var(--r-sm);
    background: transparent;
    color: var(--text);
    text-align: left;
    cursor: pointer;
  }
  .dyn-item:hover {
    background: var(--accent-soft);
  }
  .dyn-item-label {
    flex-shrink: 0;
    font-size: var(--text-xs);
    font-weight: var(--weight-medium);
    color: var(--text-strong);
  }
  .dyn-item-token {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    text-align: right;
    font-size: 11px;
    color: var(--accent-ink);
  }
  .dyn-foot {
    flex-shrink: 0;
    padding: 7px 12px;
    border-top: 1px solid var(--divider);
    background: var(--panel-inset);
    font-size: 10.5px;
    color: var(--text-faint);
    line-height: 1.5;
  }
  .dyn-foot code {
    font-family: var(--mono);
    color: var(--accent-ink);
  }
  .dyn-form {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px 14px 14px;
  }
  .dyn-field-label {
    font-size: 11px;
    font-weight: var(--weight-semibold);
    color: var(--text-dim);
  }
  .dyn-input {
    width: 100%;
    min-height: 92px;
    padding: 8px 10px;
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    background: var(--panel-inset);
    color: var(--text-code);
    font-family: var(--mono);
    font-size: 12px;
    line-height: 1.55;
    resize: vertical;
    outline: none;
    box-sizing: border-box;
  }
  .dyn-input:focus {
    border-color: var(--accent);
    box-shadow: 0 0 0 2px rgba(var(--accent-rgb), 0.16);
  }
  .dyn-input::placeholder {
    color: var(--text-faint);
  }
  .dyn-form-actions {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
  }
  .dyn-form-hint {
    font-size: 11px;
    color: var(--text-faint);
    line-height: 1.45;
  }
</style>

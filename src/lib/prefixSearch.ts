import type { Environment, EnvStack, KV } from "./types";

/** 一条可搜索的前置 URL 候选（来自环境 × 网关/直连服务/边车/自定义入口等组合） */
export interface PrefixCandidate {
  id: string;
  baseUrl: string;
  envId: string;
  envName: string;
  host: string;
  scheme: string;
  port: string;
  channelId: string;
  channelLabel: string;
  serviceLabel: string;
  /** 服务关键词（如 order / 订单） */
  keywordsText: string;
  /** 限定 IP 说明（若规则设置了 ipFilter） */
  ipFilterText: string;
  /** 小写聚合搜索文本 */
  searchText: string;
}

export interface PrefixMatchItem {
  candidate: PrefixCandidate;
  score: number;
}

function expandWithMap(text: string, map: Map<string, string>): string {
  let cur = text;
  for (let pass = 0; pass < 10; pass++) {
    const next = cur.replace(/\{\{\s*([^{}\s]+)\s*\}\}/g, (m, k: string) => (map.has(k) ? map.get(k)! : m));
    if (next === cur) return next;
    cur = next;
  }
  return cur;
}

export function hostAndSchemeOf(rawUrl: string): { host: string; scheme: string } | null {
  const s = rawUrl.trim();
  if (!s || s.includes("{{")) return null;
  const schemeMatch = /^(https?):\/\//i.exec(s);
  const scheme = schemeMatch ? schemeMatch[1].toLowerCase() : "http";
  const tryParse = (u: string) => {
    try {
      return new URL(u);
    } catch {
      return null;
    }
  };
  const parsed = tryParse(s) ?? tryParse(`${scheme}://${s}`);
  if (!parsed || !parsed.hostname) return null;
  return { host: parsed.hostname.toLowerCase(), scheme };
}

function withScheme(addr: string, scheme: string): string {
  const s = addr.trim();
  if (/^https?:\/\//i.test(s)) return s.replace(/\/+$/, "");
  return `${scheme}://${s}`.replace(/\/+$/, "");
}

function portOfUrl(u: string, scheme: string): string {
  try {
    const p = new URL(u).port;
    if (p) return p;
  } catch {
    /* ignore */
  }
  return scheme === "https" ? "443" : "80";
}

function splitKeywords(s: string): string[] {
  return s
    .split(/[,，、;；\s]+/)
    .map((x) => x.trim())
    .filter(Boolean);
}

function sidecarUrlFor(stack: EnvStack, host: string, scheme: string, expand: (t: string) => string): string {
  const rawAddr = (stack.sidecarAddr || "").trim() || ((stack as unknown as { sidecarUrl?: string }).sidecarUrl || "");
  let sa = expand(rawAddr).trim();
  sa = sa.replace(/\{\{host\}\}/g, host).replace(/\{\{envHost\}\}/g, host);
  if (!sa) return "";
  if (/^\d+$/.test(sa) && host) return `${scheme}://${host}:${sa}`;
  if (sa.startsWith("/") && host) return `${scheme}://${host}${sa}`;
  return withScheme(sa, scheme);
}

/** 根据当前项目的所有基础环境与组合路由/端口规则，生成所有可用前置 URL 候选。 */
export function buildPrefixCandidates(opts: {
  envs: Environment[];
  stack: EnvStack;
  globalVars?: KV[];
}): PrefixCandidate[] {
  const { envs, stack } = opts;
  const out: PrefixCandidate[] = [];
  const hostKey = (stack.hostVarKey || "host").trim() || "host";
  const baseEnvs = envs.filter((e) => e.kind !== "overlay");

  baseEnvs.forEach((env, envIdx) => {
    const varMap = new Map<string, string>();
    for (const v of opts.globalVars ?? []) {
      if (v.enabled !== false && v.key.trim()) varMap.set(v.key.trim(), v.value);
    }
    for (const v of env.variables ?? []) {
      if (v.enabled !== false && v.key.trim()) varMap.set(v.key.trim(), v.value);
    }
    const expand = (t: string) => expandWithMap(t, varMap).trim();
    const baseRaw = expand(varMap.get("baseUrl") || "");
    const hostInfo = hostAndSchemeOf(varMap.get(hostKey) || "") || hostAndSchemeOf(baseRaw);
    const scheme = hostInfo?.scheme || "http";
    const host = hostInfo?.host || "";
    const push = (
      item: Omit<PrefixCandidate, "id" | "envId" | "envName" | "host" | "scheme" | "port" | "searchText" | "ipFilterText"> & {
        portOverride?: string;
        ipFilterText?: string;
      },
    ) => {
      const b = item.baseUrl.trim().replace(/\/+$/, "");
      if (!b || b.includes("{{")) return;
      const port = item.portOverride || portOfUrl(b, scheme);
      const hs = hostAndSchemeOf(b);
      const cleanHost = hs?.host || host;
      const keywordsArr = splitKeywords(item.keywordsText);
      const searchText = [
        env.name,
        cleanHost,
        scheme,
        b,
        `${cleanHost}:${port}`,
        `:${port}`,
        port,
        item.channelLabel,
        item.serviceLabel,
        item.keywordsText,
        keywordsArr.join(" "),
        item.ipFilterText ? `ip ${item.ipFilterText}` : "",
      ]
        .join(" ")
        .toLowerCase();
      out.push({
        id: `${env.id}|${item.channelId}|${item.serviceLabel}|${b}|${out.length}`,
        baseUrl: b,
        envId: env.id,
        envName: env.name || env.id,
        host: cleanHost,
        scheme,
        port,
        channelId: item.channelId,
        channelLabel: item.channelLabel,
        serviceLabel: item.serviceLabel,
        keywordsText: item.keywordsText,
        ipFilterText: item.ipFilterText ?? "",
        searchText,
      });
    };

    // 1. 环境默认地址
    if (baseRaw && !baseRaw.includes("{{")) {
      push({
        baseUrl: baseRaw,
        channelId: "",
        channelLabel: "环境默认",
        serviceLabel: `${env.name} 默认地址`,
        keywordsText: "默认 环境 default baseurl",
      });
    }

    // 2. 网关
    const gwPort = (stack.gatewayPort || "").trim();
    const gwUrl = gwPort && host ? `${scheme}://${host}:${gwPort}` : expand(varMap.get("gatewayUrl") || "");
    if (gwUrl) {
      push({
        baseUrl: gwUrl,
        channelId: "gateway",
        channelLabel: "走网关",
        serviceLabel: "网关 Gateway",
        keywordsText: `gateway gw 网关 入口 ${gwPort ? "网关端口" : ""}`,
      });
    }

    // 3. 业务服务直连规则（含中文名、多个英文/中文关键词、限定 IP）
    for (const r of stack.servicePorts ?? []) {
      const rp = (r.port || "").trim();
      if (!rp || !host) continue;
      const ipf = (r.ipFilter || "").trim();
      if (ipf && !host.toLowerCase().includes(ipf.toLowerCase()) && !baseRaw.toLowerCase().includes(ipf.toLowerCase())) continue;
      const kwArr = splitKeywords(r.matchText || "");
      const label = (r.label || "").trim() || kwArr[0] || `端口 ${rp}`;
      const uniqueKws = Array.from(new Set([...kwArr, ...splitKeywords(r.label || "")]));
      push({
        baseUrl: `${scheme}://${host}:${rp}`,
        channelId: "direct",
        channelLabel: "直连服务",
        serviceLabel: label,
        keywordsText: `${uniqueKws.join(" ")} 直连 服务 direct service`.trim(),
        ipFilterText: ipf,
        portOverride: rp,
      });
    }

    // 4. 直连兜底端口
    const defPort = (stack.defaultDirectPort || "").trim();
    if (defPort && host) {
      push({
        baseUrl: `${scheme}://${host}:${defPort}`,
        channelId: "direct",
        channelLabel: "直连兜底",
        serviceLabel: "其他未匹配服务（兜底直连）",
        keywordsText: `兜底 默认端口 直连 default fallback ${defPort}`,
        portOverride: defPort,
      });
    }

    // 5. 边车
    const sideUrl = sidecarUrlFor(stack, host, scheme, expand);
    if (sideUrl) {
      push({
        baseUrl: sideUrl,
        channelId: "sidecar",
        channelLabel: "走边车 Sidecar",
        serviceLabel: "边车 Sidecar",
        keywordsText: "sidecar 边车 代理 proxy",
      });
    }

    // 6. 自定义路由
    for (const cr of stack.customRoutes ?? []) {
      const val = expand(cr.value || "");
      if (!val || val.includes("{{")) continue;
      const label = cr.label?.trim() || cr.varKey?.trim() || "自定义入口";
      push({
        baseUrl: val,
        channelId: cr.id,
        channelLabel: `自定义·${label}`,
        serviceLabel: label,
        keywordsText: `${label} 自定义 custom ${cr.varKey || ""}`,
      });
    }
    void envIdx;
  });

  return out;
}

export function tokenizePrefixQuery(query: string): string[] {
  return query
    .trim()
    .toLowerCase()
    .split(/[\s,，、;；]+/)
    .map((t) => t.trim())
    .filter(Boolean);
}

function subsequenceMatch(needle: string, hay: string): boolean {
  let i = 0;
  for (const ch of hay) {
    if (ch === needle[i]) i++;
    if (i >= needle.length) return true;
  }
  return needle.length === 0;
}

function matchesToken(c: PrefixCandidate, token: string): boolean {
  const t = token.startsWith(":") && /^\d+$/.test(token.slice(1)) ? token.slice(1) : token.toLowerCase();
  if (/^\d+$/.test(t)) {
    if (c.port === t) return true;
    const re = new RegExp(`(^|[^0-9])${t}([^0-9]|$)`);
    return re.test(c.searchText);
  }
  if (c.searchText.includes(t)) return true;
  // 中文服务名模糊兜底：如「库存B」可匹配「库存服务B」（按字符顺序出现即可）
  if (/[一-龥]/.test(t) && t.length >= 2) {
    return subsequenceMatch(t, c.serviceLabel.toLowerCase());
  }
  return false;
}

/** 空格 / 逗号分隔的多个关键词之间为 AND（同时满足）。返回按相关度排序的匹配结果。 */
export function searchPrefixCandidates(
  list: PrefixCandidate[],
  query: string,
  activeEnvId?: string,
): PrefixMatchItem[] {
  const tokens = tokenizePrefixQuery(query);
  const chOrder = (ch: string) => (ch === "" ? 0 : ch === "gateway" ? 1 : ch === "direct" ? 2 : ch === "sidecar" ? 3 : 4);
  const result: PrefixMatchItem[] = [];
  for (const c of list) {
    if (!tokens.every((t) => matchesToken(c, t))) continue;
    let score = 0;
    if (tokens.length === 0) {
      if (c.envId === activeEnvId) score += 120;
      if (c.channelId === "") score += 25;
      else if (c.channelId === "gateway") score += 20;
      else if (c.channelId === "direct") score += 15;
      score += 10;
    } else {
      for (const raw of tokens) {
        const t = raw.replace(/^:/, "");
        if (c.envName.toLowerCase() === t) score += 50;
        else if (c.envName.toLowerCase().includes(t)) score += 25;
        if (c.host === t) score += 40;
        if (c.port === t) score += 35;
        const kws = splitKeywords(c.keywordsText.toLowerCase());
        if (kws.some((k) => k === t)) score += 28;
        if (c.serviceLabel.toLowerCase().includes(t)) score += 20;
        score += 10;
      }
      if (c.envId === activeEnvId) score += 6;
    }
    result.push({ candidate: c, score });
  }
  result.sort((a, b) => {
    if (b.score !== a.score) return b.score - a.score;
    const co = chOrder(a.candidate.channelId) - chOrder(b.candidate.channelId);
    if (co !== 0) return co;
    return a.candidate.port.localeCompare(b.candidate.port, undefined, { numeric: true });
  });
  return result;
}

/** 点击快捷关键词胶囊时切换它在搜索串中的存在（保留空格分隔）。 */
export function toggleKeywordInQuery(query: string, kw: string): string {
  const target = kw.trim();
  if (!target) return query;
  const parts = query
    .split(/[,，、;；\s]+/)
    .map((s) => s.trim())
    .filter(Boolean);
  const lower = target.toLowerCase();
  const exists = parts.some((p) => p.toLowerCase() === lower);
  const next = exists ? parts.filter((p) => p.toLowerCase() !== lower) : [...parts, target];
  return next.join(" ");
}

/** 当前请求 URL 去掉前置地址后的路径与 Query（用于在弹窗里预览「前置 URL + 接口路径」完整效果）。 */
export function requestPathSuffix(rawDraftUrl: string): string {
  let s = (rawDraftUrl || "").trim();
  if (!s) return "";
  s = s.replace(/^\{\{baseUrl\}\}/i, "");
  if (/^https?:\/\//i.test(s)) {
    try {
      const u = new URL(s);
      return `${u.pathname}${u.search}` || "";
    } catch {
      return "";
    }
  }
  if (s.startsWith("/") && !s.startsWith("//")) return s;
  return "";
}

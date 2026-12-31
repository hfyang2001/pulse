// 「IP 跟环境走、端口跟通道/服务走」组合路由纯函数（与 Rust vars::compose_channel_base_url 一一对应，Node 可直接单测）

export interface ServicePortRuleVM {
  matchText: string;
  port: string;
  label?: string;
  ipFilter?: string;
}

export interface ChannelStackLike {
  routeId: string;
  hostCompose?: boolean;
  hostVarKey?: string;
  gatewayPort?: string;
  defaultDirectPort?: string;
  servicePorts?: ServicePortRuleVM[];
  sidecarAddr?: string;
}

export function isChannelComposeActive(stack: ChannelStackLike): boolean {
  return !!stack.hostCompose && (stack.routeId === "gateway" || stack.routeId === "direct" || stack.routeId === "sidecar");
}

/** 从 host 变量值或 baseUrl 提取干净主机名与协议 */
export function extractHostAndScheme(hostVal: string, baseUrl: string): { host: string; scheme: string } | null {
  const h = (hostVal || "").trim();
  const schemeOfBase = (): string => {
    const m = /^([a-zA-Z][\w+.-]*):\/\//.exec((baseUrl || "").trim());
    return m ? m[1].toLowerCase() : "http";
  };
  if (h) {
    if (h.includes("://")) {
      try {
        const u = new URL(h);
        if (u.hostname) return { host: u.hostname, scheme: u.protocol.replace(":", "") };
      } catch {
        /* fall through */
      }
    }
    const noScheme = h.split("://").pop() || h;
    const authority = (noScheme.split("/")[0] || "").trim();
    const host = authority.startsWith("[")
      ? (authority.split("]")[0] || "").replace(/^\[/, "")
      : (authority.split(":")[0] || "").trim();
    if (host) return { host, scheme: schemeOfBase() };
  }
  const b = (baseUrl || "").trim();
  if (!b) return null;
  const withScheme = b.includes("://") ? b : `http://${b}`;
  try {
    const u = new URL(withScheme);
    if (u.hostname) return { host: u.hostname, scheme: u.protocol.replace(":", "") };
  } catch {
    /* fallback manual */
  }
  const noScheme = b.split("://").pop() || b;
  const authority = (noScheme.split("/")[0] || "").trim();
  const host = authority.startsWith("[") ? (authority.split("]")[0] || "").replace(/^\[/, "") : (authority.split(":")[0] || "").trim();
  return host ? { host, scheme: b.startsWith("https") ? "https" : "http" } : null;
}

/** 提取完整 URL 中的显式端口（默认 80/443 与相对路径忽略） */
export function explicitPortOf(rawUrl: string): string | null {
  const s = (rawUrl || "").trim();
  if (!s.includes("://") || s.includes("{{")) return null;
  try {
    const u = new URL(s);
    return u.port ? u.port : null;
  } catch {
    const m = /^[a-zA-Z][\w+.-]*:\/\/[^/:]+:(\d+)/.exec(s);
    if (m && m[1] !== "80" && m[1] !== "443") return m[1];
    return null;
  }
}

function ruleScore(
  r: ServicePortRuleVM,
  host: string,
  rawUrl: string,
  searchTextLower: string,
  urlPort: string | null,
): { score: number } | null {
  const port = (r.port || "").trim();
  if (!port) return null;
  const ipFilter = (r.ipFilter || "").trim().toLowerCase();
  const ipOk =
    !ipFilter || host.toLowerCase().includes(ipFilter) || rawUrl.toLowerCase().includes(ipFilter);
  if (ipFilter && !ipOk) return null;
  const portEq = urlPort !== null && urlPort === port;

  const splitKws = (s: string) =>
    (s || "")
      .split(/[,，、;；\s]+/)
      .map((x) => x.trim())
      .filter(Boolean);
  const bestLenOf = (kws: string[]) => {
    let len = 0;
    for (const k of kws) if (searchTextLower.includes(k.toLowerCase())) len = Math.max(len, Array.from(k).length);
    return len;
  };
  const bestKwLen = bestLenOf(splitKws(r.matchText));
  if (bestKwLen > 0) {
    let score = 20000 + bestKwLen;
    if (ipFilter) score += 5000;
    if (portEq) score += 2000;
    return { score };
  }
  // 显式关键词未命中时，服务名称本身也作为兜底关键词参与匹配
  const bestLblLen = bestLenOf(splitKws(r.label || ""));
  if (bestLblLen > 0) {
    let score = 15000 + bestLblLen;
    if (ipFilter) score += 5000;
    if (portEq) score += 2000;
    return { score };
  }
  if (portEq) {
    return { score: (ipFilter ? 11000 : 10000) + port.length };
  }
  return null;
}

/** 多关键词（OR）+ 限定 IP（AND）+ URL 原端口识别：优先级为 关键词(+IP) > URL 原端口，条件更精确者胜 */
export function findMatchingPortRule(
  rules: ServicePortRuleVM[] | undefined,
  rawUrl: string,
  host = "",
  extraCtx = "",
): ServicePortRuleVM | null {
  const searchLower = `${rawUrl} ${extraCtx}`.toLowerCase();
  const urlPort = explicitPortOf(rawUrl);
  let best: { rule: ServicePortRuleVM; score: number } | null = null;
  for (const r of rules ?? []) {
    const sc = ruleScore(r, host, rawUrl, searchLower, urlPort);
    // 同分时后添加的规则优先（与后端 pick_service_rule 一致）
    if (sc && (!best || sc.score >= best.score)) best = { rule: r, score: sc.score };
  }
  return best ? best.rule : null;
}

function withScheme(addr: string, scheme: string): string {
  const a = addr.trim().replace(/\/+$/, "");
  return a.includes("://") ? a : `${scheme}://${a}`;
}

/** 计算指定通道与请求路径下的 baseUrl（routeIdOverride 用于预览非当前选中的其他通道） */
export function computeChannelBaseUrl(
  stack: ChannelStackLike,
  getVar: (key: string) => string | undefined,
  rawUrl: string,
  routeIdOverride?: string,
  extraCtx = "",
): string | null {
  if (!stack.hostCompose) return null;
  const routeId = routeIdOverride ?? stack.routeId;
  if (routeId !== "gateway" && routeId !== "direct" && routeId !== "sidecar") return null;
  const hostKey = (stack.hostVarKey || "").trim() || "host";
  const hv = getVar(hostKey) ?? "";
  const base = getVar("baseUrl") ?? "";
  const hs = extractHostAndScheme(hv, base);
  if (!hs) return null;
  const { host, scheme } = hs;
  switch (routeId) {
    case "gateway": {
      const gp = (stack.gatewayPort || "").trim();
      if (gp) return `${scheme}://${host}:${gp}`;
      const gw = (getVar("gatewayUrl") || "").trim().replace(/\/+$/, "");
      return gw || `${scheme}://${host}`;
    }
    case "direct": {
      const hit = findMatchingPortRule(stack.servicePorts, rawUrl, host, extraCtx);
      const port = (hit ? hit.port : stack.defaultDirectPort || "").trim();
      if (port) return `${scheme}://${host}:${port}`;
      const dir = (getVar("directUrl") || "").trim().replace(/\/+$/, "");
      return dir || `${scheme}://${host}`;
    }
    case "sidecar": {
      const sa = (stack.sidecarAddr || "").trim().replaceAll("{{host}}", host).replaceAll("{{envHost}}", host);
      if (sa) {
        if (/^\d+$/.test(sa)) return `${scheme}://${host}:${sa}`;
        return withScheme(sa, scheme);
      }
      const sc = (getVar("sidecarUrl") || "").trim().replace(/\/+$/, "");
      return sc || `${scheme}://${host}`;
    }
    default:
      return null;
  }
}

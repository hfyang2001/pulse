export interface PathParamHit {
  name: string;
  start: number;
  end: number;
  raw: string;
}

/** Index of the "?" / "#" boundary: path placeholders are only recognized before it. */
function pathEnd(url: string): number {
  let end = url.length;
  const q = url.indexOf("?");
  if (q >= 0) end = q;
  const h = url.indexOf("#");
  if (h >= 0 && h < end) end = h;
  return end;
}

export function pathPart(url: string): string {
  return url.slice(0, pathEnd(url));
}

/**
 * Find path parameter placeholders in a URL: `{name}` and `:name` (after a "/").
 * `{{envVar}}` template variables are skipped — they are resolved later in Rust.
 */
export function findPathParams(url: string): PathParamHit[] {
  const end = pathEnd(url);
  const head = url.slice(0, end);
  const re = /\{\{([^{}]*)\}\}|\{([^{}\/\s]+)\}|(?<=\/):([A-Za-z_][A-Za-z0-9_]*)/g;
  const out: PathParamHit[] = [];
  let m: RegExpExecArray | null;
  while ((m = re.exec(head))) {
    if (m[1] !== undefined) continue;
    const name = (m[2] ?? m[3] ?? "").trim();
    if (!name) continue;
    out.push({ name, start: m.index, end: m.index + m[0].length, raw: m[0] });
  }
  return out;
}

/** Unique placeholder names, in URL order. */
export function pathParamNames(url: string): string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  for (const hit of findPathParams(url)) {
    if (seen.has(hit.name)) continue;
    seen.add(hit.name);
    out.push(hit.name);
  }
  return out;
}

/** Replace placeholders with URL-encoded values; empty values keep the placeholder text. */
export function substitutePathParams(template: string, values: Record<string, string>): string {
  const hits = findPathParams(template);
  if (hits.length === 0) return template;
  let out = "";
  let cursor = 0;
  for (const hit of hits) {
    out += template.slice(cursor, hit.start);
    const v = values[hit.name] ?? "";
    out += v ? encodeURIComponent(v) : hit.raw;
    cursor = hit.end;
  }
  out += template.slice(cursor);
  return out;
}

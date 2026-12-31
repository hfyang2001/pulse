/** MyBatis 日志解析：Preparing SQL + Parameters 参数回填，生成可直接执行的 SQL 与参数明细。 */

export interface MyBatisParam {
  raw: string;
  value: string;
  type: string;
}

export interface MyBatisSqlEntry {
  id: string;
  statement: string;
  sql: string;
  paramsText: string;
  params: MyBatisParam[];
  executableSql: string;
  result: string;
  line: number;
}

export interface MyBatisParseResult {
  entries: MyBatisSqlEntry[];
  sqlCount: number;
  withParamsCount: number;
  withResultCount: number;
}

/** 按 MyBatis `value(Type)` 规则切分参数列表：处理引号内逗号、括号内逗号、空字符串参数 `(String)` 与 `(null)`。 */
/**
 * 按 MyBatis 日志参数格式 `value(Type), value(Type)` 切分参数。
 * MyBatis 输出的值是 Java toString() 原文（不包裹引号），因此以「后面紧跟逗号或结尾的类型括号 (Type)」作为参数锚点切分，
 * 能正确处理撇号 O'Reilly、值内逗号 `a,b(String)`、括号 `李四(测试)(String)`、空串 `(String)` 与 `(null)`。
 */
export function splitMyBatisParams(text: string): string[] {
  const t = text.trim();
  if (!t) return [];
  const typeRe = /\((null|[A-Za-z_$][\w.$\[\]<>]*)\)(?=\s*(?:,|$))/g;
  const anchors: Array<{ start: number; end: number; type: string }> = [];
  let m: RegExpExecArray | null;
  while ((m = typeRe.exec(t)) !== null) {
    const st = m.index;
    if (anchors.length > 0 && st < anchors[anchors.length - 1].end) continue;
    anchors.push({ start: st, end: st + m[0].length, type: m[1] });
  }

  if (anchors.length === 0) {
    return t.split(",").map((s) => s.trim()).filter(Boolean);
  }

  const parts: string[] = [];
  let segStart = 0;
  for (let i = 0; i < anchors.length; i++) {
    const a = anchors[i];
    const raw = t.slice(segStart, a.end).trim();
    if (raw) parts.push(raw);
    // 从当前参数尾部推进到下一个参数起点（跳过 ", "）
    const after = t.slice(a.end);
    const sep = after.match(/^\s*,\s*/);
    segStart = sep ? a.end + sep[0].length : a.end;
  }
  // 若末尾存在没有类型括号的残余值（极少见），追加为独立参数
  if (segStart < t.length && t.slice(segStart).trim()) {
    parts.push(t.slice(segStart).trim());
  }
  return parts;
}

export function parseParamToken(token: string): MyBatisParam {
  const t = token.trim();
  if (t === "(null)" || t === "null" || t.toLowerCase() === "null") {
    return { raw: t, value: "null", type: "null" };
  }
  // 纯空串参数：`(String)`
  if (/^\([\w.$[\]<>]+\)$/.test(t)) {
    return { raw: t, value: "", type: t.slice(1, -1) };
  }
  const m = t.match(/^(.*)\(([\w.$[\]<>]+)\)$/s);
  if (m) {
    return { raw: t, value: m[1], type: m[2] };
  }
  const inferred = /^-?\d+$/.test(t) ? "Integer" : /^-?\d+\.\d+$/.test(t) ? "BigDecimal" : /^true|false$/i.test(t) ? "Boolean" : "String";
  return { raw: t, value: t.replace(/^'(.*)'$/s, "$1"), type: inferred };
}

export function formatParamAsSql(p: MyBatisParam): string {
  const type = p.type.toLowerCase();
  const val = p.value.trim();
  if (type === "null" || (val === "null" && type !== "string")) return "NULL";
  if (/^(int|integer|long|short|byte|double|float|bigdecimal|biginteger|number)/i.test(p.type)) {
    return val === "" ? "NULL" : val.replace(/^\+/, "");
  }
  if (type === "boolean" || type === "bool") {
    return val.toLowerCase() === "true" || val === "1" ? "true" : "false";
  }
  let s = p.value;
  if (s.startsWith("'") && s.endsWith("'") && s.length >= 2) s = s.slice(1, -1);
  return `'${s.replace(/'/g, "''")}'`;
}

/** 替换 SQL 中的 ? 占位符（跳过字符串字面量里的 ?）。 */
export function fillSqlPlaceholders(sql: string, params: MyBatisParam[]): string {
  let out = "";
  let inSingle = false;
  let inDouble = false;
  let pIdx = 0;
  for (let i = 0; i < sql.length; i++) {
    const ch = sql[i];
    if (ch === "'" && !inDouble) {
      inSingle = !inSingle;
      out += ch;
      continue;
    }
    if (ch === '"' && !inSingle) {
      inDouble = !inDouble;
      out += ch;
      continue;
    }
    if (ch === "?" && !inSingle && !inDouble) {
      const p = params[pIdx++];
      out += p ? formatParamAsSql(p) : "?";
      continue;
    }
    out += ch;
  }
  return out.replace(/\s+/g, (m) => (inSingle || inDouble ? m : " ")).replace(/\s+$/gm, "");
}

const SQL_KEYWORDS: string[] = [
  "SELECT DISTINCT", "SELECT", "INSERT INTO", "INSERT", "UPDATE", "DELETE FROM", "DELETE",
  "FROM", "LEFT OUTER JOIN", "RIGHT OUTER JOIN", "INNER JOIN", "LEFT JOIN", "RIGHT JOIN", "CROSS JOIN", "JOIN",
  "WHERE", "GROUP BY", "HAVING", "ORDER BY", "LIMIT", "OFFSET", "UNION ALL", "UNION", "VALUES", "SET",
];

export function formatSqlText(sql: string): string {
  // 单引号字符串内不换行
  const parts: string[] = [];
  let cur = "";
  let inS = false;
  for (let i = 0; i < sql.length; i++) {
    const ch = sql[i];
    if (ch === "'") {
      if (inS && sql[i + 1] === "'") { cur += "''"; i++; continue; }
      inS = !inS;
    }
    if (/\s/.test(ch) && !inS) {
      if (cur && !cur.endsWith(" ")) cur += " ";
      continue;
    }
    cur += ch;
  }
  if (cur.trim()) parts.push(cur.trim());
  const flat = parts.join(" ");
  const segs = flat.split(/('(?:[^']|'')*')/g);
  for (let i = 0; i < segs.length; i++) {
    if (i % 2 === 1) continue;
    let s = segs[i];
    for (const kw of SQL_KEYWORDS) {
      const re = new RegExp(`\\s+(${kw.replace(/ /g, "\\s+")})(\\s+|$)`, "gi");
      s = s.replace(re, (_m, _k, tail) => `\n${kw.toUpperCase()}${tail === " " ? " " : " "}`);
    }
    s = s.replace(/\s+\b(AND|OR)\b\s+/gi, (m, k) => `\n  ${String(k).toUpperCase()} `);
    segs[i] = s;
  }
  return segs.join("").replace(/^\n+/, "").replace(/[ \t]+\n/g, "\n").trim();
}

function cleanStatementFromPrefix(line: string, markerIndex: number): string {
  const prefix = line.slice(0, markerIndex);
  // 形如 `2026-12-29 10:00:00.123 [thread] DEBUG com.foo.UserMapper.selectList - ==>`
  const m = prefix.match(/([\w$]+\.[\w$.]+)\s*-\s*$/);
  return m ? m[1] : "";
}

export function parseMyBatisLogs(text: string): MyBatisParseResult {
  const lines = text.split(/\r?\n/);
  const entries: MyBatisSqlEntry[] = [];
  let cur: {
    statement: string;
    sqlLines: string[];
    paramsText: string | null;
    result: string;
    line: number;
    hasParams: boolean;
  } | null = null;

  const flush = () => {
    if (!cur) return;
    const sql = cur.sqlLines.join(" ").replace(/\s+/g, " ").trim();
    if (sql) {
      const paramsText = (cur.paramsText ?? "").trim();
      const params = paramsText ? splitMyBatisParams(paramsText).map(parseParamToken) : [];
      entries.push({
        id: `sql-${entries.length + 1}`,
        statement: cur.statement,
        sql,
        paramsText,
        params,
        executableSql: fillSqlPlaceholders(sql, params),
        result: cur.result,
        line: cur.line,
      });
    }
    cur = null;
  };

  const looksNewLogLine = (l: string) => /^\d{4}-\d{2}-\d{2}[ T]\d{2}:\d{2}:\d{2}/.test(l.trim());

  for (let i = 0; i < lines.length; i++) {
    const line = lines[i];
    const prep = line.match(/==>\s*Preparing:\s*(.*)$/);
    if (prep) {
      flush();
      cur = {
        statement: cleanStatementFromPrefix(line, prep.index ?? 0),
        sqlLines: [prep[1]],
        paramsText: null,
        result: "",
        line: i + 1,
        hasParams: false,
      };
      continue;
    }
    const paramLine = line.match(/==>\s*Parameters:\s*(.*)$/);
    if (paramLine && cur) {
      cur.paramsText = paramLine[1];
      cur.hasParams = true;
      continue;
    }
    const resultLine = line.match(/<==\s+(?:Total|Updates)\s*:\s*(\d+)/);
    if (resultLine) {
      if (cur) {
        cur.result = line.trim().slice(line.indexOf("<==")).replace(/\s+/g, " ");
      }
      continue;
    }
    if (!cur) continue;

    // 续行处理：Preparing 多行 SQL 在 Parameters 之前持续累积
    if (cur.paramsText === null) {
      if (!looksNewLogLine(line) && line.trim() !== "" && !/^==>/.test(line.trim())) {
        cur.sqlLines.push(line.trim());
      } else if (looksNewLogLine(line) && /==>\s*Preparing/.test(line)) {
        // handled by prep branch above
      } else if (!looksNewLogLine(line) && line.trim() !== "") {
        // 带其他 logger 前缀的 SQL 续行（少见）：忽略纯分隔线 ----
        if (!/^-+$/.test(line.trim())) cur.sqlLines.push(line.trim());
      }
      continue;
    }

    // Parameters 后续行：若不像新日志行/结果行，视为多行参数值（如长文本或 SQL 片段）拼入参数文本
    if (
      line.trim() !== "" &&
      !looksNewLogLine(line) &&
      !/^(<==|==>)/.test(line.trim()) &&
      !/^-+$/.test(line.trim())
    ) {
      cur.paramsText = cur.paramsText + "\n" + line.trim();
    }
  }
  flush();

  return {
    entries,
    sqlCount: entries.length,
    withParamsCount: entries.filter((e) => e.params.length > 0).length,
    withResultCount: entries.filter((e) => e.result !== "").length,
  };
}

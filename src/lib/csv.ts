/**
 * 轻量 CSV 工具（RFC 4180 基本实现，纯函数、无依赖、不操作 DOM）。
 * 用于测试数据集的导入 / 导出。
 */

/** 解析 CSV 文本为二维数组。逗号分隔、双引号包裹、引号内逗号/换行、`""` 转义；忽略 UTF-8 BOM 与末尾空行。 */
export function parseCsv(text: string): string[][] {
  let src = text ?? "";
  if (src.charCodeAt(0) === 0xfeff) src = src.slice(1);

  const rows: string[][] = [];
  let row: string[] = [];
  let field = "";
  let inQuotes = false;
  let quotedField = false;
  let i = 0;
  const n = src.length;

  while (i < n) {
    const ch = src[i];

    if (inQuotes) {
      if (ch === '"') {
        if (src[i + 1] === '"') {
          field += '"';
          i += 2;
        } else {
          inQuotes = false;
          i += 1;
        }
      } else if (ch === "\r") {
        // 引号内的 CRLF / CR 统一为 LF，便于在单行输入框中编辑
        field += "\n";
        i += src[i + 1] === "\n" ? 2 : 1;
      } else {
        field += ch;
        i += 1;
      }
      continue;
    }

    if (ch === '"' && field === "" && !quotedField) {
      inQuotes = true;
      quotedField = true;
      i += 1;
      continue;
    }

    if (ch === ",") {
      row.push(field);
      field = "";
      quotedField = false;
      i += 1;
      continue;
    }

    if (ch === "\r" || ch === "\n") {
      i += ch === "\r" && src[i + 1] === "\n" ? 2 : 1;
      // 完全空白的物理行：跳过（也不产生空行）
      if (row.length === 0 && field === "" && !quotedField) continue;
      row.push(field);
      rows.push(row);
      row = [];
      field = "";
      quotedField = false;
      continue;
    }

    field += ch;
    i += 1;
  }

  // 收尾：最后一行没有换行符也要提交
  if (row.length > 0 || field !== "" || quotedField) {
    row.push(field);
    rows.push(row);
  }

  // 忽略末尾空行（所有单元格均为空字符串）
  while (rows.length > 0) {
    const last = rows[rows.length - 1];
    let allEmpty = true;
    for (const cell of last) {
      if (cell !== "") {
        allEmpty = false;
        break;
      }
    }
    if (!allEmpty) break;
    rows.pop();
  }

  return rows;
}

function needsQuote(value: string): boolean {
  if (value === "") return false;
  if (/[",\r\n]/.test(value)) return true;
  if (/^\s|\s$/.test(value)) return true;
  return false;
}

function escapeCell(value: string): string {
  const s = value ?? "";
  if (!needsQuote(s)) return s;
  return '"' + s.replace(/"/g, '""') + '"';
}

/** 按列输出 CSV，必要时加引号（含逗号、引号、换行、首尾空白），行尾 \n。 */
export function toCsv(columns: string[], rows: string[][]): string {
  if (columns.length === 0) return "";
  const lines: string[] = [columns.map(escapeCell).join(",")];
  for (const row of rows) {
    const cells: string[] = [];
    for (let i = 0; i < columns.length; i++) cells.push(escapeCell(row[i] ?? ""));
    lines.push(cells.join(","));
  }
  return lines.join("\n") + "\n";
}

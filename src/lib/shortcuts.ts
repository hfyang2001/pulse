/**
 * 全局快捷键：定义、规范化、事件匹配与本地持久化。
 * 组合统一格式：`Ctrl+Shift+Tab`（修饰键顺序 Ctrl → Alt → Shift → Meta，键名规范化）。
 */
export type ShortcutActionId =
  | "palette"
  | "send"
  | "save"
  | "cycleTab"
  | "cycleTabPrev"
  | "newQuick"
  | "closeTab"
  | "openSettings"
  | "openRealtime";

export interface ShortcutDef {
  id: ShortcutActionId;
  label: string;
  hint: string;
  defaultKey: string;
}

export const SHORTCUT_DEFS: ShortcutDef[] = [
  { id: "palette", label: "打开 / 关闭命令面板", hint: "全局搜索接口与执行快捷动作", defaultKey: "Ctrl+K" },
  { id: "send", label: "发送当前请求", hint: "等同点击发送按钮", defaultKey: "Ctrl+Enter" },
  { id: "save", label: "保存当前接口 / 用例", hint: "保存当前标签草稿；用例标签直接保存用例", defaultKey: "Ctrl+S" },
  { id: "cycleTab", label: "切换到下一个标签", hint: "在已打开的标签间循环切换", defaultKey: "Ctrl+Tab" },
  { id: "cycleTabPrev", label: "切换到上一个标签", hint: "反向循环标签", defaultKey: "Ctrl+Shift+Tab" },
  { id: "newQuick", label: "新建快捷请求", hint: "打开一个新的快捷请求标签", defaultKey: "Ctrl+T" },
  { id: "closeTab", label: "关闭当前标签", hint: "默认 Alt+W，避免与 WebView 关闭窗口冲突", defaultKey: "Alt+W" },
  { id: "openSettings", label: "打开设置中心", hint: "切换到设置模块", defaultKey: "Ctrl+," },
  { id: "openRealtime", label: "打开实时调试", hint: "SSE / WebSocket 实时调试面板", defaultKey: "Alt+R" },
];

const STORAGE_KEY = "pulse.shortcuts.v1";

export function defaultShortcuts(): Record<string, string> {
  const out: Record<string, string> = {};
  for (const d of SHORTCUT_DEFS) out[d.id] = d.defaultKey;
  return out;
}

export function loadShortcuts(): Record<string, string> {
  const base = defaultShortcuts();
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return base;
    const saved = JSON.parse(raw) as Record<string, unknown>;
    for (const d of SHORTCUT_DEFS) {
      const v = saved?.[d.id];
      if (typeof v === "string") base[d.id] = normalizeCombo(v);
    }
  } catch {
    /* ignore */
  }
  return base;
}

export function persistShortcuts(map: Record<string, string>): void {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(map));
  } catch {
    /* ignore */
  }
}

function normalizeKey(part: string): string {
  const p = part.trim();
  const lower = p.toLowerCase();
  if (lower === " " || lower === "space" || lower === "spacebar") return "Space";
  if (lower === "esc" || lower === "escape") return "Esc";
  if (lower === "enter" || lower === "return") return "Enter";
  if (lower === "tab") return "Tab";
  if (lower === "backspace") return "Backspace";
  if (lower === "delete" || lower === "del") return "Delete";
  if (lower === "arrowup" || lower === "up") return "Up";
  if (lower === "arrowdown" || lower === "down") return "Down";
  if (lower === "arrowleft" || lower === "left") return "Left";
  if (lower === "arrowright" || lower === "right") return "Right";
  if (lower === "plus") return "Plus";
  if (/^f\d{1,2}$/i.test(lower)) return lower.toUpperCase();
  if (p.length === 1) return p.toUpperCase();
  return p.charAt(0).toUpperCase() + p.slice(1).toLowerCase();
}

export function normalizeCombo(combo: string): string {
  const raw = (combo ?? "").trim();
  if (!raw) return "";
  const parts = raw.split("+").map((p) => p.trim()).filter(Boolean);
  let ctrl = false;
  let alt = false;
  let shift = false;
  let meta = false;
  let key = "";
  for (const part of parts) {
    const lower = part.toLowerCase();
    if (lower === "ctrl" || lower === "control") ctrl = true;
    else if (lower === "alt" || lower === "option") alt = true;
    else if (lower === "shift") shift = true;
    else if (lower === "meta" || lower === "cmd" || lower === "win" || lower === "super") meta = true;
    else key = normalizeKey(part);
  }
  if (!key) return "";
  return [ctrl && "Ctrl", alt && "Alt", shift && "Shift", meta && "Meta", key].filter(Boolean).join("+");
}

/** 将键盘事件转为规范组合；纯修饰键、无可识别键、或未带修饰键的普通字符返回空串（避免误触输入）。 */
export function comboFromEvent(e: KeyboardEvent): string {
  const mods: string[] = [];
  if (e.ctrlKey) mods.push("Ctrl");
  if (e.altKey) mods.push("Alt");
  if (e.shiftKey) mods.push("Shift");
  if (e.metaKey) mods.push("Meta");
  let key = "";
  const k = e.key;
  if (k === " " || e.code === "Space") key = "Space";
  else if (k === "Escape") key = "Esc";
  else if (k === "Enter") key = "Enter";
  else if (k === "Tab") key = "Tab";
  else if (k === "Backspace") key = "Backspace";
  else if (k === "Delete") key = "Delete";
  else if (k === "ArrowUp") key = "Up";
  else if (k === "ArrowDown") key = "Down";
  else if (k === "ArrowLeft") key = "Left";
  else if (k === "ArrowRight") key = "Right";
  else if (k === "+") key = "Plus";
  else if (/^F\d{1,2}$/i.test(k)) key = k.toUpperCase();
  else if (k.length === 1 && /[a-z0-9]/i.test(k)) key = k.toUpperCase();
  else return "";
  // 普通字符（A-Z / 0-9）必须带 Ctrl / Alt / Meta，防止逛输入框时误触
  const hasStrongMod = e.ctrlKey || e.altKey || e.metaKey;
  if (!hasStrongMod && /^[A-Z0-9]$/.test(key)) return "";
  return [...mods, key].join("+");
}

export function comboDisplay(combo: string): string {
  return combo && combo.trim() ? combo : "未设置";
}

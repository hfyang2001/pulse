import { app } from "../../store.svelte";

const stateCache = new Map<string, object>();

/** 获取某工具跨页面切换持久保留的响应式状态对象（只在首次调用时执行 init） */
export function getToolState<T extends object>(key: string, init: () => T): T {
  if (!stateCache.has(key)) {
    const state: T = $state(init());
    stateCache.set(key, state);
  }
  return stateCache.get(key) as T;
}

export function byteLen(text: string): number {
  if (!text) return 0;
  return new TextEncoder().encode(text).length;
}

export function fmtByteCount(n: number): string {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
  return `${(n / (1024 * 1024)).toFixed(2)} MB`;
}

export function textStat(text: string): string {
  if (!text) return "0 字符";
  const lines = text.split("\n").length;
  return `${text.length} 字符 · ${fmtByteCount(byteLen(text))}${lines > 1 ? ` · ${lines} 行` : ""}`;
}

export async function copyToolText(text: string, msg = "已复制到剪贴板"): Promise<boolean> {
  if (!text) return false;
  try {
    await navigator.clipboard.writeText(text);
    app.toast(msg, "ok");
    return true;
  } catch {
    app.toast("自动复制失败，请选中后按 Ctrl+C 复制", "err");
    return false;
  }
}

export async function pasteToolText(onText: (t: string) => void): Promise<void> {
  try {
    const t = await navigator.clipboard.readText();
    if (!t) {
      app.toast("剪贴板为空", "err");
      return;
    }
    onText(t);
    app.toast("已从剪贴板粘贴到输入框", "ok");
  } catch {
    app.toast("浏览器拒绝读取剪贴板，请直接在输入框按 Ctrl+V", "err");
  }
}

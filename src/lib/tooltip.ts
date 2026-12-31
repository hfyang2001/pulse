/**
 * 全局提示增强：把元素上的原生 `title` 换成统一的悬浮提示。
 *
 * - 事件委托实现，新渲染的元素无需额外处理；
 * - 首次悬停时把 `title` 迁移到 `data-tip` 并移除 `title`，避免系统原生提示重复出现；
 * - 支持 `data-tip` 预设文案、`data-tip-pos="top|bottom"` 指定方向；
 * - 文本中的换行会原样显示（pre-line）。
 */
const DELAY = 380;
const GAP = 8;
const MARGIN = 8;

export function installTooltips(): () => void {
  let tip: HTMLDivElement | null = null;
  let timer = 0;
  let owner: HTMLElement | null = null;

  function ensure(): HTMLDivElement {
    if (!tip) {
      tip = document.createElement("div");
      tip.className = "ui-tip";
      tip.setAttribute("role", "tooltip");
      document.body.appendChild(tip);
    }
    return tip;
  }

  function place(el: HTMLElement) {
    const t = ensure();
    const r = el.getBoundingClientRect();
    const tr = t.getBoundingClientRect();
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    const prefer = el.getAttribute("data-tip-pos");
    let above = prefer === "top";
    if (prefer !== "top" && prefer !== "bottom") {
      above = r.bottom + GAP + tr.height > vh - MARGIN && r.top - GAP - tr.height > MARGIN;
    }
    const top = above ? r.top - GAP - tr.height : r.bottom + GAP;
    let left = r.left + r.width / 2 - tr.width / 2;
    left = Math.max(MARGIN, Math.min(left, vw - tr.width - MARGIN));
    t.style.top = `${Math.max(MARGIN, Math.min(top, vh - tr.height - MARGIN))}px`;
    t.style.left = `${left}px`;
    t.classList.toggle("above", above);
    const arrow = r.left + r.width / 2 - left;
    t.style.setProperty("--arrow-x", `${Math.max(12, Math.min(arrow, tr.width - 12))}px`);
  }

  function show(el: HTMLElement) {
    const text = el.getAttribute("data-tip");
    if (!text) return;
    const t = ensure();
    t.textContent = text;
    t.classList.add("show");
    place(el);
    owner = el;
  }

  function hide() {
    window.clearTimeout(timer);
    timer = 0;
    owner = null;
    tip?.classList.remove("show");
  }

  function resolve(target: EventTarget | null): HTMLElement | null {
    if (!(target instanceof Element)) return null;
    const el = target.closest<HTMLElement>("[title], [data-tip]");
    if (!el || el.hasAttribute("data-tip-off")) return null;
    const title = el.getAttribute("title");
    if (title) {
      if (!el.getAttribute("data-tip")) el.setAttribute("data-tip", title);
      el.removeAttribute("title");
    }
    return el.getAttribute("data-tip") ? el : null;
  }

  function onOver(e: MouseEvent) {
    const el = resolve(e.target);
    if (!el) {
      if (owner && e.relatedTarget instanceof Node && !owner.contains(e.relatedTarget)) hide();
      return;
    }
    if (el === owner) return;
    hide();
    timer = window.setTimeout(() => show(el), DELAY);
  }

  function onOut(e: MouseEvent) {
    if (owner && e.relatedTarget instanceof Node && owner.contains(e.relatedTarget)) return;
    hide();
  }

  function onFocus(e: FocusEvent) {
    const el = resolve(e.target);
    if (!el) return;
    hide();
    timer = window.setTimeout(() => show(el), 120);
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === "Escape") hide();
  }

  document.addEventListener("mouseover", onOver, true);
  document.addEventListener("mouseout", onOut, true);
  document.addEventListener("focusin", onFocus, true);
  document.addEventListener("focusout", hide, true);
  document.addEventListener("pointerdown", hide, true);
  document.addEventListener("wheel", hide, { capture: true, passive: true });
  window.addEventListener("keydown", onKey, true);
  window.addEventListener("blur", hide);

  return () => {
    hide();
    document.removeEventListener("mouseover", onOver, true);
    document.removeEventListener("mouseout", onOut, true);
    document.removeEventListener("focusin", onFocus, true);
    document.removeEventListener("focusout", hide, true);
    document.removeEventListener("pointerdown", hide, true);
    document.removeEventListener("wheel", hide, true);
    window.removeEventListener("keydown", onKey, true);
    window.removeEventListener("blur", hide);
    tip?.remove();
    tip = null;
  };
}

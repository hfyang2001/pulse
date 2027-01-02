<script lang="ts">
  import { onMount, onDestroy, untrack } from "svelte";
  import type { EditorView } from "@codemirror/view";
  import type { Compartment, Extension } from "@codemirror/state";
  import type { CompletionContext } from "@codemirror/autocomplete";
  import Icon from "./Icon.svelte";
  import { app } from "../store.svelte";

  interface Props {
    value: string;
    lang: string;
    placeholder?: string;
    variables?: string[];
    onChange: (value: string) => void;
  }
  let { value, lang, placeholder = "", variables = [], onChange }: Props = $props();

  let host = $state<HTMLDivElement | undefined>();
  let ready = $state(false);
  let failed = $state(false);
  let expanded = $state(false);

  let view: EditorView | null = null;
  let langComp: Compartment | null = null;
  let destroyed = false;
  let currentLang = "";
  // 用户是否主动定位过光标：未定位过时「插入动态值」默认追加到末尾，避免插到 JSON 开头破坏结构
  let userPlacedCursor = false;
  let suppressCursorTrack = false;

  /** {{变量}} 补全源：挂到各语言的 autocomplete 数据源上，与语言默认补全共存（不再覆盖默认补全）。 */
  function varCompletion(ctx: CompletionContext) {
    const line = ctx.state.doc.lineAt(ctx.pos);
    const before = line.text.slice(0, ctx.pos - line.from);
    const open = before.lastIndexOf("{{");
    const close = before.lastIndexOf("}}");
    if (open >= 0 && open > close) {
      const typed = before.slice(open + 2);
      if (/[\s{}]/.test(typed)) return null;
      const from = ctx.pos - typed.length;
      const hasClose = ctx.state.sliceDoc(ctx.pos, ctx.pos + 2) === "}}";
      const bareVars = variables.map((v) => v.replace(/^\{\{|\}\}$/g, "").trim()).filter(Boolean);
      const options = bareVars
        .filter((v) => !typed || v.toLowerCase().includes(typed.toLowerCase()))
        .slice(0, 80)
        .map((v) => ({
          label: v,
          type: "variable",
          detail: v.startsWith("$") ? "内置变量" : "变量",
          apply: hasClose ? v : v + "}}",
        }));
      if (options.length === 0) return null;
      return { from, options, validFor: /^[\w$.\-\u4e00-\u9fa5]*$/ };
    }
    return null;
  }

  async function loadLangSupport(key: string, varExt: Extension): Promise<Extension> {
    if (key === "xml") {
      const m = await import("@codemirror/lang-xml");
      return [m.xml(), m.xmlLanguage.data.of({ autocomplete: varExt })];
    }
    if (key === "javascript") {
      const m = await import("@codemirror/lang-javascript");
      return [m.javascript(), m.javascriptLanguage.data.of({ autocomplete: varExt })];
    }
    if (key === "text" || key === "plain") {
      return [];
    }
    // 开启「兼容带注释的 JSON」：JSON 编辑器切到 JS 语法高亮以正确着色 // 与 /* */ 注释（发送前后端会移除注释）
    if (app.settings?.jsonComments) {
      const jm = await import("@codemirror/lang-javascript");
      return [jm.javascript(), jm.javascriptLanguage.data.of({ autocomplete: varExt })];
    }
    const m = await import("@codemirror/lang-json");
    return [m.json(), m.jsonLanguage.data.of({ autocomplete: varExt })];
  }

  async function init() {
    if (!host) return;
    try {
      const [viewMod, stateMod, cmdMod, langMod, hlMod, searchMod, autoMod] = await Promise.all([
        import("@codemirror/view"),
        import("@codemirror/state"),
        import("@codemirror/commands"),
        import("@codemirror/language"),
        import("@lezer/highlight"),
        import("@codemirror/search"),
        import("@codemirror/autocomplete"),
      ]);
      if (destroyed || !host) return;
      langComp = new stateMod.Compartment();
      const langExt = await loadLangSupport(lang, varCompletion as never);
      if (destroyed || !host) return;
      currentLang = lang;
      const t = hlMod.tags;
      const hl = langMod.HighlightStyle.define([
        { tag: [t.propertyName, t.attributeName, t.variableName], color: "var(--syn-prop)" },
        { tag: [t.string, t.attributeValue], color: "var(--syn-string)" },
        { tag: [t.number, t.integer, t.float, t.bool, t.null], color: "var(--syn-number)" },
        { tag: [t.keyword, t.operatorKeyword, t.modifier, t.controlKeyword, t.definitionKeyword], color: "var(--syn-keyword)" },
        { tag: [t.tagName, t.typeName, t.className, t.namespace], color: "var(--syn-cyan)" },
        { tag: [t.comment, t.lineComment, t.blockComment], color: "var(--syn-comment)", fontStyle: "italic" },
        { tag: [t.punctuation, t.bracket, t.angleBracket, t.separator], color: "var(--syn-punct)" },
        { tag: [t.operator, t.compareOperator, t.logicOperator, t.arithmeticOperator], color: "var(--syn-op)" },
        { tag: t.escape, color: "var(--syn-escape)" },
        { tag: t.invalid, color: "var(--danger)" },
      ]);
      const isDark = document.documentElement.dataset.theme !== "light";
      const theme = viewMod.EditorView.theme(
        {
          "&": { height: "100%", backgroundColor: "transparent", color: "var(--text-code)", fontSize: "calc(12.5px * var(--font-scale))" },
          ".cm-scroller": { fontFamily: "var(--mono)", lineHeight: "1.6", overflow: "auto" },
          ".cm-content": { padding: "8px 0", caretColor: "var(--accent-ink-strong)" },
          ".cm-line": { padding: "0 10px 0 4px" },
          ".cm-gutters": {
            backgroundColor: "transparent",
            border: "none",
            color: "var(--cm-gutter)",
            paddingRight: "2px",
          },
          ".cm-lineNumbers .cm-gutterElement": { padding: "0 6px 0 10px", minWidth: "26px" },
          ".cm-activeLine": { backgroundColor: "var(--cm-active)" },
          ".cm-activeLineGutter": { backgroundColor: "transparent", color: "var(--accent-ink)" },
          "&.cm-focused": { outline: "none" },
          ".cm-selectionBackground, &.cm-focused .cm-selectionBackground": {
            backgroundColor: "var(--cm-selection)",
          },
          ".cm-cursor, .cm-dropCursor": { borderLeftColor: "var(--accent-ink-strong)" },
          ".cm-placeholder": { color: "var(--text-faint)" },
          ".cm-matchingBracket": { backgroundColor: "var(--cm-match)", outline: "none" },
          ".cm-foldGutter span": { color: "var(--cm-gutter)" },
          ".cm-tooltip": {
            backgroundColor: "var(--tooltip)",
            border: "1px solid var(--border-strong)",
            borderRadius: "6px",
            color: "var(--text-code)",
            boxShadow: "var(--shadow-md)",
          },
          ".cm-tooltip-autocomplete ul li": { color: "var(--text-code)", fontFamily: "var(--mono)", fontSize: "12px" },
          ".cm-tooltip-autocomplete ul li[aria-selected]": { backgroundColor: "rgba(var(--accent-rgb), 0.22)", color: "var(--text-strong)" },
          ".cm-tooltip-autocomplete .cm-completionDetail": { color: "var(--text-faint)", fontStyle: "normal", marginLeft: "8px" },
          ".cm-panel.cm-search": {
            backgroundColor: "var(--popover)",
            color: "var(--text)",
            borderBottom: "1px solid var(--border)",
            padding: "6px 8px",
            fontFamily: "var(--font)",
            fontSize: "calc(11.5px * var(--font-scale))",
            display: "flex",
            flexWrap: "wrap",
            alignItems: "center",
            gap: "4px",
          },
          ".cm-panel.cm-search input, .cm-panel.cm-search button": {
            backgroundColor: "var(--surface-1)",
            color: "var(--text)",
            border: "1px solid var(--border)",
            borderRadius: "4px",
            padding: "2px 6px",
            fontFamily: "inherit",
          },
          ".cm-panel.cm-search label": { color: "var(--text-dim)", fontSize: "11px" },
          ".cm-searchMatch": { backgroundColor: "rgba(251, 191, 36, 0.28)", outline: "1px solid rgba(251, 191, 36, 0.5)" },
          ".cm-searchMatch.cm-searchMatch-selected": { backgroundColor: "rgba(var(--accent-rgb), 0.4)" },
        },
        { dark: isDark },
      );

      const extensions: Extension[] = [
        viewMod.lineNumbers(),
        viewMod.highlightActiveLine(),
        viewMod.drawSelection(),
        langMod.bracketMatching(),
        autoMod.closeBrackets(),
        langMod.indentOnInput(),
        langMod.indentUnit.of("  "),
        langMod.foldGutter(),
        langMod.syntaxHighlighting(hl),
        stateMod.EditorState.tabSize.of(2),
        stateMod.EditorState.allowMultipleSelections.of(true),
        cmdMod.history(),
        searchMod.search({ top: true }),
        autoMod.autocompletion({ activateOnTyping: true }),
        viewMod.keymap.of([
          ...autoMod.closeBracketsKeymap,
          ...autoMod.completionKeymap,
          ...cmdMod.defaultKeymap,
          ...cmdMod.historyKeymap,
          ...langMod.foldKeymap,
          ...searchMod.searchKeymap,
          { key: "Ctrl-Alt-ArrowUp", run: cmdMod.addCursorAbove },
          { key: "Ctrl-Alt-ArrowDown", run: cmdMod.addCursorBelow },
          cmdMod.indentWithTab,
        ]),
        viewMod.placeholder(placeholder),
        theme,
        langComp.of(langExt),
        viewMod.EditorView.updateListener.of((u) => {
          if (u.selectionSet && !suppressCursorTrack) userPlacedCursor = true;
          if (!u.docChanged) return;
          if (destroyed) return;
          onChange(u.state.doc.toString());
        }),
      ];
      const state = stateMod.EditorState.create({ doc: value, extensions });
      view = new viewMod.EditorView({ state, parent: host });
      ready = true;
    } catch {
      failed = true;
    }
  }

  onMount(() => {
    void init();
  });

  onDestroy(() => {
    destroyed = true;
    view?.destroy();
    view = null;
  });

  /** 在当前光标 / 选区处插入文本（供请求 Body「插入动态值」菜单调用）；未定位过光标时追加到末尾。 */
  export function insertAtCursor(text: string) {
    if (!ready || !view) {
      onChange(value + text);
      return;
    }
    const sel = view.state.selection.main;
    const docLen = view.state.doc.length;
    const appendAtEnd = !userPlacedCursor && docLen > 0;
    const from = appendAtEnd ? docLen : sel.from;
    const to = appendAtEnd ? docLen : sel.to;
    view.dispatch({
      changes: { from, to, insert: text },
      selection: { anchor: from + text.length },
      scrollIntoView: true,
    });
    view.focus();
  }

  // 设置中切换「支持带注释的 JSON」时，实时切换当前 JSON 编辑器的高亮语言
  $effect(() => {
    const comments = app.settings?.jsonComments;
    void comments;
    if (!ready) return;
    untrack(() => {
      if (!view || !langComp || (lang !== "json" && currentLang !== "json")) return;
      void loadLangSupport("json", varCompletion as never)
        .then((ext) => {
          if (destroyed || !view || !langComp) return;
          view.dispatch({ effects: langComp.reconfigure(ext) });
        })
        .catch(() => {
          /* ignore */
        });
    });
  });

  // Sync external value changes (formatting / history restore) and language switches.
  $effect(() => {
    const v = value;
    const l = lang;
    if (!ready) return;
    untrack(() => {
      const viewNow = view;
      if (!viewNow) return;
      const doc = viewNow.state.doc.toString();
      if (v !== doc) {
        suppressCursorTrack = true;
        viewNow.dispatch({ changes: { from: 0, to: doc.length, insert: v } });
        suppressCursorTrack = false;
      }
      if (l !== currentLang && langComp) {
        currentLang = l;
        void loadLangSupport(l, varCompletion as never)
          .then((ext) => {
            if (destroyed || !view || !langComp) return;
            view.dispatch({ effects: langComp.reconfigure(ext) });
          })
          .catch(() => {
            /* keep previous language */
          });
      }
    });
  });

  function onWindowKey(e: KeyboardEvent) {
    if (e.key === "Escape" && expanded) {
      e.stopPropagation();
      expanded = false;
    }
  }
</script>

<svelte:window onkeydown={onWindowKey} />

<div class={["editor-wrap", { expanded }]}>
  {#if failed}
    <textarea
      class="code-fallback"
      value={value}
      oninput={(e) => onChange(e.currentTarget.value)}
      {placeholder}
      spellcheck="false"
    ></textarea>
    <div class="code-note"><Icon name="info" size={12} /><span>语法高亮不可用，已切换为纯文本编辑</span></div>
  {:else}
    <div class="code-host" bind:this={host}></div>
    {#if !ready}
      <div class="cm-loading">
        <span class="cm-loading-pill"><span class="cm-spinner"></span>正在加载语法高亮…</span>
      </div>
    {/if}
  {/if}
  {#if !failed}
    <button
      class={["icon-btn", "sm", "expand-btn", { active: expanded }]}
      onclick={() => (expanded = !expanded)}
      title={expanded ? "退出全屏 (Esc)" : "全屏编辑"}
      aria-label={expanded ? "退出全屏" : "全屏编辑"}
    >
      <Icon name={expanded ? "collapse" : "expand"} size={13} />
    </button>
  {/if}
</div>

<style>
  .editor-wrap {
    position: relative;
    flex: 1;
    height: 100%;
    min-height: 0;
    min-width: 0;
    border-radius: var(--r-md);
    border: 1px solid var(--border);
    background: var(--inset);
    overflow: hidden;
    transition: border-color var(--dur-1) var(--ease), box-shadow var(--dur-2) var(--ease);
  }
  .editor-wrap:focus-within {
    border-color: var(--accent);
    box-shadow: var(--ring);
  }
  .editor-wrap.expanded {
    position: fixed;
    inset: 40px;
    z-index: 68;
    border-color: var(--border-strong);
    border-radius: var(--r-lg);
    background: var(--panel);
    box-shadow: var(--shadow-lg);
  }
  .editor-wrap.expanded :global(.cm-editor) {
    padding: 10px 4px 8px;
  }
  .code-host {
    height: 100%;
    min-height: 0;
  }
  .code-host :global(.cm-editor) {
    height: 100%;
  }
  .expand-btn {
    position: absolute;
    top: 6px;
    right: 6px;
    z-index: 5;
    border-color: var(--border);
    background: var(--surface-2);
    color: var(--text-dim);
    opacity: 0.85;
    transition: opacity var(--dur-1) var(--ease), color var(--dur-1) var(--ease), background var(--dur-1) var(--ease);
  }
  .expand-btn:hover {
    opacity: 1;
    color: var(--text-strong);
    background: var(--surface-3);
  }
  .expand-btn.active {
    opacity: 1;
    color: var(--accent-ink);
    background: var(--accent-soft);
    border-color: var(--accent-border);
  }
  .cm-loading {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    pointer-events: none;
    background: var(--inset);
  }
  .cm-loading-pill {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    padding: 5px 12px 5px 10px;
    border-radius: var(--r-md);
    border: 1px solid var(--border);
    background: var(--panel);
    color: var(--text-dim);
    font-size: var(--text-xs);
    line-height: 1.4;
  }
  .cm-spinner {
    width: 12px;
    height: 12px;
    flex-shrink: 0;
    border-radius: 50%;
    border: 1.5px solid var(--border-strong);
    border-top-color: var(--accent);
    animation: cmSpin 0.8s linear infinite;
  }
  @keyframes cmSpin {
    to {
      transform: rotate(360deg);
    }
  }
  .code-note {
    position: absolute;
    right: 8px;
    bottom: 6px;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 3px 9px;
    border-radius: var(--r-sm);
    border: 1px solid var(--border);
    background: var(--panel);
    color: var(--text-dim);
    font-size: var(--text-xs);
    line-height: 1.4;
    pointer-events: none;
  }
  .code-fallback {
    width: 100%;
    height: 100%;
    resize: none;
    padding: 8px 12px 28px;
    border: none;
    background: transparent;
    color: var(--text-code);
    font-family: var(--mono);
    font-size: calc(12.5px * var(--font-scale));
    line-height: 1.6;
    outline: none;
    tab-size: 2;
  }
</style>
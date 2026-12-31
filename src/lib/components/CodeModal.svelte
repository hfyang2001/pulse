<script lang="ts">
  import { app } from "../store.svelte";
  import { copyText } from "../format";
  import Modal from "./Modal.svelte";
  import Icon from "./Icon.svelte";

  type Lang = "curl" | "fetch" | "axios" | "python";

  const LANGS: Array<{ id: Lang; label: string; hint: string }> = [
    { id: "curl", label: "cURL", hint: "bash / 终端" },
    { id: "fetch", label: "fetch", hint: "浏览器 / Node 18+" },
    { id: "axios", label: "axios", hint: "Node / 浏览器" },
    { id: "python", label: "Python", hint: "requests" },
  ];

  let lang = $state<Lang>("curl");
  let code = $state("");
  let loading = $state(false);
  let failed = $state(false);

  async function load(next: Lang) {
    lang = next;
    loading = true;
    failed = false;
    const text = await app.generateCode(next);
    loading = false;
    if (text == null) {
      failed = true;
      code = "";
    } else {
      code = text;
    }
  }

  $effect(() => {
    void load(lang);
  });

  async function copy() {
    if (!code) return;
    if (await copyText(code)) app.toast("代码已复制", "ok");
    else app.toast("复制失败：剪贴板不可用", "err");
  }
</script>

<Modal title="生成代码" width={720} onclose={() => (app.modal = null)}>
  <div class="cm">
    <div class="cm-tabs" role="tablist" aria-label="代码语言">
      {#each LANGS as l (l.id)}
        <button
          type="button"
          role="tab"
          aria-selected={lang === l.id}
          class={["tab", { active: lang === l.id }]}
          onclick={() => load(l.id)}
          title={l.hint}
        >
          {l.label}
        </button>
      {/each}
      <span class="grow"></span>
      <button class="btn btn-ghost btn-sm" onclick={copy} disabled={!code || loading}>
        <Icon name="copy" size={13} /> 复制
      </button>
    </div>

    <p class="hint">
      代码与实际发送的请求一致（已完成变量替换、公共参数与 Cookie 注入）；前后置脚本不会在生成的代码中执行。
    </p>

    {#if loading}
      <div class="cm-state"><Icon name="loader" size={16} /> 正在生成…</div>
    {:else if failed}
      <div class="cm-state err"><Icon name="warning" size={16} /> 生成失败，请检查请求配置后重试</div>
    {:else}
      <pre class="cm-code mono selectable">{code}</pre>
    {/if}
  </div>
</Modal>

<style>
  .cm {
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
    min-height: 320px;
  }
  .cm-tabs {
    display: flex;
    align-items: center;
    gap: 2px;
    padding: 3px;
    border-radius: var(--r-lg);
    border: 1px solid var(--border);
    background: var(--surface-1);
  }
  .tab {
    height: 26px;
    padding: 0 12px;
    border: 0;
    border-radius: var(--r-sm);
    background: transparent;
    color: var(--text-dim);
    font-size: var(--text-xs);
    font-weight: var(--weight-medium);
    cursor: pointer;
    transition: background var(--dur-1) var(--ease), color var(--dur-1) var(--ease);
  }
  .tab:hover {
    color: var(--text);
  }
  .tab.active {
    background: rgba(var(--accent-rgb), 0.2);
    color: var(--ink-1);
  }
  .cm-code {
    flex: 1;
    min-height: 240px;
    max-height: 46vh;
    margin: 0;
    padding: 12px 14px;
    overflow: auto;
    border-radius: var(--r-lg);
    border: 1px solid var(--border);
    background: var(--inset);
    color: var(--text-code);
    font-size: var(--text-sm);
    line-height: 1.6;
    white-space: pre;
    tab-size: 2;
  }
  .cm-state {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    flex: 1;
    min-height: 200px;
    color: var(--text-faint);
    font-size: var(--text-sm);
  }
  .cm-state.err {
    color: var(--danger);
  }
</style>

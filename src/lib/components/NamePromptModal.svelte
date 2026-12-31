<script lang="ts">
  import { app } from "../store.svelte";
  import Modal from "./Modal.svelte";

  const prompt = app.promptState!;
  let value = $state(prompt.kind === "renameFolder" ? prompt.initial : "");
  let inputEl = $state<HTMLInputElement | null>(null);
  let busy = $state(false);

  $effect(() => {
    if (inputEl) {
      inputEl.focus();
      inputEl.select();
    }
  });

  const title = prompt.kind === "renameFolder" ? "重命名目录" : prompt.parentId ? "新建子目录" : "新建目录";

  async function submit(e?: Event) {
    e?.preventDefault();
    const name = value.trim();
    if (busy || !name) return;
    busy = true;
    if (prompt.kind === "renameFolder") await app.renameFolder(prompt.id, name);
    else await app.createFolder(prompt.parentId, name);
    busy = false;
  }

  function close() {
    app.promptState = null;
  }
</script>

<Modal {title} width={440} onclose={close}>
  <form class="form" onsubmit={submit}>
    <div class="field">
      <label class="lbl" for="np-name">目录名称</label>
      <input
        id="np-name"
        class="input"
        bind:value={value}
        bind:this={inputEl}
        maxlength="80"
        placeholder="例如：用户中心"
        spellcheck="false"
      />
      <p class="hint">目录名称显示在左侧接口树中，创建后可随时重命名，最多 80 个字符。</p>
    </div>
  </form>
  {#snippet footer()}
    <button class="btn btn-ghost" onclick={close}>取消</button>
    <button class="btn btn-primary" onclick={() => submit()} disabled={!value.trim() || busy}>
      {busy ? "处理中…" : prompt.kind === "renameFolder" ? "保存" : "创建"}
    </button>
  {/snippet}
</Modal>

<style>
  .form {
    display: flex;
    flex-direction: column;
    gap: var(--sp-6);
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
  }
  .lbl {
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
    color: var(--text-dim);
  }
  .hint {
    margin: 0;
  }
</style>

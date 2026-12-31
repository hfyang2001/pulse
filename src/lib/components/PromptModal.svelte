<script lang="ts">
  import { app } from "../store.svelte";
  import Modal from "./Modal.svelte";

  let value = $state("");
  let inputEl = $state<HTMLInputElement | null>(null);
  let busy = $state(false);

  $effect(() => {
    if (inputEl) inputEl.focus();
  });

  async function submit(e?: Event) {
    e?.preventDefault();
    if (busy || !value.trim()) return;
    busy = true;
    await app.createProject(value);
    busy = false;
  }
</script>

<Modal title="新建项目" width={460} onclose={() => (app.modal = null)}>
  <form class="form" onsubmit={submit}>
    <div class="field">
      <label class="lbl" for="proj-name">项目名称</label>
      <input
        id="proj-name"
        class="input"
        placeholder="例如：订单服务 API"
        bind:value={value}
        bind:this={inputEl}
        maxlength="60"
        spellcheck="false"
      />
      <p class="hint">项目数据全部保存在本机 SQLite 中，可随时导出为 .pulse 单文件迁移。</p>
    </div>
  </form>
  {#snippet footer()}
    <button class="btn btn-ghost" onclick={() => (app.modal = null)}>取消</button>
    <button class="btn btn-primary" onclick={() => submit()} disabled={!value.trim() || busy}>
      {busy ? "创建中…" : "创建项目"}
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

<script lang="ts">
  import { app } from "../store.svelte";
  import Modal from "./Modal.svelte";
  import Select, { type SelectOption } from "./Select.svelte";

  const dlg = app.saveDialog!;
  let name = $state(dlg.name);
  let folderId = $state<string>(dlg.folderId ?? "");
  let inputEl = $state<HTMLInputElement | null>(null);
  let busy = $state(false);

  const folderOptions = $derived.by(() => {
    const byId = new Map(app.folders.map((f) => [f.id, f]));
    const pathOf = (id: string): string => {
      const f = byId.get(id);
      if (!f) return "";
      const parent = f.parentId ? pathOf(f.parentId) : "";
      return parent ? `${parent} / ${f.name}` : f.name;
    };
    return app.folders
      .map((f) => ({ id: f.id, path: pathOf(f.id) }))
      .sort((a, b) => a.path.localeCompare(b.path, "zh-CN"));
  });

  const folderSelectOptions = $derived<SelectOption[]>([
    { value: "", label: "项目根目录", icon: "folderOpen" },
    ...folderOptions.map((f) => ({ value: f.id, label: f.path, icon: "folder" })),
  ]);

  const isQuick = dlg.kind === "quick";
  const title = isQuick ? "保存快捷请求为接口" : "历史请求另存为接口";

  $effect(() => {
    if (inputEl) {
      inputEl.focus();
      inputEl.select();
    }
  });

  async function submit(e?: Event) {
    e?.preventDefault();
    if (busy || !name.trim()) return;
    busy = true;
    if (dlg.kind === "quick") await app.saveQuickAsInterface(name.trim(), folderId || null);
    else await app.saveHistoryAsInterface(name.trim(), folderId || null);
    busy = false;
  }
</script>

<Modal {title} width={480} onclose={() => app.closeSaveDialog()}>
  <form class="form" onsubmit={submit}>
    <div class="field">
      <label class="lbl" for="sa-name">接口名称</label>
      <input id="sa-name" class="input" bind:value={name} bind:this={inputEl} maxlength="80" placeholder="接口名称" spellcheck="false" />
    </div>
    <div class="field">
      <label class="lbl" for="sa-folder">保存到目录</label>
      <Select
        value={folderId}
        options={folderSelectOptions}
        onchange={(v) => (folderId = v)}
        width="100%"
        ariaLabel="保存到目录"
        id="sa-folder"
      />
    </div>
    <div class="note-card">
      <span>保存后会出现在左侧目录树中，并自动打开为接口标签。</span>
    </div>
  </form>
  {#snippet footer()}
    <button class="btn btn-ghost" onclick={() => app.closeSaveDialog()}>取消</button>
    <button class="btn btn-primary" onclick={() => submit()} disabled={!name.trim() || busy}>
      {busy ? "保存中…" : "保存为接口"}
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
  .note-card {
    padding: var(--sp-5) var(--sp-6);
    border-radius: var(--r-lg);
    border: 1px solid var(--border);
    background: var(--surface-1);
    font-size: var(--text-xs);
    line-height: var(--lh-loose);
    color: var(--text-dim);
  }
</style>

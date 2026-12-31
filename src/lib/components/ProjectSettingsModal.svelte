<script lang="ts">
  import { app } from "../store.svelte";
  import Modal from "./Modal.svelte";

  const project = app.activeProject;
  let name = $state(project?.name ?? "");
  let description = $state(project?.description ?? "");
  let icon = $state(project?.icon ?? "");
  let busy = $state(false);

  const PRESETS = ["🚀", "⚡", "📦", "🧪", "🔧", "🌐", "📁", "🛒", "💬", "🔐", "📊", "🧩"];

  async function submit(e?: Event) {
    e?.preventDefault();
    if (busy || !project || !name.trim()) return;
    busy = true;
    await app.updateProjectFields({
      id: project.id,
      name: name.trim(),
      description: description.trim(),
      icon: icon.trim(),
    });
    busy = false;
  }
</script>

<Modal title="项目设置" width={520} onclose={() => (app.modal = null)}>
  <form class="form" onsubmit={submit}>
    <div class="field">
      <label class="lbl" for="ps-name">项目名称</label>
      <input id="ps-name" class="input" bind:value={name} maxlength="60" placeholder="项目名称" spellcheck="false" />
      <p class="hint">显示在项目列表、导出文件名与 .pulse 项目包中。</p>
    </div>

    <div class="field">
      <label class="lbl" for="ps-icon">项目图标</label>
      <div class="icon-row">
        <input id="ps-icon" class="input icon-input" bind:value={icon} maxlength="4" placeholder="无" spellcheck="false" aria-label="项目图标" />
        <div class="presets">
          {#each PRESETS as e (e)}
            <button type="button" class={["preset", { on: icon === e }]} onclick={() => (icon = icon === e ? "" : e)} title={e}>
              {e}
            </button>
          {/each}
        </div>
      </div>
      <p class="hint">点击预置图标快速选择，或在左侧输入自定义 Emoji；留空则不显示图标。</p>
    </div>

    <div class="field">
      <label class="lbl" for="ps-desc">项目描述</label>
      <textarea
        id="ps-desc"
        class="input desc"
        rows="3"
        bind:value={description}
        maxlength="500"
        placeholder="这个项目是做什么的…（可选）"
      ></textarea>
      <p class="hint">用于项目说明与导出文档，最多 500 个字符。</p>
    </div>
  </form>
  {#snippet footer()}
    <button class="btn btn-ghost" onclick={() => (app.modal = null)}>取消</button>
    <button class="btn btn-primary" onclick={() => submit()} disabled={!name.trim() || busy}>
      {busy ? "保存中…" : "保存"}
    </button>
  {/snippet}
</Modal>

<style>
  .form {
    display: flex;
    flex-direction: column;
    gap: var(--sp-7);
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
  .icon-row {
    display: flex;
    align-items: center;
    gap: var(--sp-5);
  }
  .icon-input {
    width: 62px;
    flex-shrink: 0;
    text-align: center;
    font-size: var(--text-lg);
    padding-left: 6px;
    padding-right: 6px;
  }
  .presets {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
    flex: 1;
  }
  .preset {
    width: 32px;
    height: 32px;
    padding: 0;
    border-radius: var(--r-md);
    border: 1px solid var(--border);
    background: var(--surface-1);
    font-size: var(--text-lg);
    line-height: 1;
    cursor: pointer;
    transition: background var(--dur-1) var(--ease), border-color var(--dur-1) var(--ease),
      transform var(--dur-1) var(--ease);
  }
  .preset:hover {
    background: var(--surface-3);
    border-color: var(--border-strong);
  }
  .preset:active {
    transform: scale(0.94);
  }
  .preset.on {
    border-color: rgba(var(--accent-rgb), 0.7);
    background: rgba(var(--accent-rgb), 0.18);
    box-shadow: var(--ring);
  }
  .desc {
    resize: vertical;
    min-height: 80px;
    line-height: var(--lh-base);
    font-family: inherit;
  }
</style>

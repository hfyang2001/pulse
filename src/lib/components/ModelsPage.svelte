<script lang="ts">
  import { onMount } from "svelte";
  import { app } from "../store.svelte";
  import { api, errorText } from "../api";
  import Icon from "./Icon.svelte";
  import type { CommonResponse, CommonResponseRefItem, DataModel } from "../types";
  import { methodSlug } from "../format";

  type Kind = "models" | "responses";

  let kind = $state<Kind>("models");
  let selectedId = $state<string | null>(null);
  let creating = $state(false);
  let saving = $state(false);
  let error = $state<string | null>(null);
  let mountIds = $state<string[]>([]);
  let mountBusy = $state(false);
  /** 当前选中的公共响应被哪些接口参考响应引用 */
  let refs = $state<CommonResponseRefItem[]>([]);
  let refsBusy = $state(false);
  let refsSeq = 0;

  // 数据模型草稿
  let mName = $state("");
  let mDesc = $state("");
  let mSchema = $state('{\n  "type": "object",\n  "properties": {}\n}');

  // 公共响应草稿
  let rName = $state("");
  let rStatus = $state("200");
  let rType = $state("application/json");
  let rBody = $state("{\n  \n}");

  const models = $derived(app.dataModels);
  const responses = $derived(app.commonResponses);
  const list = $derived<Array<DataModel | CommonResponse>>(kind === "models" ? models : responses);
  const selected = $derived(list.find((x) => x.id === selectedId) ?? null);

  function subOf(item: DataModel | CommonResponse): string {
    if (kind === "models") return (item as DataModel).description || "JSON Schema";
    const r = item as CommonResponse;
    return r.statusCode + " · " + r.contentType;
  }

  onMount(() => {
    void app.loadDocsData();
  });

  function fillModel(m: DataModel) {
    mName = m.name;
    mDesc = m.description;
    mSchema = m.schemaJson;
  }

  function fillResponse(r: CommonResponse) {
    rName = r.name;
    rStatus = String(r.statusCode);
    rType = r.contentType;
    rBody = r.body;
  }

  async function loadRefs(id: string) {
    const pid = app.activeProjectId;
    if (!pid || !id) {
      refs = [];
      return;
    }
    const seq = ++refsSeq;
    refsBusy = true;
    try {
      const list = await api.listCommonResponseRefs(pid, id);
      if (seq === refsSeq) refs = list ?? [];
    } catch {
      if (seq === refsSeq) refs = [];
    } finally {
      if (seq === refsSeq) refsBusy = false;
    }
  }

  function select(id: string) {
    creating = false;
    error = null;
    selectedId = id;
    const m = models.find((x) => x.id === id);
    if (m) fillModel(m);
    const r = responses.find((x) => x.id === id);
    if (r) fillResponse(r);
    if (r) void loadRefs(id);
    else refs = [];
  }

  function switchKind(k: Kind) {
    kind = k;
    creating = false;
    error = null;
    selectedId = null;
    refs = [];
    const first = (k === "models" ? models : responses)[0];
    if (first) select(first.id);
  }

  function startNew() {
    creating = true;
    selectedId = null;
    refs = [];
    error = null;
    if (kind === "models") {
      mName = "";
      mDesc = "";
      mSchema = '{\n  "type": "object",\n  "properties": {}\n}';
    } else {
      rName = "";
      rStatus = "200";
      rType = "application/json";
      rBody = "{\n  \n}";
    }
  }

  async function save() {
    const pid = app.activeProjectId;
    if (!pid || saving) return;
    error = null;
    if (kind === "models") {
      if (!mName.trim()) {
        error = "模型名称不能为空";
        return;
      }
      if (mSchema.trim()) {
        try {
          JSON.parse(mSchema);
        } catch {
          error = "JSON Schema 不是合法的 JSON";
          return;
        }
      }
      saving = true;
      const payload: DataModel = {
        id: creating ? "" : (selectedId ?? ""),
        projectId: pid,
        name: mName.trim(),
        description: mDesc.trim(),
        schemaJson: mSchema,
        createdAt: 0,
        updatedAt: 0,
      };
      try {
        const saved = await api.saveDataModel(payload);
        await app.refreshModelCascadeInUi(saved.id);
        creating = false;
        selectedId = saved.id;
        fillModel(saved);
        app.toast("数据模型已保存", "ok");
      } catch (e) {
        error = "保存失败：" + errorText(e);
      } finally {
        saving = false;
      }
      return;
    }

    if (!rName.trim()) {
      error = "响应名称不能为空";
      return;
    }
    const code = Number(rStatus);
    if (!Number.isFinite(code) || code < 100 || code > 599) {
      error = "状态码需在 100–599 之间";
      return;
    }
    if (rType.toLowerCase().includes("json") && rBody.trim()) {
      try {
        JSON.parse(rBody);
      } catch {
        error = "响应体不是合法的 JSON";
        return;
      }
    }
    saving = true;
    const payload: CommonResponse = {
      id: creating ? "" : (selectedId ?? ""),
      projectId: pid,
      name: rName.trim(),
      statusCode: Math.round(code),
      contentType: rType.trim() || "application/json",
      body: rBody,
      createdAt: 0,
      updatedAt: 0,
    };
    try {
      const saved = await api.saveCommonResponse(payload);
      await app.loadDocsData();
      creating = false;
      selectedId = saved.id;
      fillResponse(saved);
      await loadRefs(saved.id);
      app.toast(refs.length > 0 ? `公共响应已保存，已同步 ${refs.length} 个引用它的响应示例` : "公共响应已保存", "ok");
    } catch (e) {
      error = "保存失败：" + errorText(e);
    } finally {
      saving = false;
    }
  }

  function toggleMount(id: string, on: boolean) {
    mountIds = on ? [...mountIds, id] : mountIds.filter((x) => x !== id);
  }

  /** 把当前公共响应以「引用方式」挂载为所选接口的响应示例（公共响应修改后自动同步）。 */
  async function mountToInterfaces() {
    const pid = app.activeProjectId;
    if (!pid || !selected || kind !== "responses" || mountBusy || mountIds.length === 0) return;
    const cr = selected as CommonResponse;
    mountBusy = true;
    error = null;
    let ok = 0;
    try {
      for (const id of mountIds) {
        await api.saveResponseExample({
          id: "",
          projectId: pid,
          interfaceId: id,
          name: cr.name,
          statusCode: cr.statusCode,
          contentType: cr.contentType,
          body: cr.body,
          commonRef: cr.id,
          createdAt: 0,
          updatedAt: 0,
        });
        ok += 1;
      }
      app.toast(`已引用挂载到 ${ok} 个接口（公共响应修改后自动同步）`, "ok");
      mountIds = [];
      void loadRefs(cr.id);
    } catch (e) {
      error = "挂载失败：" + errorText(e);
    } finally {
      mountBusy = false;
    }
  }

  async function remove() {
    if (!selected || saving) return;
    saving = true;
    error = null;
    try {
      if (kind === "models") {
        await api.deleteDataModel(selected.id);
        await app.refreshModelCascadeInUi();
      } else {
        await api.deleteCommonResponse(selected.id);
        await app.loadDocsData();
      }
      app.toast(kind === "models" ? "数据模型已删除" : "公共响应已删除（引用方保留当前报文为本地快照）", "ok");
      selectedId = null;
      refs = [];
      const first = (kind === "models" ? app.dataModels : app.commonResponses)[0];
      if (first) select(first.id);
    } catch (e) {
      error = "删除失败：" + errorText(e);
    } finally {
      saving = false;
    }
  }
</script>

<section class="mp">
  <header class="mp-head">
    <div class="mp-title">
      <div>
        <h3>数据模型与公共响应</h3>
        <span class="mp-sub">项目级 JSON Schema 与可复用的响应结构 · {app.activeProject?.name ?? "未选择项目"}</span>
      </div>
    </div>
    <div class="mp-tabs" role="tablist" aria-label="数据资产类型">
      <button class={["tab", { active: kind === "models" }]} role="tab" aria-selected={kind === "models"} onclick={() => switchKind("models")}>
        <Icon name="database" size={13} /> 数据模型 <span class="pill num">{models.length}</span>
      </button>
      <button class={["tab", { active: kind === "responses" }]} role="tab" aria-selected={kind === "responses"} onclick={() => switchKind("responses")}>
        <Icon name="doc" size={13} /> 公共响应 <span class="pill num">{responses.length}</span>
      </button>
    </div>
    <button class="btn btn-primary" onclick={startNew} disabled={!app.activeProjectId}>
      <Icon name="plus" size={14} /> {kind === "models" ? "新建模型" : "新建响应"}
    </button>
  </header>

  <div class="mp-body">
    <aside class="mp-list" aria-label="列表">
      {#if list.length === 0}
        <div class="empty">
          <span class="empty-ico"><Icon name={kind === "models" ? "database" : "doc"} size={18} /></span>
          <p>{kind === "models" ? "还没有数据模型" : "还没有公共响应"}</p>
          <span class="hint">点击右上角「{kind === "models" ? "新建模型" : "新建响应"}」创建。</span>
        </div>
      {:else}
        <ul>
          {#each list as item (item.id)}
            <li>
              <button
                class={["item", { active: !creating && item.id === selectedId }]}
                onclick={() => select(item.id)}
              >
                <span class="item-main">
                  <span class="item-name">{item.name}</span>
                  <span class="item-sub">{subOf(item)}</span>
                </span>
                <Icon name="chevronRight" size={13} />
              </button>
            </li>
          {/each}
        </ul>
      {/if}
    </aside>

    <section class="mp-editor">
      {#if !creating && !selected}
        <div class="empty tall">
          <span class="empty-ico"><Icon name="edit" size={18} /></span>
          <p>从左侧选择一项进行编辑</p>
          <span class="hint">或点击右上角新建一个{kind === "models" ? "数据模型" : "公共响应"}。</span>
        </div>
      {:else if kind === "models"}
        <header class="ed-head">
          <span class="tag accent">{creating ? "新建" : "编辑"}</span>
          <h4>{creating ? "新建数据模型" : selected?.name}</h4>
          <span class="grow"></span>
          {#if !creating && selected}
            <button class="btn btn-danger btn-sm" onclick={remove} disabled={saving}>
              <Icon name="trash" size={13} /> 删除
            </button>
          {/if}
          <button class="btn btn-primary btn-sm" onclick={save} disabled={saving}>
            <Icon name="save" size={13} /> {saving ? "保存中…" : "保存"}
          </button>
        </header>
        {#if error}<p class="err" role="alert"><Icon name="warning" size={13} /> {error}</p>{/if}
        <div class="field">
          <label for="mp-model-name">名称</label>
          <input id="mp-model-name" class="input" bind:value={mName} placeholder="如：User" spellcheck="false" />
        </div>
        <div class="field">
          <label for="mp-model-desc">说明</label>
          <input id="mp-model-desc" class="input" bind:value={mDesc} placeholder="用途说明（可选）" spellcheck="false" />
        </div>
        <div class="field grow">
          <label for="mp-model-schema">JSON Schema</label>
          <textarea id="mp-model-schema" class="input mono area" bind:value={mSchema} spellcheck="false"></textarea>
        </div>
      {:else}
        <header class="ed-head">
          <span class="tag accent">{creating ? "新建" : "编辑"}</span>
          <h4>{creating ? "新建公共响应" : selected?.name}</h4>
          <span class="grow"></span>
          {#if !creating && selected}
            <button class="btn btn-danger btn-sm" onclick={remove} disabled={saving}>
              <Icon name="trash" size={13} /> 删除
            </button>
          {/if}
          <button class="btn btn-primary btn-sm" onclick={save} disabled={saving}>
            <Icon name="save" size={13} /> {saving ? "保存中…" : "保存"}
          </button>
        </header>
        {#if error}<p class="err" role="alert"><Icon name="warning" size={13} /> {error}</p>{/if}
        <div class="field-row">
          <div class="field">
            <label for="mp-resp-name">名称</label>
            <input id="mp-resp-name" class="input" bind:value={rName} placeholder="如：通用分页响应" spellcheck="false" />
          </div>
          <div class="field narrow">
            <label for="mp-resp-status">状态码</label>
            <input id="mp-resp-status" class="input mono" type="number" min="100" max="599" bind:value={rStatus} />
          </div>
          <div class="field">
            <label for="mp-resp-type">Content-Type</label>
            <input id="mp-resp-type" class="input mono" bind:value={rType} placeholder="application/json" spellcheck="false" />
          </div>
        </div>
        <div class="field grow">
          <label for="mp-resp-body">响应体</label>
          <textarea id="mp-resp-body" class="input mono area" bind:value={rBody} spellcheck="false"></textarea>
        </div>
        {#if !creating && selected}
          {#if refs.length > 0}
            <div class="mount">
              <div class="mount-head">
                <Icon name="link" size={13} />
                <span>被引用的响应示例</span>
                <span class="hint">{refsBusy ? "加载中…" : `${refs.length} 个参考响应引用此公共响应，保存后自动同步状态码 / 报文`}</span>
              </div>
              <ul class="ref-usage">
                {#each refs as rf (rf.exampleId)}
                  <li title={`${rf.interfaceName || rf.interfaceId} · ${rf.exampleName}`}>
                    <Icon name="doc" size={11} />
                    <span class="truncate">{rf.interfaceName || rf.interfaceId}</span>
                    <span class="ru-ex">· {rf.exampleName}</span>
                  </li>
                {/each}
              </ul>
            </div>
          {/if}
          <div class="mount">
            <div class="mount-head">
              <Icon name="link" size={13} />
              <span>引用挂载到接口</span>
              <span class="hint">为所选接口创建引用此公共响应的响应示例（公共响应修改后自动同步）</span>
            </div>
            {#if app.interfaces.length === 0}
              <span class="hint">当前项目还没有接口。</span>
            {:else}
              <div class="mount-list">
                {#each app.interfaces as it (it.id)}
                  <label class="mount-row">
                    <input
                      type="checkbox"
                      checked={mountIds.includes(it.id)}
                      onchange={(e) => toggleMount(it.id, e.currentTarget.checked)}
                    />
                    <span class={["badge", methodSlug(it.method)]}>{it.method}</span>
                    <span class="truncate">{it.name}</span>
                  </label>
                {/each}
              </div>
              <div class="mount-foot">
                <button class="btn btn-subtle btn-sm" onclick={mountToInterfaces} disabled={mountBusy || mountIds.length === 0}>
                  <Icon name="link" size={13} /> {mountBusy ? "挂载中…" : `引用挂载到 ${mountIds.length} 个接口`}
                </button>
              </div>
            {/if}
          </div>
        {/if}
      {/if}
    </section>
  </div>
</section>

<style>
  .mp {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .mp-head {
    display: flex;
    align-items: center;
    gap: var(--sp-6);
    flex-wrap: wrap;
    padding: 10px 14px;
  }
  .mp-title {
    display: flex;
    align-items: center;
    gap: var(--sp-5);
    min-width: 0;
  }
  .mp-ico {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 34px;
    height: 34px;
    flex-shrink: 0;
    border-radius: var(--r-lg);
    background: var(--grad-soft);
    border: 1px solid var(--accent-border);
    color: var(--accent-ink);
  }
  .mp-title h3 {
    font-size: var(--text-md);
  }
  .mp-sub {
    font-size: var(--text-xs);
    color: var(--text-faint);
  }
  .mp-tabs {
    display: flex;
    align-items: center;
    gap: 2px;
    margin-left: auto;
    padding: 3px;
    border-radius: var(--r-lg);
    border: 1px solid var(--border);
    background: var(--surface-1);
  }
  .tab {
    display: inline-flex;
    align-items: center;
    gap: 6px;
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
  .mp-body {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: 300px minmax(0, 1fr);
    gap: 10px;
  }
  .mp-list {
    min-height: 0;
    overflow-y: auto;
    padding: 6px;
  }
  .mp-list ul {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .item {
    display: flex;
    align-items: center;
    gap: var(--sp-4);
    width: 100%;
    min-height: 44px;
    padding: 6px 10px;
    border: 1px solid transparent;
    border-radius: var(--r-md);
    background: transparent;
    color: var(--text-dim);
    text-align: left;
    cursor: pointer;
    transition: background var(--dur-1) var(--ease), border-color var(--dur-1) var(--ease), color var(--dur-1) var(--ease);
  }
  .item:hover {
    background: var(--hover);
    color: var(--text);
  }
  .item.active {
    background: rgba(var(--accent-rgb), 0.14);
    border-color: rgba(var(--accent-rgb), 0.3);
    color: var(--text-strong);
  }
  .item-main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .item-name {
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .item-sub {
    font-size: var(--text-xs);
    color: var(--text-faint);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .mp-editor {
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: var(--sp-5);
    padding: var(--sp-6) var(--sp-7);
    overflow-y: auto;
  }
  .ed-head {
    display: flex;
    align-items: center;
    gap: var(--sp-4);
    padding-bottom: var(--sp-4);
    border-bottom: 1px solid var(--divider);
  }
  .ed-head h4 {
    font-size: var(--text-md);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 5px;
    min-width: 0;
  }
  .field.grow {
    flex: 1;
    min-height: 160px;
  }
  .field.narrow {
    width: 120px;
    flex-shrink: 0;
  }
  .field-row {
    display: flex;
    align-items: flex-end;
    gap: var(--sp-5);
    flex-wrap: wrap;
  }
  .field-row .field {
    flex: 1;
    min-width: 160px;
  }
  .field-row .field.narrow {
    flex: 0 0 120px;
    min-width: 120px;
  }
  .field label {
    font-size: var(--text-xs);
    font-weight: var(--weight-medium);
    color: var(--text-dim);
  }
  .mount {
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
    padding: var(--sp-5);
    border: 1px solid var(--border);
    border-radius: var(--r-lg);
    background: var(--surface-1);
  }
  .mount-head {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: var(--text-sm);
    font-weight: var(--weight-semibold);
    color: var(--text-strong);
  }
  .mount-head .hint {
    font-weight: var(--weight-regular);
  }
  .mount-list {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));
    gap: 4px;
    max-height: 180px;
    overflow-y: auto;
  }
  .mount-row {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    padding: 5px 8px;
    border-radius: var(--r-sm);
    font-size: var(--text-xs);
    color: var(--text-dim);
    cursor: pointer;
  }
  .mount-row:hover {
    background: var(--hover);
    color: var(--text);
  }
  .mount-foot {
    display: flex;
    justify-content: flex-end;
  }
  .mount-head {
    flex-wrap: wrap;
  }
  .ref-usage {
    display: flex;
    flex-direction: column;
    gap: 3px;
    margin: 0;
    padding: 0;
    list-style: none;
    max-height: 120px;
    overflow-y: auto;
  }
  .ref-usage li {
    display: flex;
    align-items: center;
    gap: 5px;
    font-size: var(--text-xs);
    color: var(--text-dim);
  }
  .ref-usage .truncate {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .ru-ex {
    flex-shrink: 0;
    color: var(--text-faint);
  }
  .badge {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 48px;
    height: 18px;
    flex-shrink: 0;
    border-radius: var(--r-xs);
    border: 1px solid var(--border);
    background: var(--surface-2);
    font-family: var(--mono);
    font-size: var(--text-2xs);
    font-weight: 700;
    letter-spacing: 0.04em;
  }
  .badge.m-get { background: rgba(52, 211, 153, 0.13); border-color: rgba(52, 211, 153, 0.3); }
  .badge.m-post { background: rgba(251, 191, 36, 0.13); border-color: rgba(251, 191, 36, 0.3); }
  .badge.m-put { background: rgba(56, 189, 248, 0.13); border-color: rgba(56, 189, 248, 0.3); }
  .badge.m-patch { background: rgba(192, 132, 252, 0.13); border-color: rgba(192, 132, 252, 0.3); }
  .badge.m-delete { background: rgba(251, 113, 133, 0.13); border-color: rgba(251, 113, 133, 0.3); }
  .area {
    flex: 1;
    min-height: 160px;
    line-height: var(--lh-base);
    resize: none;
  }
  .err {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    padding: 7px 10px;
    border-radius: var(--r-md);
    border: 1px solid rgba(251, 113, 133, 0.3);
    background: rgba(251, 113, 133, 0.08);
    color: var(--danger);
    font-size: var(--text-xs);
  }
  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    padding: 30px 12px;
    text-align: center;
  }
  .empty.tall {
    flex: 1;
    justify-content: center;
  }
  .empty-ico {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 40px;
    height: 40px;
    border-radius: var(--r-lg);
    background: var(--surface-2);
    color: var(--text-faint);
  }
  .empty p {
    margin: 4px 0 0;
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
  }

  /* ---------- workbench refinement overrides ---------- */
  .mp {
    gap: 0;
    background: var(--panel);
  }
  .mp-head {
    flex-wrap: nowrap;
    border: 0;
    border-bottom: 1px solid var(--border);
    border-radius: 0;
    background: transparent;
    padding: 10px 16px;
  }
  .mp-sub {
    color: var(--text-faint);
  }
  .mp-tabs {
    border: 0;
    background: var(--surface-1);
    border-radius: var(--r-md);
    padding: 2px;
  }
  .tab {
    height: 26px;
  }
  .tab.active {
    background: var(--panel);
    color: var(--text-strong);
    box-shadow: 0 1px 2px rgba(0, 0, 0, 0.12);
  }
  .mp-body {
    gap: 0;
    grid-template-columns: 258px minmax(0, 1fr);
  }
  .mp-list {
    border: 0;
    border-right: 1px solid var(--border);
    border-radius: 0;
    background: var(--panel-inset);
    padding: 8px;
  }
  .item {
    min-height: 42px;
    border-color: transparent;
  }
  .item.active {
    background: var(--accent-soft);
    border-color: transparent;
  }
  .mp-editor {
    border: 0;
    border-radius: 0;
    background: var(--panel);
    padding: 14px 18px;
  }
  .ed-head {
    margin-bottom: 4px;
  }
</style>

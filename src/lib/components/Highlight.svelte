<script lang="ts">
  interface Props {
    text: string;
    query?: string;
  }
  let { text, query = "" }: Props = $props();

  type Part = { t: string; hit: boolean };

  const parts = $derived.by((): Part[] => {
    const src = text ?? "";
    const q = (query ?? "").trim();
    if (!q) return [{ t: src, hit: false }];
    const lower = src.toLowerCase();
    const ql = q.toLowerCase();
    let from = 0;
    let idx = lower.indexOf(ql, from);
    if (idx < 0) return [{ t: src, hit: false }];
    const out: Part[] = [];
    while (idx >= 0) {
      if (idx > from) out.push({ t: src.slice(from, idx), hit: false });
      out.push({ t: src.slice(idx, idx + q.length), hit: true });
      from = idx + q.length;
      idx = lower.indexOf(ql, from);
    }
    if (from < src.length) out.push({ t: src.slice(from), hit: false });
    return out;
  });
</script>

<span class="hl">{#each parts as p, i (i)}{#if p.hit}<mark>{p.t}</mark>{:else}{p.t}{/if}{/each}</span>

<style>
  .hl {
    min-width: 0;
  }
  mark {
    padding: 0 2px;
    margin: 0 -0.5px;
    border-radius: 4px;
    background: rgba(251, 191, 36, 0.22);
    color: var(--syn-escape);
    box-shadow: inset 0 0 0 1px rgba(251, 191, 36, 0.3);
    box-decoration-break: clone;
    -webkit-box-decoration-break: clone;
  }
</style>

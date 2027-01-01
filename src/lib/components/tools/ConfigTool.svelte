<script lang="ts">
  import type { ToolId } from "../../toolkit/catalog";
  import DualToolLayout from "./DualToolLayout.svelte";
  import Select from "../Select.svelte";
  import { getToolState } from "./toolState.svelte";
  import { queryToJson, jsonToQuery, convertHeaders, propsToYaml, yamlToProps } from "../../toolkit/textTools";

  let { toolId }: { toolId: ToolId } = $props();

  type QhMode = "q2j" | "j2q" | "h2json" | "h2curl" | "h2md" | "h2raw";
  const qh = getToolState("cfg-query-header", () => ({
    input: "", mode: "q2j" as QhMode, encodeQuery: true,
  }));
  const py = getToolState("cfg-props-yaml", () => ({
    input: "", toYaml: true, inferType: true,
  }));

  const qhRes = $derived.by(() => {
    if (qh.mode === "q2j") return queryToJson(qh.input);
    if (qh.mode === "j2q") return jsonToQuery(qh.input, qh.encodeQuery);
    if (qh.mode === "h2json") return convertHeaders(qh.input, "json");
    if (qh.mode === "h2curl") return convertHeaders(qh.input, "curl");
    if (qh.mode === "h2md") return convertHeaders(qh.input, "markdown");
    return convertHeaders(qh.input, "raw");
  });

  const pyRes = $derived(py.toYaml ? propsToYaml(py.input, py.inferType) : yamlToProps(py.input));

  const QH_SAMPLES: Record<QhMode, string> = {
    q2j: "https://api.example.com/order/search?status=PAID&tag=promo&tag=vip&keyword=%E8%93%9D%E7%89%99%E8%80%B3%E6%9C%BA",
    j2q: JSON.stringify({ status: "PAID", page: 1, size: 20, filter: { channel: "APP", paid: true }, tags: ["vip", "new"] }, null, 2),
    h2json: "POST /api/v1/orders HTTP/1.1\nHost: api.example.com\nAuthorization: Bearer eyJhbGciOiJIUzI1NiJ9.xxx\nContent-Type: application/json\nX-Tenant-Id: 1001\nX-Request-Id: trc-8f2c91ab",
    h2curl: "Host: api.example.com\nContent-Type: application/json\nCookie: SESSION=abcdef123456; theme=dark",
    h2md: "Content-Type: application/json\nAuthorization: Bearer <token>\nX-App-Version: 2.3.1",
    h2raw: "curl -X POST 'https://api.example.com/order' -H 'Content-Type: application/json' -H 'Authorization: Bearer abc.def' -d '{}'",
  };

  const PY_PROPS_SAMPLE = `# SpringBoot 应用配置
server.port=8912
spring.application.name=order-service
spring.datasource.url=jdbc:mysql://127.0.0.1:3306/trade?useSSL=false&characterEncoding=utf8
spring.datasource.hikari.maximum-pool-size=20
mybatis.mapper-locations=classpath*:mapper/**/*.xml
feature.flags.enableAudit=true
feature.flags.maxRetry=3
feature.version=00123
instances[0].ip=10.20.1.11
instances[0].role=master
instances[1].ip=10.20.1.12
instances[1].role=slave`;

  const PY_YAML_SAMPLE = `server:
  port: 8912
  servlet:
    context-path: /order-api
spring:
  application:
    name: order-service
  datasource:
    url: jdbc:mysql://127.0.0.1:3306/trade?useSSL=false
    hikari:
      maximum-pool-size: 20
mybatis:
  mapper-locations: classpath*:mapper/**/*.xml
feature:
  flags:
    enableAudit: true
    maxRetry: 3
instances:
  - ip: 10.20.1.11
    role: master
  - ip: 10.20.1.12
    role: slave`;
</script>

{#if toolId === "query-header"}
  <DualToolLayout
    inputValue={qh.input}
    outputValue={qhRes.output}
    onInput={(v) => (qh.input = v)}
    inputTitle={qh.mode === "q2j" ? "URL 或 QueryString" : qh.mode === "j2q" ? "JSON 对象" : "原始请求头 / cURL -H 文本"}
    outputTitle="转换结果"
    note={qh.input.trim() ? qhRes.note : ""}
    error={qhRes.error}
    sample={QH_SAMPLES[qh.mode]}
    showSwap={false}
    onSwap={() => {
      qh.input = qhRes.output;
      const reverseMap: Record<QhMode, QhMode> = { q2j: "j2q", j2q: "q2j", h2json: "h2json", h2curl: "h2raw", h2md: "h2raw", h2raw: "h2raw" };
      qh.mode = reverseMap[qh.mode];
    }}
  >
    {#snippet options()}
      <Select
        value={qh.mode}
        options={[
          { value: "q2j", label: "URL / QueryString → JSON 对象" },
          { value: "j2q", label: "JSON 对象 → URL 查询参数" },
          { value: "h2json", label: "HTTP 请求头 → JSON" },
          { value: "h2curl", label: "HTTP 请求头 → cURL -H 参数" },
          { value: "h2md", label: "HTTP 请求头 → Markdown 文档表格" },
          { value: "h2raw", label: "cURL / 混杂文本 → 整理标准 Key: Value" },
        ]}
        onchange={(v) => (qh.mode = v as QhMode)}
        width="275px"
        size="sm"
        searchable={false}
        ariaLabel="转换模式"
      />
      {#if qh.mode === "j2q"}
        <label class="opt-check"><input type="checkbox" bind:checked={qh.encodeQuery} /> 值进行 URL 编码</label>
      {:else if qh.mode === "q2j"}
        <span class="opt-hint">自动提取完整 URL 中 ? 后的参数，同名参数合并为数组</span>
      {:else}
        <span class="opt-hint">支持直接粘贴原始报文头、cURL 命令或带冒号的 Header 行</span>
      {/if}
    {/snippet}
  </DualToolLayout>
{:else if toolId === "props-yaml"}
  <DualToolLayout
    inputValue={py.input}
    outputValue={pyRes.output}
    onInput={(v) => (py.input = v)}
    inputTitle={py.toYaml ? "application.properties" : "application.yml (YAML)"}
    outputTitle={py.toYaml ? "生成 YAML 配置" : "展开为 Properties 配置"}
    note={py.input.trim() ? pyRes.note : ""}
    error={pyRes.error}
    sample={py.toYaml ? PY_PROPS_SAMPLE : PY_YAML_SAMPLE}
    onSwap={() => {
      py.input = pyRes.output;
      py.toYaml = !py.toYaml;
    }}
    swapLabel="反向转换"
  >
    {#snippet options()}
      <div class="seg">
        <button type="button" class={{ active: py.toYaml }} onclick={() => (py.toYaml = true)}>Properties → YAML</button>
        <button type="button" class={{ active: !py.toYaml }} onclick={() => (py.toYaml = false)}>YAML → Properties</button>
      </div>
      {#if py.toYaml}
        <label class="opt-check"><input type="checkbox" bind:checked={py.inferType} /> 数字/布尔自动推断类型（前导零编号仍保留字符串）</label>
      {:else}
        <span class="opt-hint">支持嵌套对象、数组元素与多行文本块，数组下标展开为 key[index] 形式</span>
      {/if}
    {/snippet}
  </DualToolLayout>
{/if}

<style>
  .opt-check { display: inline-flex; align-items: center; gap: 5px; font-size: var(--text-xs); color: var(--text-dim); cursor: pointer; }
  .opt-check input { accent-color: var(--accent); margin: 0; }
  .opt-hint { font-size: 11.5px; color: var(--text-faint); }
</style>

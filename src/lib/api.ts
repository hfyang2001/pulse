import { invoke } from "@tauri-apps/api/core";
import type {
  ApiSpec,
  AppSettings,
  AssertionResult,
  BackupEntry,
  BlobChunk,
  CaseRunResult,
  CommonResponse,
  CommonResponseRefItem,
  CommonScript,
  Cookie,
  DataInfo,
  DataModel,
  ModelReferenceItem,
  Environment,
  EnvStack,
  EnvVarPreviewRow,
  ExtSettings,
  ExtractResult,
  Favorite,
  Folder,
  FolderConfig,
  FolderDeleteResult,
  FullBackupManifest,
  HistoryItem,
  HistoryPage,
  HistoryQuery,
  ImportResult,
  InterfaceChange,
  InterfaceScripts,
  NodeStatus,
  JsonNode,
  JsonSearchHit,
  MockLogEntry,
  MockRule,
  MockServerStatus,
  ParsedCurl,
  Project,
  ProjectCommon,
  RealtimeRequest,
  ProjectTree,
  ProjectUpdate,
  RequestPayload,
  ResponseExample,
  ResponsePayload,
  RunCollectionPayload,
  RunImportResult,
  RunItemDetail,
  RunItemResult,
  RunPlanPayload,
  RunReportDetail,
  RunSummary,
  SelfTestImportResult,
  SelfTestItem,
  SelfTestReport,
  GitRepoInfo,
  SaveResponseBodyPayload,
  SchemaCheckResult,
  SyncCaseOptions,
  SyncCaseResult,
  Schedule,
  Scenario,
  SearchHit,
  TestCase,
  TestDataset,
  Variable,
} from "./types";

export function errorText(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  try {
    return JSON.stringify(e);
  } catch {
    return String(e);
  }
}

export const api = {
  // projects
  listProjects: () => invoke<Project[]>("list_projects"),
  createProject: (name: string) => invoke<Project>("create_project", { name }),
  deleteProject: (id: string) => invoke<void>("delete_project", { id }),
  updateProject: (update: ProjectUpdate) => invoke<Project>("update_project", { update }),

  // folders & project tree
  listTree: (projectId: string) => invoke<ProjectTree>("list_tree", { projectId }),
  saveFolder: (folder: Folder) => invoke<Folder>("save_folder", { folder }),
  deleteFolder: (id: string, deleteInterfaces = false) =>
    invoke<FolderDeleteResult>("delete_folder", { id, deleteInterfaces }),
  reorderNodes: (projectId: string, parentId: string | null, folders: string[], interfaces: string[]) =>
    invoke<void>("reorder_nodes", { projectId, parentId, folders, interfaces }),

  // interfaces
  listInterfaces: (projectId: string) => invoke<ApiSpec[]>("list_interfaces", { projectId }),
  saveInterface: (spec: ApiSpec) => invoke<ApiSpec>("save_interface", { spec }),
  deleteInterface: (id: string) => invoke<void>("delete_interface", { id }),
  moveInterface: (id: string, folderId: string | null) => invoke<void>("move_interface", { id, folderId }),
  duplicateInterface: (id: string) => invoke<ApiSpec>("duplicate_interface", { id }),
  listInterfaceChanges: (projectId: string, interfaceId?: string | null, limit = 100) =>
    invoke<InterfaceChange[]>("list_interface_changes", { projectId, interfaceId: interfaceId || null, limit }),

  // global search (Rust-side index)
  searchInterfaces: (projectId: string, query: string, limit = 50) =>
    invoke<SearchHit[]>("search_interfaces", { projectId, query, limit }),

  // environments
  listEnvironments: (projectId: string) => invoke<Environment[]>("list_environments", { projectId }),
  saveEnvironment: (env: Environment) => invoke<Environment>("save_environment", { env }),
  deleteEnvironment: (id: string) => invoke<void>("delete_environment", { id }),
  resolveRequestUrl: (url: string, projectId: string | null, envId: string | null, interfaceId: string | null = null, baseUrlOverride: string | null = null) =>
    invoke<string>("resolve_request_url", { url, projectId, envId, interfaceId, baseUrlOverride }),
  getEnvStack: (projectId: string) => invoke<EnvStack>("get_env_stack", { projectId }),
  saveEnvStack: (projectId: string, stack: EnvStack) => invoke<EnvStack>("save_env_stack", { projectId, stack }),
  previewEnvStack: (projectId: string, envId: string | null, stack: EnvStack) =>
    invoke<EnvVarPreviewRow[]>("preview_env_stack", { projectId, envId, stack }),

  // cookies
  listCookies: (projectId: string) => invoke<Cookie[]>("list_cookies", { projectId }),
  saveCookie: (cookie: Cookie) => invoke<Cookie>("save_cookie", { cookie }),
  deleteCookie: (id: string) => invoke<void>("delete_cookie", { id }),
  clearCookies: (projectId: string) => invoke<number>("clear_cookies", { projectId }),

  // requests
  sendRequest: (payload: RequestPayload) => invoke<ResponsePayload>("send_request", { payload }),
  cancelRequest: (requestId: string) => invoke<boolean>("cancel_request", { requestId }),
  clearOAuthTokens: (envId?: string | null) => invoke<number>("clear_oauth_tokens", { envId: envId ?? null }),
  buildCurl: (payload: RequestPayload) => invoke<string>("build_curl", { payload }),
  buildCode: (payload: RequestPayload, lang: string) => invoke<string>("build_code", { payload, lang }),
  saveResponseBody: (payload: SaveResponseBodyPayload) =>
    invoke<string>("save_response_body", {
      path: payload.path,
      bodyRef: payload.bodyRef ?? null,
      bodyText: payload.bodyText ?? null,
      bodyB64: payload.bodyB64 ?? null,
    }),
  blobBase64: (bodyRef: string, maxBytes?: number | null) =>
    invoke<string>("blob_base64", { bodyRef, maxBytes: maxBytes ?? null }),

  // settings
  getBackgroundLowMemory: () => invoke<boolean>("get_background_low_memory"),
  setBackgroundLowMemory: (enabled: boolean) => invoke<boolean>("set_background_low_memory", { enabled }),
  releaseUiMemory: () => invoke<boolean>("release_ui_memory"),
  getSettings: () => invoke<AppSettings>("get_settings"),
  saveSettings: (settings: AppSettings) => invoke<AppSettings>("save_settings", { settings }),

  // json engine (Rust side)
  jsonRoot: (docId: string) => invoke<JsonNode[]>("json_root", { docId }),
  jsonChildren: (docId: string, parentId: number) => invoke<JsonNode[]>("json_children", { docId, parentId }),
  formatJson: (text: string, indent = 2) => invoke<string>("format_json", { text, indent }),
  searchJsonDoc: (docId: string, keyword: string) =>
    invoke<JsonSearchHit[]>("search_json_doc", { docId, keyword }),
  readBlob: (bodyRef: string, offset: number, limit = 512 * 1024) =>
    invoke<BlobChunk>("read_blob", { bodyRef, offset, limit }),

  // history
  listHistory: (projectId: string | null, limit = 200) => invoke<HistoryItem[]>("list_history", { projectId, limit }),
  listHistoryPage: (filter: HistoryQuery) => invoke<HistoryPage>("list_history_page", { filter }),
  clearHistoryFiltered: (filter: HistoryQuery) => invoke<number>("clear_history_filtered", { filter }),
  deleteHistoryItem: (id: string) => invoke<void>("delete_history_item", { id }),
  clearHistory: (projectId: string | null) => invoke<number>("clear_history", { projectId }),

  // favorites (P1-5)
  listFavorites: (projectId: string) => invoke<Favorite[]>("list_favorites", { projectId }),
  saveFavorite: (favorite: Favorite) => invoke<Favorite>("save_favorite", { favorite }),
  deleteFavorite: (id: string) => invoke<void>("delete_favorite", { id }),

  // folder auth & script inheritance (P1-3)
  getFolderConfig: (folderId: string) => invoke<FolderConfig>("get_folder_config", { folderId }),
  saveFolderConfig: (config: FolderConfig) => invoke<FolderConfig>("save_folder_config", { config }),

  // popout window (P2-2 多窗口 / 标签拖出)
  openPopoutWindow: (tabKey: string, projectId: string) =>
    invoke<string>("open_popout_window", { tabKey, projectId }),

  // realtime SSE / WebSocket (P1-2)
  startRealtime: (request: RealtimeRequest) => invoke<string>("start_realtime", { request }),
  stopRealtime: (connectionId: string) => invoke<void>("stop_realtime", { connectionId }),
  sendRealtimeMessage: (connectionId: string, text: string) =>
    invoke<void>("send_realtime_message", { connectionId, text }),

  // batch runner
  runCollection: (payload: RunCollectionPayload) => invoke<RunItemResult[]>("run_collection", { payload }),

  // .pulse package
  exportPulse: (projectId: string, path: string, password?: string | null, includeSecrets = false) =>
    invoke<string>("export_pulse", { projectId, path, password: password ?? null, includeSecrets }),
  importPulse: (path: string, password?: string | null) =>
    invoke<Project>("import_pulse", { path, password: password ?? null }),

  // ===================== Phase C =====================
  listVariables: (projectId: string) => invoke<Variable[]>("list_variables", { projectId }),
  saveVariable: (variable: Variable) => invoke<Variable>("save_variable", { variable }),
  deleteVariable: (id: string) => invoke<void>("delete_variable", { id }),
  listProjectCommon: (projectId: string) => invoke<ProjectCommon>("list_project_common", { projectId }),
  saveProjectCommon: (common: ProjectCommon) => invoke<ProjectCommon>("save_project_common", { common }),

  listDataModels: (projectId: string) => invoke<DataModel[]>("list_data_models", { projectId }),
  saveDataModel: (model: DataModel) => invoke<DataModel>("save_data_model", { model }),
  deleteDataModel: (id: string) => invoke<void>("delete_data_model", { id }),
  listModelReferences: (projectId: string, modelId: string) =>
    invoke<ModelReferenceItem[]>("list_model_references", { projectId, modelId }),
  listCommonResponses: (projectId: string) => invoke<CommonResponse[]>("list_common_responses", { projectId }),
  saveCommonResponse: (resp: CommonResponse) => invoke<CommonResponse>("save_common_response", { resp }),
  deleteCommonResponse: (id: string) => invoke<void>("delete_common_response", { id }),
  listCommonResponseRefs: (projectId: string, commonId: string) =>
    invoke<CommonResponseRefItem[]>("list_common_response_refs", { projectId, commonId }),
  listResponseExamples: (interfaceId: string) => invoke<ResponseExample[]>("list_response_examples", { interfaceId }),
  saveResponseExample: (example: ResponseExample) => invoke<ResponseExample>("save_response_example", { example }),
  deleteResponseExample: (id: string) => invoke<void>("delete_response_example", { id }),
  validateJsonSchema: (schema: string, body: string) =>
    invoke<SchemaCheckResult>("validate_json_schema", { schema, body }),

  getExtSettings: () => invoke<ExtSettings>("get_ext_settings"),
  saveExtSettings: (settings: ExtSettings) => invoke<ExtSettings>("save_ext_settings", { settings }),
  backupDatabase: (targetPath: string) => invoke<string>("backup_database", { targetPath }),
  getDataInfo: () => invoke<DataInfo>("get_data_info"),
  // backup restore & full migration (P0-2)
  listBackups: () => invoke<BackupEntry[]>("list_backups"),
  restoreDatabase: (path: string) => invoke<string>("restore_database", { path }),
  relaunchApp: () => invoke<void>("relaunch_app"),
  exportFullBackup: (targetDir: string, includeHistory = true) =>
    invoke<FullBackupManifest>("export_full_backup", { targetDir, includeHistory }),
  importFullBackup: (sourceDir: string) => invoke<FullBackupManifest>("import_full_backup", { sourceDir }),

  parseCurl: (content: string) => invoke<ParsedCurl>("parse_curl", { content }),
  importData: (projectId: string, format: string, content: string, conflict = "skip") =>
    invoke<ImportResult>("import_data", { projectId, format, content, conflict }),
  exportData: (
    projectId: string,
    format: string,
    targetPath: string,
    scope?: { folderId?: string | null; interfaceIds?: string[] | null },
  ) =>
    invoke<string>("export_data", {
      projectId,
      format,
      targetPath,
      folderId: scope?.folderId ?? null,
      interfaceIds: scope?.interfaceIds ?? null,
    }),

  // ===================== Phase D =====================
  getInterfaceScripts: (interfaceId: string) => invoke<InterfaceScripts>("get_interface_scripts", { interfaceId }),
  getNodeStatus: () => invoke<NodeStatus>("get_node_status"),
  setNodeExecutablePath: (path: string) => invoke<NodeStatus>("set_node_executable_path", { path }),
  saveInterfaceScripts: (scripts: InterfaceScripts) => invoke<InterfaceScripts>("save_interface_scripts", { scripts }),

  listCases: (interfaceId: string) => invoke<TestCase[]>("list_cases", { interfaceId }),
  saveCase: (testCase: TestCase) => invoke<TestCase>("save_case", { case: testCase }),
  syncCaseFromInterface: (testCase: TestCase, options?: SyncCaseOptions, interfaceSpec?: ApiSpec | null) =>
    invoke<SyncCaseResult>("sync_case_from_interface", {
      case: testCase,
      options: options ?? null,
      interfaceSpec: interfaceSpec ?? null,
    }),
  deleteCase: (id: string) => invoke<void>("delete_case", { id }),
  runCase: (caseId: string, envId?: string | null) => invoke<CaseRunResult>("run_case", { caseId, envId: envId ?? null }),
  listSelftestReports: (projectId: string) => invoke<SelfTestReport[]>("list_selftest_reports", { projectId }),
  saveSelftestReport: (report: SelfTestReport) => invoke<SelfTestReport>("save_selftest_report", { report }),
  deleteSelftestReport: (id: string) => invoke<void>("delete_selftest_report", { id }),
  listSelftestItems: (reportId: string) => invoke<SelfTestItem[]>("list_selftest_items", { reportId }),
  saveSelftestItem: (item: SelfTestItem) => invoke<SelfTestItem>("save_selftest_item", { item }),
  deleteSelftestItem: (id: string) => invoke<void>("delete_selftest_item", { id }),
  saveSelftestImage: (dataBase64: string, ext: string) => invoke<string>("save_selftest_image", { dataBase64, ext }),
  getSelftestImage: (fileName: string) => invoke<string>("get_selftest_image", { fileName }),
  exportSelftestHtml: (reportId: string, path: string) => invoke<string>("export_selftest_html", { reportId, path }),
  exportSelftestCsv: (reportId: string, path: string) => invoke<string>("export_selftest_csv", { reportId, path }),
  importSelftestFromRun: (reportId: string, runId: string, onlyFailed: boolean, skipExisting: boolean) =>
    invoke<RunImportResult>("import_selftest_from_run", { reportId, runId, onlyFailed, skipExisting }),
  importSelftestReport: (projectId: string, path: string) =>
    invoke<SelfTestImportResult>("import_selftest_report", { projectId, path }),
  readSelftestGitInfo: (repoPath: string) => invoke<GitRepoInfo>("read_selftest_git_info", { repoPath }),
  runTestPlan: (payload: RunPlanPayload) => invoke<RunReportDetail>("run_test_plan", { payload }),
  listRuns: (projectId: string, limit = 50) => invoke<RunSummary[]>("list_runs", { projectId, limit }),
  getRun: (runId: string) => invoke<RunReportDetail>("get_run", { runId }),
  deleteRun: (id: string) => invoke<void>("delete_run", { id }),
  exportRunJson: (runId: string, path: string) => invoke<string>("export_run_json", { runId, path }),

  listMockRules: (projectId: string) => invoke<MockRule[]>("list_mock_rules", { projectId }),
  saveMockRule: (rule: MockRule) => invoke<MockRule>("save_mock_rule", { rule }),
  deleteMockRule: (id: string) => invoke<void>("delete_mock_rule", { id }),
  startMockServer: (projectId: string, port: number) => invoke<MockServerStatus>("start_mock_server", { projectId, port }),
  stopMockServer: () => invoke<MockServerStatus>("stop_mock_server"),
  getMockStatus: () => invoke<MockServerStatus>("get_mock_status"),
  listMockLogs: (limit = 100) => invoke<MockLogEntry[]>("list_mock_logs", { limit }),
  previewMockRule: (rule: MockRule, count = 3) => invoke<string[]>("preview_mock_rule", { rule, count }),

  // ===================== 第 4 步：测试深度 =====================
  listProjectCases: (projectId: string) => invoke<TestCase[]>("list_project_cases", { projectId }),
  exportRunJunit: (runId: string, path: string) => invoke<string>("export_run_junit", { runId, path }),

  listScenarios: (projectId: string) => invoke<Scenario[]>("list_scenarios", { projectId }),
  saveScenario: (scenario: Scenario) => invoke<Scenario>("save_scenario", { scenario }),
  deleteScenario: (id: string) => invoke<void>("delete_scenario", { id }),
  runScenario: (scenarioId: string, envId?: string | null, datasetId?: string | null) =>
    invoke<RunReportDetail>("run_scenario", { scenarioId, envId: envId ?? null, datasetId: datasetId ?? null }),

  listDatasets: (projectId: string) => invoke<TestDataset[]>("list_datasets", { projectId }),
  saveDataset: (dataset: TestDataset) => invoke<TestDataset>("save_dataset", { dataset }),
  deleteDataset: (id: string) => invoke<void>("delete_dataset", { id }),

  listSchedules: (projectId: string) => invoke<Schedule[]>("list_schedules", { projectId }),
  saveSchedule: (schedule: Schedule) => invoke<Schedule>("save_schedule", { schedule }),
  deleteSchedule: (id: string) => invoke<void>("delete_schedule", { id }),

  listCommonScripts: (projectId: string) => invoke<CommonScript[]>("list_common_scripts", { projectId }),
  saveCommonScript: (script: CommonScript) => invoke<CommonScript>("save_common_script", { script }),
  deleteCommonScript: (id: string) => invoke<void>("delete_common_script", { id }),
};

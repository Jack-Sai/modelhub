export type Theme = "light" | "dark" | "system";

/** activate_and_show 的返回值：自定义覆盖式标题栏或回退原生标题栏。 */
export type WindowMode = "custom" | "native";

export interface Settings {
  llamaServerDir: string;
  modelRootDir: string;
  portRangeStart: number;
  portRangeEnd: number;
  theme: Theme;
  autoScan: boolean;
}

export interface GpuInfo {
  name: string;
  driverVersion: string;
  cudaVersion: string | null;
  totalVramBytes: number;
  freeVramBytes: number;
}

export interface GpuSnapshot {
  gpu: GpuInfo | null;
  gpuCount: number;
  gpuError: string | null;
}

export interface SystemInfo {
  gpu: GpuInfo | null;
  gpuCount: number;
  gpuError: string | null;
  totalRamBytes: number;
  cpuLogicalCores: number;
}

export type ServiceState = "starting" | "running" | "stopping" | "error" | "stopped";

export interface ServiceStatePayload {
  service_id: number;
  state: ServiceState;
  port?: number;
  pid?: number;
  error?: string;
}

export interface ServiceLogPayload {
  service_id: number;
  lines: string[];
}

export interface ServiceConfigSummary {
  configName: string | null;
  host: string;
  ctxSize: number;
  nGpuLayers: number;
  flashAttn: string;
  cacheTypeK: string;
  cacheTypeV: string;
}

export interface ServiceSnapshot {
  id: number;
  modelId: number;
  configId: number | null;
  port: number | null;
  pid: number | null;
  state: ServiceState;
  logPath: string | null;
  startedAt: number | null;
  stoppedAt: number | null;
  error: string | null;
  modelName: string | null;
  config: ServiceConfigSummary | null;
}

export interface RiskInfo {
  requiredVramBytes: number;
  freeVramBytes: number;
  safetyMarginBytes: number;
  totalVramBytes: number;
}

export type StartServiceOutcome =
  | { status: "started"; service: ServiceSnapshot }
  | { status: "riskBlocked"; risk: RiskInfo };

export type ModelSort = "name" | "size" | "lastUsed";
export type SortOrder = "asc" | "desc";
export type ModelStatus = "idle" | "starting" | "running" | "stopping" | "error" | "stopped";

export interface ListModelsOptions {
  query: string;
  sort: ModelSort;
  order: SortOrder;
}

export interface ModelItem {
  id: number;
  name: string;
  filePath: string;
  fileSizeBytes: number;
  quantType: string | null;
  paramSizeB: number | null;
  paramSizeEstimated: boolean;
  contextLength: number | null;
  architecture: string | null;
  blockCount: number | null;
  embeddingLength: number | null;
  estimatedVramBytes: number | null;
  lastUsedAt: number | null;
  createdAt: number;
  status: ModelStatus;
}

export type FlashAttn = "on" | "off" | "auto";

export interface ConfigParams {
  ctxSize: number;
  nGpuLayers: number;
  host: string;
  port: number | null;
  parallel: number;
  flashAttn: FlashAttn;
  topP: number;
  cacheTypeK: string;
  cacheTypeV: string;
  specType: string | null;
  specDraftNMax: number | null;
  advancedArgs: string[];
}

export interface ConfigRecord {
  id: number;
  modelId: number;
  name: string;
  isDefault: boolean;
  params: ConfigParams;
  createdAt: number;
}

export interface SaveConfigInput {
  id?: number | null;
  modelId: number;
  name: string;
  isDefault: boolean;
  params?: ConfigParams | null;
}

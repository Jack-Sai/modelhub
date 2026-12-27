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

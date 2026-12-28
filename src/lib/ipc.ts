import { call } from "@/lib/tauri";
import type {
  ConfigRecord,
  ListModelsOptions,
  ModelItem,
  SaveConfigInput,
  Settings,
  SystemInfo,
  WindowMode,
} from "@/lib/types";

/** 与 Rust 端 invoke_handler 注册名一一对应。 */
export const COMMANDS = {
  getSettings: "get_settings",
  updateSettings: "update_settings",
  getSystemInfo: "get_system_info",
  activateAndShow: "activate_and_show",
  scanModels: "scan_models",
  addModelFile: "add_model_file",
  listModels: "list_models",
  listConfigs: "list_configs",
  saveConfig: "save_config",
  deleteConfig: "delete_config",
  cloneConfig: "clone_config",
} as const;

export const EVENTS = {
  serviceState: "service://state",
  serviceLog: "service://log",
  gpuUpdated: "gpu://updated",
  modelsChanged: "models://changed",
} as const;

export const DEFAULT_LIST_OPTIONS: ListModelsOptions = {
  query: "",
  sort: "name",
  order: "asc",
};

export function getSettings(): Promise<Settings> {
  return call<Settings>(COMMANDS.getSettings);
}

export function updateSettings(settings: Settings): Promise<Settings> {
  return call<Settings>(COMMANDS.updateSettings, { settings });
}

export function getSystemInfo(): Promise<SystemInfo> {
  return call<SystemInfo>(COMMANDS.getSystemInfo);
}

export function activateAndShow(): Promise<WindowMode> {
  return call<WindowMode>(COMMANDS.activateAndShow);
}

export function scanModels(rootDir: string): Promise<ModelItem[]> {
  return call<ModelItem[]>(COMMANDS.scanModels, { rootDir });
}

export function addModelFile(path: string): Promise<ModelItem> {
  return call<ModelItem>(COMMANDS.addModelFile, { path });
}

export function listModels(
  options: ListModelsOptions = DEFAULT_LIST_OPTIONS,
): Promise<ModelItem[]> {
  return call<ModelItem[]>(COMMANDS.listModels, { options });
}

export function listConfigs(modelId: number): Promise<ConfigRecord[]> {
  return call<ConfigRecord[]>(COMMANDS.listConfigs, { modelId });
}

export function saveConfig(config: SaveConfigInput): Promise<number> {
  return call<number>(COMMANDS.saveConfig, { config });
}

export function deleteConfig(configId: number): Promise<void> {
  return call<void>(COMMANDS.deleteConfig, { configId });
}

export function cloneConfig(configId: number, newName: string): Promise<number> {
  return call<number>(COMMANDS.cloneConfig, { configId, newName });
}

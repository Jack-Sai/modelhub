import { call } from "@/lib/tauri";
import type { Settings, SystemInfo, WindowMode } from "@/lib/types";

/** 与 Rust 端 invoke_handler 注册名一一对应。 */
export const COMMANDS = {
  getSettings: "get_settings",
  updateSettings: "update_settings",
  getSystemInfo: "get_system_info",
  activateAndShow: "activate_and_show",
} as const;

export const EVENTS = {
  serviceState: "service://state",
  serviceLog: "service://log",
  gpuUpdated: "gpu://updated",
  modelsChanged: "models://changed",
} as const;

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

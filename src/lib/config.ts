import type { ConfigParams, ConfigRecord, FlashAttn, ModelItem } from "@/lib/types";

export const FALLBACK_CTX_SIZE = 4096;
export const DEFAULT_CONFIG_HOST = "127.0.0.1";
export const DEFAULT_PARALLEL = 1;
export const DEFAULT_TOP_P = 0.95;
export const DEFAULT_CACHE_TYPE = "f16";

export interface ConfigDraft {
  name: string;
  ctxSize: string;
  nGpuLayers: string;
  host: string;
  port: string;
  parallel: string;
  flashAttn: FlashAttn;
  topP: string;
  cacheTypeK: string;
  cacheTypeV: string;
  specType: string;
  specDraftNMax: string;
  advancedText: string;
}

export type ConfigDraftResult =
  | { ok: true; name: string; params: ConfigParams }
  | { ok: false; error: string };

export function defaultParamsForModel(
  model: Pick<ModelItem, "contextLength" | "blockCount">,
): ConfigParams {
  const ctxSize =
    model.contextLength !== null && model.contextLength > 0
      ? model.contextLength
      : FALLBACK_CTX_SIZE;
  const nGpuLayers =
    model.blockCount !== null && model.blockCount > 0 ? model.blockCount : 0;
  return {
    ctxSize,
    nGpuLayers,
    host: DEFAULT_CONFIG_HOST,
    port: null,
    parallel: DEFAULT_PARALLEL,
    flashAttn: "on",
    topP: DEFAULT_TOP_P,
    cacheTypeK: DEFAULT_CACHE_TYPE,
    cacheTypeV: DEFAULT_CACHE_TYPE,
    specType: null,
    specDraftNMax: null,
    advancedArgs: [],
  };
}

export function parseAdvancedArgs(text: string): string[] {
  return text
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line.length > 0);
}

export function formatAdvancedArgs(args: string[]): string {
  return args.join("\n");
}

export function draftFromParams(name: string, params: ConfigParams): ConfigDraft {
  return {
    name,
    ctxSize: String(params.ctxSize),
    nGpuLayers: String(params.nGpuLayers),
    host: params.host,
    port: params.port === null ? "" : String(params.port),
    parallel: String(params.parallel),
    flashAttn: params.flashAttn,
    topP: String(params.topP),
    cacheTypeK: params.cacheTypeK,
    cacheTypeV: params.cacheTypeV,
    specType: params.specType ?? "",
    specDraftNMax: params.specDraftNMax === null ? "" : String(params.specDraftNMax),
    advancedText: formatAdvancedArgs(params.advancedArgs),
  };
}

export function newConfigDraft(
  model: Pick<ModelItem, "contextLength" | "blockCount">,
): ConfigDraft {
  return draftFromParams("新预设", defaultParamsForModel(model));
}

function parseInteger(
  raw: string,
  label: string,
  min: number,
  max: number,
): number | { error: string } {
  const trimmed = raw.trim();
  if (!/^-?\d+$/.test(trimmed)) {
    return { error: `${label}必须是整数` };
  }
  const value = Number.parseInt(trimmed, 10);
  if (value < min || value > max) {
    return { error: `${label}必须在 ${min}–${max} 之间` };
  }
  return value;
}

function hasControlChar(value: string): boolean {
  return /[\u0000-\u001f\u007f]/.test(value);
}

function hasWhitespaceOrControl(value: string): boolean {
  return /\s/.test(value) || hasControlChar(value);
}

export function parseConfigDraft(draft: ConfigDraft): ConfigDraftResult {
  const name = draft.name.trim();
  if (name.length === 0) {
    return { ok: false, error: "配置名称不能为空" };
  }

  const ctxSize = parseInteger(draft.ctxSize, "上下文长度 (-c)", 1, 4_294_967_295);
  if (typeof ctxSize !== "number") {
    return { ok: false, error: ctxSize.error };
  }
  const nGpuLayers = parseInteger(
    draft.nGpuLayers,
    "GPU 卸载层数 (-ngl)",
    0,
    4_294_967_295,
  );
  if (typeof nGpuLayers !== "number") {
    return { ok: false, error: nGpuLayers.error };
  }
  const parallel = parseInteger(draft.parallel, "并行槽位 (-np)", 1, 4_294_967_295);
  if (typeof parallel !== "number") {
    return { ok: false, error: parallel.error };
  }

  const host = draft.host.trim();
  if (host.length === 0 || hasWhitespaceOrControl(host)) {
    return { ok: false, error: "监听地址不能为空，且不能包含空白或控制字符" };
  }

  let port: number | null = null;
  if (draft.port.trim().length > 0) {
    const parsedPort = parseInteger(draft.port, "端口 (--port)", 1, 65535);
    if (typeof parsedPort !== "number") {
      return { ok: false, error: parsedPort.error };
    }
    port = parsedPort;
  }

  const topPText = draft.topP.trim();
  const topP = Number(topPText);
  if (topPText.length === 0 || !Number.isFinite(topP) || topP <= 0 || topP > 1) {
    return { ok: false, error: "Top-P 必须在 (0, 1] 范围内" };
  }

  const cacheTypeK = draft.cacheTypeK.trim();
  const cacheTypeV = draft.cacheTypeV.trim();
  for (const [label, value] of [
    ["K 缓存量化", cacheTypeK],
    ["V 缓存量化", cacheTypeV],
  ] as const) {
    if (value.length === 0 || hasWhitespaceOrControl(value)) {
      return { ok: false, error: `${label}不能为空，且不能包含空白或控制字符` };
    }
  }

  const specType = draft.specType.trim();
  if (specType.length > 0 && hasControlChar(specType)) {
    return { ok: false, error: "spec-type 不能包含控制字符" };
  }

  let specDraftNMax: number | null = null;
  if (draft.specDraftNMax.trim().length > 0) {
    const parsed = parseInteger(
      draft.specDraftNMax,
      "spec-draft-n-max",
      1,
      4_294_967_295,
    );
    if (typeof parsed !== "number") {
      return { ok: false, error: parsed.error };
    }
    specDraftNMax = parsed;
  }

  const advancedArgs = parseAdvancedArgs(draft.advancedText);
  for (const arg of advancedArgs) {
    if (hasControlChar(arg)) {
      return { ok: false, error: `高级参数不能包含控制字符：${arg}` };
    }
  }

  return {
    ok: true,
    name,
    params: {
      ctxSize,
      nGpuLayers,
      host,
      port,
      parallel,
      flashAttn: draft.flashAttn,
      topP,
      cacheTypeK,
      cacheTypeV,
      specType: specType.length > 0 ? specType : null,
      specDraftNMax,
      advancedArgs,
    },
  };
}

/** 克隆时的默认新名字：避开已有预设名，追加序号。 */
export function nextCloneName(existingNames: string[], baseName: string): string {
  const first = `${baseName} 副本`;
  if (!existingNames.includes(first)) {
    return first;
  }
  let index = 2;
  while (existingNames.includes(`${baseName} 副本 ${index}`)) {
    index += 1;
  }
  return `${baseName} 副本 ${index}`;
}

export function findEditingConfig(
  configs: ConfigRecord[] | null,
  id: number | null,
): ConfigRecord | null {
  if (id === null || configs === null) {
    return null;
  }
  return configs.find((config) => config.id === id) ?? null;
}

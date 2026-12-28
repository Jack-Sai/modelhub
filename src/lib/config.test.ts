import { describe, expect, it } from "vitest";

import {
  defaultParamsForModel,
  draftFromParams,
  nextCloneName,
  newConfigDraft,
  parseAdvancedArgs,
  parseConfigDraft,
  type ConfigDraft,
} from "@/lib/config";
import type { ModelItem } from "@/lib/types";

function model(overrides: Partial<ModelItem> = {}): ModelItem {
  return {
    id: 1,
    name: "demo",
    filePath: "C:\\models\\demo.gguf",
    fileSizeBytes: 4_000_000_000,
    quantType: "Q4_K_M",
    paramSizeB: 7.2,
    paramSizeEstimated: false,
    contextLength: 131072,
    architecture: "llama",
    blockCount: 40,
    embeddingLength: 4096,
    estimatedVramBytes: 4_800_000_000,
    lastUsedAt: null,
    createdAt: 1,
    status: "idle",
    ...overrides,
  };
}

describe("配置默认值", () => {
  it("新建预设按 GGUF 元数据填 -c/-ngl，KV 缓存默认 f16、端口留空", () => {
    const params = defaultParamsForModel(model());
    expect(params).toEqual({
      ctxSize: 131072,
      nGpuLayers: 40,
      host: "127.0.0.1",
      port: null,
      parallel: 1,
      flashAttn: "on",
      topP: 0.95,
      cacheTypeK: "f16",
      cacheTypeV: "f16",
      specType: null,
      specDraftNMax: null,
      advancedArgs: [],
    });
  });

  it("元数据缺失时上下文回退 4096、层数回退 0", () => {
    const params = defaultParamsForModel(model({ contextLength: null, blockCount: null }));
    expect(params.ctxSize).toBe(4096);
    expect(params.nGpuLayers).toBe(0);
  });

  it("draft 与 params 往返保持多行高级参数", () => {
    const draft = newConfigDraft(model());
    draft.advancedText = "  --threads=8 \n\n --verbose \n";
    const result = parseConfigDraft(draft);
    expect(result.ok).toBe(true);
    if (!result.ok) return;
    expect(result.params.advancedArgs).toEqual(["--threads=8", "--verbose"]);

    const roundTrip = draftFromParams(result.name, result.params);
    expect(parseAdvancedArgs(roundTrip.advancedText)).toEqual(["--threads=8", "--verbose"]);
  });

  it("克隆名避开已有预设并递增序号", () => {
    expect(nextCloneName(["默认"], "默认")).toBe("默认 副本");
    expect(nextCloneName(["默认", "默认 副本"], "默认")).toBe("默认 副本 2");
    expect(nextCloneName(["默认", "默认 副本", "默认 副本 2"], "默认")).toBe("默认 副本 3");
  });
});

describe("配置表单校验", () => {
  function baseDraft(): ConfigDraft {
    return newConfigDraft(model());
  }

  it("合法草稿解析为结构化参数，空端口变成 null", () => {
    const draft = baseDraft();
    draft.name = " 32K 上下文 ";
    draft.ctxSize = "32768";
    draft.port = "";
    draft.topP = "0.9";
    draft.specType = " mtp ";
    draft.specDraftNMax = "4";
    const result = parseConfigDraft(draft);
    expect(result).toMatchObject({
      ok: true,
      name: "32K 上下文",
      params: {
        ctxSize: 32768,
        nGpuLayers: 40,
        port: null,
        topP: 0.9,
        specType: "mtp",
        specDraftNMax: 4,
      },
    });
  });

  it.each([
    ["名称为空", (d: ConfigDraft) => (d.name = "  "), "配置名称"],
    ["上下文为 0", (d: ConfigDraft) => (d.ctxSize = "0"), "上下文长度"],
    ["层数非整数", (d: ConfigDraft) => (d.nGpuLayers = "1.5"), "GPU 卸载层数"],
    ["端口越界", (d: ConfigDraft) => (d.port = "70000"), "端口"],
    ["并行槽位为 0", (d: ConfigDraft) => (d.parallel = "0"), "并行槽位"],
    ["top_p 越界", (d: ConfigDraft) => (d.topP = "0"), "Top-P"],
    ["top_p 大于 1", (d: ConfigDraft) => (d.topP = "1.01"), "Top-P"],
    ["缓存类型为空", (d: ConfigDraft) => (d.cacheTypeK = "  "), "K 缓存量化"],
    ["host 含空格", (d: ConfigDraft) => (d.host = "127.0.0.1 x"), "监听地址"],
    ["spec-draft-n-max 为 0", (d: ConfigDraft) => (d.specDraftNMax = "0"), "spec-draft-n-max"],
    ["高级参数含控制字符", (d: ConfigDraft) => (d.advancedText = "--x=1\x07"), "控制字符"],
  ])("%s 时返回明确错误", (_label, mutate, expected) => {
    const draft = baseDraft();
    mutate(draft);
    const result = parseConfigDraft(draft);
    expect(result.ok).toBe(false);
    if (!result.ok) {
      expect(result.error).toContain(expected);
    }
  });
});

import { describe, expect, it } from "vitest";

import {
  formatLastUsed,
  formatParamSize,
  modelStatusMeta,
  nextSortState,
} from "@/lib/models";

describe("模型展示格式化", () => {
  it("参数规模保留一位小数，估算值带标注", () => {
    expect(formatParamSize(6.44, false)).toBe("6.4B");
    expect(formatParamSize(0.52, true)).toBe("0.5B（估算）");
    expect(formatParamSize(null, false)).toBe("—");
  });

  it("上次使用时间未使用与本地时间格式", () => {
    expect(formatLastUsed(null)).toBe("从未使用");
    const stamp = new Date(2026, 0, 2, 3, 4, 5).getTime();
    expect(formatLastUsed(stamp)).toBe("2026-01-02 03:04");
    expect(formatLastUsed(Number.NaN)).toBe("—");
  });

  it("状态映射提供语义色点与中文标签", () => {
    expect(modelStatusMeta("running")).toEqual({
      label: "运行中",
      dotClass: "bg-success",
    });
    expect(modelStatusMeta("error").dotClass).toBe("bg-error");
    expect(modelStatusMeta("starting").dotClass).toBe("bg-warning");
    expect(modelStatusMeta("idle").dotClass).toBe("bg-muted-foreground");
  });

  it("点击排序列：同列切换升降，新列按语义选默认方向", () => {
    expect(nextSortState("name", "asc", "name")).toEqual({ sort: "name", order: "desc" });
    expect(nextSortState("name", "desc", "name")).toEqual({ sort: "name", order: "asc" });
    expect(nextSortState("name", "asc", "size")).toEqual({ sort: "size", order: "desc" });
    expect(nextSortState("size", "desc", "lastUsed")).toEqual({
      sort: "lastUsed",
      order: "desc",
    });
    expect(nextSortState("lastUsed", "desc", "name")).toEqual({ sort: "name", order: "asc" });
  });
});

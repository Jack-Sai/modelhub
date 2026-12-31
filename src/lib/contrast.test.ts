import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";

import {
  contrastRatio,
  extractOklchVariables,
  parseOklch,
  type Oklch,
} from "@/lib/contrast";

const css = readFileSync(resolve(process.cwd(), "src/styles/globals.css"), "utf8");

const lightVariables = extractOklchVariables(css, ":root");
const darkVariables = {
  ...lightVariables,
  ...extractOklchVariables(css, ".dark"),
};

function requireColor(
  variables: Record<string, Oklch>,
  name: string,
): Oklch {
  const value = variables[name];
  if (!value) {
    throw new Error(`主题缺少 oklch 颜色变量 --${name}`);
  }
  return value;
}

const KEY_PAIRS: Array<[string, string]> = [
  ["foreground", "background"],
  ["muted-foreground", "background"],
  ["success", "background"],
  ["warning", "background"],
  ["error", "background"],
  ["foreground", "card"],
  ["muted-foreground", "card"],
  ["success", "card"],
  ["warning", "card"],
  ["error", "card"],
  ["primary-foreground", "primary"],
  ["destructive-foreground", "destructive"],
];

describe("状态色与文字对比度（WCAG AA）", () => {
  it("解析 oklch 与对比度计算符合基准", () => {
    expect(parseOklch("oklch(1 0 0)")).toEqual({ l: 1, c: 0, h: 0 });
    expect(parseOklch("var(--x)")).toBeNull();
    const white: Oklch = { l: 1, c: 0, h: 0 };
    const black: Oklch = { l: 0, c: 0, h: 0 };
    expect(contrastRatio(black, white)).toBeCloseTo(21, 5);
    expect(contrastRatio(white, white)).toBeCloseTo(1, 5);
  });

  it.each([
    ["浅色", lightVariables],
    ["深色", darkVariables],
  ])("%s主题关键色对对比度均 >= 4.5:1", (_label, variables) => {
    for (const [foreground, background] of KEY_PAIRS) {
      const ratio = contrastRatio(
        requireColor(variables, foreground),
        requireColor(variables, background),
      );
      expect(
        ratio,
        `--${foreground} 在 --${background} 上对比度 ${ratio.toFixed(2)} 低于 4.5`,
      ).toBeGreaterThanOrEqual(4.5);
    }
  });

  it("浅色为主主题且状态色 token 在 globals.css 中有消费方", () => {
    // 语义 token 必须映射到 Tailwind 的 --color-*，否则文本类不会生效。
    expect(css).toContain("--color-success: var(--success)");
    expect(css).toContain("--color-warning: var(--warning)");
    expect(css).toContain("--color-error: var(--error)");
    expect(css).toContain("--color-muted-foreground: var(--muted-foreground)");
  });
});

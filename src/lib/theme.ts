import type { Theme } from "@/lib/types";

export function resolveTheme(theme: Theme, prefersDark: boolean): "light" | "dark" {
  if (theme === "system") {
    return prefersDark ? "dark" : "light";
  }
  return theme;
}

/** 把主题写到根元素 class，Tailwind 的 dark 变体依赖 `.dark` 祖先。 */
export function applyTheme(theme: Theme): void {
  const prefersDark =
    typeof window !== "undefined" &&
    typeof window.matchMedia === "function" &&
    window.matchMedia("(prefers-color-scheme: dark)").matches;
  document.documentElement.classList.toggle("dark", resolveTheme(theme, prefersDark) === "dark");
}

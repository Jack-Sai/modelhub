import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { TitleBar } from "@/components/TitleBar";

const css = readFileSync(resolve(process.cwd(), "src/styles/globals.css"), "utf8");

describe("TitleBar 覆盖式标题栏", () => {
  it("只包含左侧应用名，不嵌入状态摘要、设置入口或交互控件", () => {
    const { container } = render(<TitleBar />);
    const header = container.querySelector("header");
    expect(header).not.toBeNull();
    expect(header).toHaveClass("app-titlebar");
    expect(header).toHaveAttribute("data-tauri-drag-region");

    const title = screen.getByText("ModelHub");
    expect(title).toHaveAttribute("data-tauri-drag-region");
    expect(header?.textContent?.trim()).toBe("ModelHub");
    expect(container.querySelectorAll("button, a, input, select, textarea")).toHaveLength(0);
    // 插件窗口按钮由覆盖层渲染，应用标题栏本身不重复实现按钮。
    expect(container.querySelectorAll("[data-tauri-decoration-control]")).toHaveLength(0);
  });

  it("标题栏背景取 --background，层级位于插件窗口按钮之下", () => {
    const start = css.indexOf(".app-titlebar {");
    expect(start).toBeGreaterThanOrEqual(0);
    const rule = css.slice(start, css.indexOf("}", start));
    expect(rule).toMatch(/background:\s*var\(--background\)/);
    expect(rule).toMatch(/z-index:\s*2/);
    expect(rule).toMatch(/height:\s*32px/);
    expect(rule).toMatch(/pointer-events:\s*auto/);

    // 插件覆盖层（三按钮）位于 z-index 3，标题栏 z-index 2 不遮挡按钮点击。
    expect(css).toMatch(/--tauri-plugin-decoration-z-index:\s*3/);
    expect(css).toMatch(/--tauri-plugin-decoration-titlebar-height:\s*32px/);
    // 自定义标题栏模式下内容区顶部留出 32px，避免被固定标题栏盖住。
    expect(css).toMatch(
      /\.app-shell\[data-titlebar-mode="custom"\]\s*\{[^}]*padding-top:\s*32px/s,
    );
  });
});

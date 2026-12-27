/**
 * 覆盖式标题栏：左侧只放应用名，右侧三个窗口按钮由 tauri-plugin-decoration
 * 以覆盖层渲染，因此这里不重复实现按钮。
 *
 * data-tauri-drag-region 只标注非交互区域，拖拽依赖 Tauri 的 start-dragging 权限。
 */
export function TitleBar() {
  return (
    <header className="app-titlebar" data-tauri-drag-region>
      <span data-tauri-drag-region className="text-sm font-semibold tracking-tight">
        ModelHub
      </span>
    </header>
  );
}

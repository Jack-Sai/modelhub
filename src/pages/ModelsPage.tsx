/** 打开应用即进入本页；首轮仅提供空态，扫描与列表能力后续实现。 */
export function ModelsPage() {
  return (
    <div className="flex flex-1 flex-col gap-4 p-6">
      <h1 className="text-lg font-semibold">模型列表</h1>
      <div className="flex flex-1 flex-col items-center justify-center gap-2 rounded-lg border border-dashed p-10 text-center">
        <p className="text-sm font-medium">暂无模型</p>
        <p className="max-w-md text-sm text-muted-foreground">
          在设置中配置 llama-server.exe 所在目录与模型根目录后，即可扫描并管理本地 GGUF 模型。
        </p>
      </div>
    </div>
  );
}

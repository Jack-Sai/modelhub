import { useCallback, useEffect, useState } from "react";

import { TitleBar } from "@/components/TitleBar";
import { TopBar } from "@/components/TopBar";
import { useAppEvents } from "@/hooks/use-app-events";
import { activateAndShow, getSettings, getSystemInfo, updateSettings } from "@/lib/ipc";
import { summarizeServiceStates } from "@/lib/service-status";
import { applyTheme } from "@/lib/theme";
import type { Settings, SystemInfo, WindowMode } from "@/lib/types";
import { ModelsPage } from "@/pages/ModelsPage";
import { SettingsPage } from "@/pages/SettingsPage";

type Page = "models" | "settings";

export default function App() {
  const [page, setPage] = useState<Page>("models");
  const [titlebarMode, setTitlebarMode] = useState<WindowMode | "pending">("pending");
  const [settings, setSettings] = useState<Settings | null>(null);
  const [settingsError, setSettingsError] = useState<string | null>(null);
  const [systemInfo, setSystemInfo] = useState<SystemInfo | null>(null);
  const [systemInfoError, setSystemInfoError] = useState<string | null>(null);

  const { serviceStates, logLines, gpuSnapshot, modelsRevision } = useAppEvents();
  const summary = summarizeServiceStates(serviceStates);

  const refreshSystemInfo = useCallback(() => {
    setSystemInfoError(null);
    getSystemInfo()
      .then((info) => setSystemInfo(info))
      .catch((error) => setSystemInfoError(String(error)));
  }, []);

  useEffect(() => {
    let cancelled = false;

    // 窗口初始隐藏：插件激活完成（或回退原生标题栏）后命令内部才 show()。
    activateAndShow()
      .then((mode) => {
        if (!cancelled) {
          setTitlebarMode(mode);
        }
      })
      .catch(() => {
        if (!cancelled) {
          setTitlebarMode("native");
        }
      });

    getSettings()
      .then((loaded) => {
        if (cancelled) {
          return;
        }
        setSettings(loaded);
        setSettingsError(null);
        applyTheme(loaded.theme);
      })
      .catch((error) => {
        if (!cancelled) {
          setSettingsError(String(error));
        }
      });

    getSystemInfo()
      .then((info) => {
        if (!cancelled) {
          setSystemInfo(info);
        }
      })
      .catch((error) => {
        if (!cancelled) {
          setSystemInfoError(String(error));
        }
      });

    return () => {
      cancelled = true;
    };
  }, []);

  const handleSaveSettings = useCallback(async (next: Settings) => {
    const saved = await updateSettings(next);
    setSettings(saved);
    setSettingsError(null);
    applyTheme(saved.theme);
  }, []);

  return (
    <div
      className="app-shell"
      data-titlebar-mode={titlebarMode === "custom" ? "custom" : "native"}
    >
      {titlebarMode === "custom" ? <TitleBar /> : null}
      <TopBar
        running={summary.running}
        errors={summary.errors}
        settingsActive={page === "settings"}
        onOpenSettings={() => setPage("settings")}
      />
      <main className="flex min-h-0 flex-1 flex-col overflow-y-auto">
        {page === "models" ? (
          <ModelsPage
            settings={settings}
            settingsError={settingsError}
            modelsRevision={modelsRevision}
            serviceStates={serviceStates}
            logLines={logLines}
            onOpenSettings={() => setPage("settings")}
          />
        ) : (
          <SettingsPage
            settings={settings}
            settingsError={settingsError}
            systemInfo={systemInfo}
            systemInfoError={systemInfoError}
            gpuSnapshot={gpuSnapshot}
            onSave={handleSaveSettings}
            onRefreshSystemInfo={refreshSystemInfo}
            onBack={() => setPage("models")}
          />
        )}
      </main>
    </div>
  );
}

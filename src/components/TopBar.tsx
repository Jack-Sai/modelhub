import { Settings as SettingsIcon } from "lucide-react";

import { Button } from "@/components/ui/button";

interface TopBarProps {
  running: number;
  errors: number;
  settingsActive: boolean;
  onOpenSettings: () => void;
}

/** 页面内顶栏：只放全局状态摘要与设置入口，不占系统标题栏。 */
export function TopBar({ running, errors, settingsActive, onOpenSettings }: TopBarProps) {
  return (
    <header className="flex h-12 shrink-0 items-center justify-between border-b bg-background px-4">
      <div
        className="flex items-center gap-4 text-xs text-muted-foreground"
        aria-label="全局状态摘要"
      >
        <span className="flex items-center gap-1.5">
          <span className="size-2 rounded-full bg-success" aria-hidden="true" />
          运行中
          <span className="font-medium text-foreground" data-testid="running-count">
            {running}
          </span>
        </span>
        <span className="flex items-center gap-1.5">
          <span className="size-2 rounded-full bg-error" aria-hidden="true" />
          错误
          <span className="font-medium text-foreground" data-testid="error-count">
            {errors}
          </span>
        </span>
      </div>
      <Button
        type="button"
        variant={settingsActive ? "secondary" : "ghost"}
        size="sm"
        onClick={onOpenSettings}
      >
        <SettingsIcon aria-hidden="true" />
        设置
      </Button>
    </header>
  );
}

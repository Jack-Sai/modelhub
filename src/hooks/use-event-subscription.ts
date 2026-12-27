import { useEffect, useRef } from "react";
import type { UnlistenFn } from "@tauri-apps/api/event";

import { subscribe } from "@/lib/tauri";

/**
 * 订阅 Tauri 事件并把最新回调存进 ref：回调每次渲染变化时不会重订阅，
 * 也不会因闭包过期而丢事件。
 */
export function useEventSubscription<T>(event: string, handler: (payload: T) => void): void {
  const handlerRef = useRef(handler);

  useEffect(() => {
    handlerRef.current = handler;
  }, [handler]);

  useEffect(() => {
    let disposed = false;
    let unlisten: UnlistenFn | undefined;

    void subscribe<T>(event, (payload) => handlerRef.current(payload))
      .then((stop) => {
        if (disposed) {
          stop();
        } else {
          unlisten = stop;
        }
      })
      .catch(() => {
        // 非 Tauri 环境没有事件通道；页面仍可依靠 invoke 工作。
      });

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [event]);
}

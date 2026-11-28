import { useEffect, useEffectEvent } from "react";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { reportFailure } from "../logging";

/** Lytter på en Tauri-event med korrekt afmelding — også hvis komponenten
    unmountes før listen-promise resolver. Handleren er altid frisk
    (useEffectEvent) uden at genregistrere lytteren. */
export function useTauriEvent<T>(
  subscribe: (cb: (payload: T) => void) => Promise<UnlistenFn>,
  handler: (payload: T) => void,
  context: string,
  enabled = true,
): void {
  const onEvent = useEffectEvent((payload: T) => {
    handler(payload);
  });

  useEffect(() => {
    if (!enabled) return;
    let active = true;
    let unlisten: UnlistenFn | undefined;
    subscribe((payload) => {
      if (active) onEvent(payload);
    }).then((dispose) => {
      if (active) unlisten = dispose;
      else dispose();
    }).catch((reason: unknown) => {
      reportFailure(context, reason);
    });

    return () => {
      active = false;
      unlisten?.();
    };
  }, [subscribe, context, enabled]);
}

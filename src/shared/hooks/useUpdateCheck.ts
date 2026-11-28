import { useCallback, useEffect, useRef, useState } from "react";
import type { UpdateStatus } from "../bindings";
import { ipc, on } from "../ipc";
import { errorMessage, reportFailure } from "../logging";

export type UpdateCheckPhase =
  | "idle"
  | "checking"
  | "upToDate"
  | "downloading"
  | "ready"
  | "failed";

function phaseFor(status: UpdateStatus): UpdateCheckPhase {
  switch (status.state) {
    case "upToDate":
    case "dev":
      return "upToDate";
    case "available":
    case "downloading":
      return "downloading";
    case "ready":
      return "ready";
    case "failed":
      return "failed";
  }
}

/** Lille selvstændig opdateringsmaskine til crash-flader: må ikke afhænge af
    kontrolcenterets store (det kan være den der brød sammen). Lytter på
    update://status og kører updateCheck ved kald. Både lytte- og IPC-laget
    kan selv være brudt i en crash-situation, så synkrone kast fanges — de må
    aldrig vælte crash-fladen. */
export function useUpdateCheck(): {
  phase: UpdateCheckPhase;
  message: string | null;
  status: UpdateStatus | null;
  check: () => void;
} {
  const [phase, setPhase] = useState<UpdateCheckPhase>("idle");
  const [message, setMessage] = useState<string | null>(null);
  const [status, setStatus] = useState<UpdateStatus | null>(null);
  const disposed = useRef(false);

  useEffect(() => {
    disposed.current = false;
    let unlisten: (() => void) | null = null;
    let pending: Promise<() => void> | null = null;
    try {
      pending = on.updateStatus((next) => {
        setStatus(next);
        setPhase(phaseFor(next));
      });
    } catch {
      // IPC ikke tilgængelig — fladen virker videre uden live-status.
    }
    pending?.then(
      (un) => {
        if (disposed.current) un();
        else unlisten = un;
      },
      (reason: unknown) => reportFailure("crash listen (update status)", reason),
    );
    return () => {
      disposed.current = true;
      unlisten?.();
    };
  }, []);

  const check = useCallback(() => {
    setPhase((current) => {
      if (current === "checking" || current === "downloading") return current;
      return "checking";
    });
    let pendingCheck: Promise<UpdateStatus>;
    try {
      pendingCheck = ipc.updateCheck();
    } catch (reason: unknown) {
      reportFailure("update_check", reason);
      setMessage(errorMessage(reason));
      setPhase("failed");
      return;
    }
    pendingCheck
      .then((next) => {
        setStatus(next);
        setPhase(phaseFor(next));
      })
      .catch((reason: unknown) => {
        reportFailure("update_check", reason);
        setMessage(errorMessage(reason));
        setPhase("failed");
      });
  }, []);

  return { phase, message, status, check };
}

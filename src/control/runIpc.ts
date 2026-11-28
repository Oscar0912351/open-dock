import { t } from "../shared/i18n";
import { reportFailure } from "../shared/logging";
import { useControlStore } from "./store";

function isAppError(reason: unknown): reason is { code: string; message: string } {
  return (
    typeof reason === "object" &&
    reason !== null &&
    typeof (reason as { code?: unknown }).code === "string" &&
    typeof (reason as { message?: unknown }).message === "string"
  );
}

/** Brugerinitieret IPC i kontrolcentret: fejl logges med kontekst OG vises
    som en rolig toast — aldrig tavst. AppError-beskeder fra Rust er allerede
    danske og vises direkte. */
export function runIpc(promise: Promise<unknown>, context: string): void {
  promise.catch((reason: unknown) => {
    reportFailure(context, reason);
    const message = isAppError(reason) ? reason.message : t("error.actionFailed");
    useControlStore.getState().pushToast({ message });
  });
}

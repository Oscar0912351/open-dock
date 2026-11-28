import { errorMessage } from "./logging";

export interface CrashDetailsInput {
  context: string;
  error: unknown;
  componentStack: string | null;
  version: string;
}

const STACK_LINES = 12;

/** Ren tekstblok med alt hvad en fejlrapport eller log-kig har brug for —
    bruges både til visning i crash-fladen og til "Kopiér detaljer". */
export function formatCrashDetails(input: CrashDetailsInput): string {
  const lines = [
    `Kontekst: ${input.context}`,
    `Besked: ${errorMessage(input.error)}`,
    `Version: ${input.version || "—"}`,
  ];
  if (input.componentStack) {
    const firstLines = input.componentStack
      .split("\n")
      .map((line) => line.trim())
      .filter(Boolean)
      .slice(0, STACK_LINES);
    lines.push("", "Komponentstak:", ...firstLines);
  }
  return lines.join("\n");
}

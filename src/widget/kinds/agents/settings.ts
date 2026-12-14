import type { AgentSession } from "../../../shared/bindings";

export interface AgentsSettings {
  recentWindowMin: 0 | 15 | 60;
}

export const defaultAgentsSettings: AgentsSettings = {
  recentWindowMin: 15,
};

export function resolveAgentsSettings(raw?: Record<string, unknown>): AgentsSettings {
  if (!raw) return defaultAgentsSettings;
  const rawWin = raw.recentWindowMin;
  const num =
    typeof rawWin === "number"
      ? rawWin
      : typeof rawWin === "string"
        ? Number(rawWin)
        : NaN;
  const recentWindowMin: 0 | 15 | 60 =
    num === 0 ? 0 : num === 60 ? 60 : 15;
  return { recentWindowMin };
}

export function filterAgentSessions(
  sessions: readonly AgentSession[],
  recentWindowMin: 0 | 15 | 60,
  nowMs: number,
): AgentSession[] {
  const windowMs = recentWindowMin * 60_000;
  return sessions.filter((session) => {
    // En lukket app har ingen sessioner i widgetten. En igangværende tur
    // beholdes, så et haltende proces-tjek ikke skjuler rigtigt arbejde.
    if (!session.processRunning) {
      return session.status === "working" || session.status === "waiting";
    }
    if (session.status === "working" || session.status === "waiting") {
      return true;
    }
    if (windowMs <= 0) return false;
    return Math.max(0, nowMs - session.lastActiveMs) <= windowMs;
  });
}

export const AGENTS_EXPANDED_MAX_INLINE_ROWS = 6;

export function computeAgentsExpandedHeight(sessions: readonly AgentSession[]): number {
  if (sessions.length === 0) return 76;
  const inline = sessions.slice(0, AGENTS_EXPANDED_MAX_INLINE_ROWS);
  let rowsH = 0;
  for (const s of inline) {
    rowsH += s.todo ? 38 : 33;
  }
  const gaps = Math.max(0, inline.length - 1) * 2;
  return Math.max(76, 40 + rowsH + gaps);
}

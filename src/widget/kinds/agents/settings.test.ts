import { describe, expect, it } from "vitest";
import type { AgentSession } from "../../../shared/bindings";
import { filterAgentSessions } from "./settings";

function makeSession(overrides: Partial<AgentSession> = {}): AgentSession {
  return {
    id: "codex:t1",
    agent: "codex",
    agentLabel: "Codex",
    title: "Test",
    project: "Open_Dock",
    status: "ready",
    lastActiveMs: 1_000_000,
    detail: null,
    subagentCount: 0,
    todo: null,
    pid: 1234,
    processRunning: true,
    ...overrides,
  };
}

describe("filterAgentSessions", () => {
  const now = 1_000_000;

  it("skjuler sessioner fra en app der ikke kører", () => {
    const sessions = [makeSession({ processRunning: false })];

    expect(filterAgentSessions(sessions, 60, now)).toEqual([]);
  });

  it("viser sessioner mens appen kører", () => {
    const sessions = [makeSession()];

    expect(filterAgentSessions(sessions, 15, now)).toHaveLength(1);
  });

  it("beholder en igangværende session når processen ikke kan bekræftes", () => {
    const sessions = [
      makeSession({ processRunning: false, status: "working" }),
      makeSession({ id: "codex:t2", processRunning: false, status: "waiting" }),
    ];

    expect(filterAgentSessions(sessions, 15, now)).toHaveLength(2);
  });

  it("skjuler afsluttede sessioner uden for vinduet", () => {
    const sessions = [
      makeSession({ lastActiveMs: now - 16 * 60_000 }),
      makeSession({ id: "codex:t2", lastActiveMs: now - 60_000 }),
    ];

    expect(filterAgentSessions(sessions, 15, now).map((s) => s.id)).toEqual([
      "codex:t2",
    ]);
  });

  it("skjuler afsluttede sessioner når vinduet er kun aktive", () => {
    expect(filterAgentSessions([makeSession()], 0, now)).toEqual([]);
  });
});

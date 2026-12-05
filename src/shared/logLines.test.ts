import { describe, expect, it } from "vitest";
import { entriesToText, filterEntries, parseLogLines, summarize } from "./logLines";

describe("parseLogLines", () => {
  it("læser tauri-plugin-log-formatet", () => {
    const [entry] = parseLogLines([
      "[2026-11-30][20:53:33][update][INFO] Opdateringstjek: UpToDate",
    ]);
    expect(entry).toMatchObject({
      level: "info",
      timestamp: "2026-11-30 20:53:33",
      target: "update",
      message: "Opdateringstjek: UpToDate",
    });
  });

  it("læser panic-loggen som en fejl", () => {
    const [entry] = parseLogLines(["[1796063660] thread=main at=src/lib.rs:61:9 msg=boom"]);
    expect(entry?.level).toBe("error");
    expect(entry?.target).toBe("panic");
    expect(entry?.message).toContain("boom");
    expect(entry?.message).toContain("src/lib.rs:61:9");
    expect(entry?.timestamp).toMatch(/^\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2}$/);
  });

  it("knytter fortsættelseslinjer til det forrige entry", () => {
    const entries = parseLogLines([
      "[2026-12-05][10:00:00][widget][ERROR] Noget gik galt",
      "  linje to",
      "  linje tre",
      "[2026-12-05][10:00:01][widget][INFO] Videre",
    ]);
    expect(entries).toHaveLength(2);
    expect(entries[0]?.message).toBe("Noget gik galt\n  linje to\n  linje tre");
    expect(entries[0]?.raw.split("\n")).toHaveLength(3);
    expect(entries[1]?.level).toBe("info");
  });

  it("beholder en linje uden forrige entry som den er", () => {
    const [entry] = parseLogLines(["løs tekst uden format"]);
    expect(entry).toMatchObject({ level: "other", timestamp: null, target: null });
    expect(entry?.message).toBe("løs tekst uden format");
  });

  it("kender alle niveauer", () => {
    const levels = parseLogLines(
      ["ERROR", "WARN", "INFO", "DEBUG", "TRACE"].map(
        (lvl, i) => `[2026-12-05][10:00:0${i}][t][${lvl}] x`,
      ),
    ).map((e) => e.level);
    expect(levels).toEqual(["error", "warn", "info", "debug", "debug"]);
  });
});

describe("filterEntries", () => {
  const entries = parseLogLines([
    "[2026-12-05][10:00:00][a][ERROR] fejl",
    "[2026-12-05][10:00:01][a][WARN] advarsel",
    "[2026-12-05][10:00:02][a][INFO] info",
    "[2026-12-05][10:00:03][a][DEBUG] debug",
  ]);

  it("viser alt ved 'all'", () => {
    expect(filterEntries(entries, "all")).toHaveLength(4);
  });

  it("viser kun fejl ved 'errors'", () => {
    expect(filterEntries(entries, "errors").map((e) => e.level)).toEqual(["error"]);
  });

  it("viser fejl og advarsler ved 'warnings'", () => {
    expect(filterEntries(entries, "warnings").map((e) => e.level)).toEqual(["error", "warn"]);
  });
});

describe("summarize", () => {
  it("tæller fejl, advarsler og total", () => {
    const entries = parseLogLines([
      "[2026-12-05][10:00:00][a][ERROR] fejl",
      "[2026-12-05][10:00:01][a][ERROR] fejl igen",
      "[2026-12-05][10:00:02][a][WARN] advarsel",
      "[2026-12-05][10:00:03][a][INFO] info",
    ]);
    expect(summarize(entries)).toEqual({ errors: 2, warnings: 1, total: 4 });
  });
});

describe("entriesToText", () => {
  it("giver den rå tekst tilbage til udklipsholderen", () => {
    const entries = parseLogLines([
      "[2026-12-05][10:00:00][a][ERROR] fejl",
      "  fortsættelse",
      "[2026-12-05][10:00:01][a][INFO] info",
    ]);
    expect(entriesToText(entries)).toBe(
      "[2026-12-05][10:00:00][a][ERROR] fejl\n  fortsættelse\n[2026-12-05][10:00:01][a][INFO] info",
    );
  });
});

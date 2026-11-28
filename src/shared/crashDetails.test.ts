import { describe, expect, it } from "vitest";
import { formatCrashDetails } from "./crashDetails";

describe("formatCrashDetails", () => {
  it("samler kontekst, besked og version", () => {
    const text = formatCrashDetails({
      context: "widget clock",
      error: new Error("boom"),
      componentStack: null,
      version: "0.1.0",
    });
    expect(text).toContain("Kontekst: widget clock");
    expect(text).toContain("Besked: boom");
    expect(text).toContain("Version: 0.1.0");
    expect(text).not.toContain("Komponentstak");
  });

  it("tager de første linjer af komponentstakken med", () => {
    const stack = Array.from({ length: 30 }, (_, i) => `    at Component${i}`).join("\n");
    const text = formatCrashDetails({
      context: "control",
      error: "string-fejl",
      componentStack: stack,
      version: "0.1.0",
    });
    expect(text).toContain("Komponentstak:");
    expect(text).toContain("at Component0");
    expect(text).toContain("at Component11");
    expect(text).not.toContain("at Component12");
    expect(text).toContain("Besked: string-fejl");
  });

  it("viser — når versionen mangler", () => {
    const text = formatCrashDetails({
      context: "x",
      error: new Error("e"),
      componentStack: null,
      version: "",
    });
    expect(text).toContain("Version: —");
  });
});

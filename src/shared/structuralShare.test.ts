import { describe, expect, it } from "vitest";
import { replaceEqualDeep } from "./structuralShare";

describe("replaceEqualDeep", () => {
  it("returns the same reference for deep-identical structures", () => {
    const prev = { a: 1, b: { c: [1, 2], d: "x" }, e: [{ f: 1 }] };
    const next = JSON.parse(JSON.stringify(prev));
    expect(replaceEqualDeep(prev, next)).toBe(prev);
  });

  it("returns a new root when a leaf changes but keeps unchanged siblings", () => {
    const appearance = { theme: "aurora", strength: 1 };
    const weather = { locations: [{ id: "1", name: "Aarhus" }] };
    const general = { language: "da" };
    const prev = { appearance, weather, general };
    const next = {
      appearance: { theme: "grafit", strength: 1 },
      weather: { locations: [{ id: "1", name: "Aarhus" }] },
      general: { language: "da" },
    };
    const result = replaceEqualDeep(prev, next);
    expect(result).not.toBe(prev);
    expect(result.appearance).not.toBe(appearance);
    expect(result.weather).toBe(weather);
    expect(result.general).toBe(general);
  });

  it("handles array length change", () => {
    const prev = { widgets: [{ id: 1 }, { id: 2 }] };
    const kept = prev.widgets[0];
    const next = { widgets: [{ id: 1 }, { id: 2 }, { id: 3 }] };
    const result = replaceEqualDeep(prev, next);
    expect(result).not.toBe(prev);
    expect(result.widgets).not.toBe(prev.widgets);
    expect(result.widgets[0]).toBe(kept);
    expect(result.widgets).toHaveLength(3);
  });

  it("passes primitives through", () => {
    expect(replaceEqualDeep(1, 1)).toBe(1);
    expect(replaceEqualDeep("a", "b")).toBe("b");
    expect(replaceEqualDeep(1, 2)).toBe(2);
  });

  it("handles null and undefined", () => {
    expect(replaceEqualDeep(null, null)).toBe(null);
    expect(replaceEqualDeep(undefined, undefined)).toBe(undefined);
    const obj = { a: 1 };
    expect(replaceEqualDeep(null, obj)).toBe(obj);
    expect(replaceEqualDeep(obj, null)).toBe(null);
    expect(replaceEqualDeep({ a: null }, { a: null })).toEqual({ a: null });
  });

  it("detects added and removed keys", () => {
    const prev: { a: number; b?: number } = { a: 1, b: 2 };
    expect(replaceEqualDeep(prev, { a: 1 })).not.toBe(prev);
    expect(replaceEqualDeep({ a: 1 }, prev)).not.toBe(prev);
    expect(replaceEqualDeep(prev, { a: 1, b: 2 })).toBe(prev);
  });
});

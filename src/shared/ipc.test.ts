import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

// Drift-vagt: bindings.ts genereres af `npm run bindings` (export_bindings-
// testen) ud fra collect_commands!/collect_events! i ipc_bindings.rs. Hvis
// nogen tilføjer en kommando eller event uden at regenerere, eller glemmer at
// registrere den i builderen, fejler denne test i stedet for ved runtime.

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "..", "..");

function builderEntries(macro: string, pattern: RegExp): Set<string> {
  const source = readFileSync(join(root, "src-tauri", "src", "ipc_bindings.rs"), "utf8");
  const start = source.indexOf(macro);
  if (start < 0) throw new Error(`${macro} ikke fundet i ipc_bindings.rs`);
  const end = source.indexOf("])", start);
  if (end < 0) throw new Error(`${macro} blok ikke afsluttet i ipc_bindings.rs`);
  const block = source.slice(start, end);
  const names = new Set<string>();
  for (const match of block.matchAll(pattern)) {
    if (match[1]) names.add(match[1]);
  }
  return names;
}

function rustCommands(): Set<string> {
  return builderEntries("collect_commands![", /commands::\w+::(\w+)/g);
}

function rustEventWires(): Set<string> {
  const source = readFileSync(join(root, "src-tauri", "src", "events.rs"), "utf8");
  const wires = new Set<string>();
  for (const match of source.matchAll(/typed_event!\(\s*\w+\s*,\s*"([^"]+)"/g)) {
    if (match[1]) wires.add(match[1]);
  }
  // events med direkte attribut (ikke macro)
  for (const match of source.matchAll(/event_name = "([^"]+)"/g)) {
    if (match[1]) wires.add(match[1]);
  }
  return wires;
}

function bindings(): string {
  return readFileSync(join(root, "src", "shared", "bindings.ts"), "utf8");
}

describe("bindings.ts er i sync med ipc_bindings.rs", () => {
  it("har ingen kommandoer i builderen som bindings.ts ikke eksponerer", () => {
    const source = bindings();
    const missing = [...rustCommands()].filter(
      (name) => !source.includes(`"${name}"`),
    );
    expect(missing).toEqual([]);
  });

  it("har ingen events i Rust som bindings.ts ikke eksponerer", () => {
    const source = bindings();
    const start = source.indexOf("export const events");
    if (start < 0) throw new Error("events blok ikke fundet i bindings.ts");
    const eventsBlock = source.slice(start, source.indexOf("};", start));
    const missing = [...rustEventWires()].filter((wire) => !eventsBlock.includes(`"${wire}"`));
    expect(missing).toEqual([]);
  });
});

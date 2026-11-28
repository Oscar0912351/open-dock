export interface NoteSettings {
  title: string;
  mode: "text" | "checklist";
  fontSize: "s" | "m" | "l";
}

export const defaultNoteSettings: NoteSettings = {
  title: "Note",
  mode: "text",
  fontSize: "m",
};

export function resolveNoteSettings(raw: Record<string, unknown> | undefined): NoteSettings {
  if (!raw) return defaultNoteSettings;
  const title = typeof raw.title === "string" && raw.title.trim() ? raw.title : "Note";
  const mode = raw.mode === "checklist" ? "checklist" : "text";
  const fontSize = raw.fontSize === "s" || raw.fontSize === "l" ? raw.fontSize : "m";
  return { title, mode, fontSize };
}

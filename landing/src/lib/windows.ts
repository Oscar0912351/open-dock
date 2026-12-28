export const WINDOW_IDS = ["mail", "files", "note", "browser"] as const;
export type WindowId = (typeof WINDOW_IDS)[number];
export type WindowState = "open" | "min" | "closed";
export type Windows = Record<WindowId, WindowState>;

export const allWindows = (state: WindowState): Windows => ({ mail: state, files: state, note: state, browser: state });
export const anyOpen = (windows: Windows) => WINDOW_IDS.some((id) => windows[id] === "open");

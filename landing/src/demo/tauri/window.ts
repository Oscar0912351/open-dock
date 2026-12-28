import { webview } from "./webview";

// Kontrolcentrets vinduesknapper findes ikke på siden; de er her kun for typernes skyld.
const current = {
  ...webview,
  minimize: () => Promise.resolve(),
  toggleMaximize: () => Promise.resolve(),
  isMaximized: () => Promise.resolve(false),
  onResized: (_callback: () => void) => Promise.resolve(() => {}),
  close: () => Promise.resolve(),
};

export type Window = typeof current;
export const getCurrentWindow = () => current;

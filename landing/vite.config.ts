import { fileURLToPath } from "node:url";
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

const here = (path: string) => fileURLToPath(new URL(path, import.meta.url));

/** Appens widgets taler kun med Tauri gennem disse moduler. Her peger de på en demo-backend i browseren. */
const tauri = {
  "api/core": "core",
  "api/event": "event",
  "api/window": "window",
  "api/webview": "webview",
  "api/webviewWindow": "webviewWindow",
  "plugin-log": "log",
};

export default defineConfig({
  plugins: [react()],
  resolve: {
    alias: [
      ...Object.entries(tauri).map(([name, file]) => ({
        find: new RegExp(`^@tauri-apps/${name}$`),
        replacement: here(`./src/demo/tauri/${file}.ts`),
      })),
      // CSS i ../src importerer fontene; CI installerer kun landing/.
      { find: /^@fontsource(-variable)?\/(.*)$/, replacement: `${here("./node_modules/@fontsource")}$1/$2` },
    ],
    dedupe: ["react", "react-dom", "@phosphor-icons/react"],
  },
  server: { fs: { allow: [here("..")] } },
  // CSP'en tillader ikke data:-URI'er til fonte.
  build: { assetsInlineLimit: 0 },
});

import tseslint from "typescript-eslint";
import reactHooks from "eslint-plugin-react-hooks";

export default tseslint.config(
  {
    ignores: ["dist", "src-tauri/target", "src/shared/bindings", "src/shared/bindings.ts", "design", "plan", "landing", "coverage"],
  },
  {
    files: ["**/*.{ts,tsx}"],
    extends: [tseslint.configs.recommended],
    plugins: { "react-hooks": reactHooks },
    rules: {
      ...reactHooks.configs.recommended.rules,
      // Fire-and-forget IPC skal gå gennem runIpc (kontrolcenter, med toast)
      // eller fireIpc (widget/overlay) — aldrig et nøgent void.
      "no-restricted-syntax": [
        "error",
        {
          selector: "UnaryExpression[operator=void] > CallExpression[callee.object.name=ipc]",
          message: "Brug runIpc() (kontrolcenter) eller fireIpc() (widget/overlay) i stedet for void ipc.",
        },
      ],
    },
  },
);

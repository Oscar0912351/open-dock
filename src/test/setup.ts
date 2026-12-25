import { afterEach } from "vitest";

// Only component tests have a DOM; loading Testing Library elsewhere is wasted work.
if (typeof document !== "undefined") {
  const { cleanup } = await import("@testing-library/react");
  afterEach(() => {
    cleanup();
  });
}

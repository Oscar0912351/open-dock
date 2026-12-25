// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { CrashBoundary, type CrashInfo } from "./CrashBoundary";

// React 19 act() kræver flaget for ikke at advare i tests.
(globalThis as Record<string, unknown>).IS_REACT_ACT_ENVIRONMENT = true;

function Thrower(): never {
  throw new Error("boom");
}

let container: HTMLDivElement;
let root: Root;

beforeEach(() => {
  container = document.createElement("div");
  document.body.appendChild(container);
});

afterEach(() => {
  act(() => root.unmount());
  container.remove();
  vi.restoreAllMocks();
});

function renderBoundary(resetKey: unknown, child: React.ReactNode) {
  let lastInfo: CrashInfo | null = null;
  act(() => {
    root = createRoot(container);
    root.render(
      <CrashBoundary
        context="test"
        resetKey={resetKey}
        fallback={(info) => {
          lastInfo = info;
          return <div data-testid="fallback">fejl-visning</div>;
        }}
      >
        {child}
      </CrashBoundary>,
    );
  });
  return { getInfo: () => lastInfo };
}

describe("CrashBoundary", () => {
  it("viser children når intet fejler", () => {
    renderBoundary("a", <div>indhold</div>);
    expect(container.textContent).toBe("indhold");
  });

  it("fanger render-fejl og viser fallback med fejlinfo", () => {
    vi.spyOn(console, "error").mockImplementation(() => {});
    const { getInfo } = renderBoundary("a", <Thrower />);
    expect(container.textContent).toBe("fejl-visning");
    expect(getInfo()?.error).toBeInstanceOf(Error);
    expect((getInfo()?.error as Error).message).toBe("boom");
  });

  it("nulstiller når resetKey ændrer sig", () => {
    vi.spyOn(console, "error").mockImplementation(() => {});
    renderBoundary("a", <Thrower />);
    expect(container.textContent).toBe("fejl-visning");
    act(() => {
      root.render(
        <CrashBoundary
          context="test"
          resetKey="b"
          fallback={() => <div>fejl-visning</div>}
        >
          <div>nyt indhold</div>
        </CrashBoundary>,
      );
    });
    expect(container.textContent).toBe("nyt indhold");
  });

  it("nulstiller via reset() fra fallback", () => {
    vi.spyOn(console, "error").mockImplementation(() => {});
    const { getInfo } = renderBoundary("a", <Thrower />);
    expect(container.textContent).toBe("fejl-visning");
    const reset = getInfo()?.reset;
    act(() => {
      root.render(
        <CrashBoundary context="test" fallback={() => <div>fejl-visning</div>}>
          <div>genoprettet</div>
        </CrashBoundary>,
      );
    });
    act(() => reset?.());
    expect(container.textContent).toBe("genoprettet");
  });
});

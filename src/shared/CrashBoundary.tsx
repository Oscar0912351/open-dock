import { Component, type ReactNode } from "react";
import { errorMessage, reportFailure } from "./logging";

export interface CrashInfo {
  error: unknown;
  componentStack: string | null;
  reset: () => void;
}

interface Props {
  context: string;
  fallback: (info: CrashInfo) => ReactNode;
  resetKey?: unknown;
  children: ReactNode;
}

interface State {
  error: unknown;
  componentStack: string | null;
}

/** Fejlgrænse der fanger render- og livscyklusfejl i undertræet og viser en
    rolig erstatning i stedet for en tom/bugget flade. Nulstilles automatisk
    når resetKey ændrer sig, eller manuelt via reset(). */
export class CrashBoundary extends Component<Props, State> {
  override state: State = { error: null, componentStack: null };

  static getDerivedStateFromError(error: unknown): State {
    return { error, componentStack: null };
  }

  override componentDidCatch(error: unknown, info: { componentStack?: string | null }) {
    const stack = info.componentStack?.slice(0, 2000) ?? null;
    this.setState({ componentStack: stack });
    reportFailure(
      `${this.props.context}: render-fejl`,
      `${errorMessage(error)}${stack ? `\n${stack}` : ""}`,
    );
  }

  override componentDidUpdate(prevProps: Props) {
    if (this.state.error !== null && prevProps.resetKey !== this.props.resetKey) {
      this.setState({ error: null, componentStack: null });
    }
  }

  private reset = () => {
    this.setState({ error: null, componentStack: null });
  };

  override render(): ReactNode {
    if (this.state.error !== null) {
      return this.props.fallback({
        error: this.state.error,
        componentStack: this.state.componentStack,
        reset: this.reset,
      });
    }
    return this.props.children;
  }
}

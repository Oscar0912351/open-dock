import React from "react";
import ReactDOM from "react-dom/client";
import "../shared/theme.css";
import "./control.css";
import { installDevtoolsShortcut, installErrorReporting } from "../shared/runtime";
import { CrashBoundary } from "../shared/CrashBoundary";
import { App } from "./App";
import { ControlCrash } from "./components/ControlCrash";

installErrorReporting("control");
installDevtoolsShortcut();
const root = document.getElementById("root");

if (root) {
  ReactDOM.createRoot(root).render(
    <React.StrictMode>
      <CrashBoundary context="control-root" fallback={(info) => <ControlCrash info={info} />}>
        <App />
      </CrashBoundary>
    </React.StrictMode>,
  );
}

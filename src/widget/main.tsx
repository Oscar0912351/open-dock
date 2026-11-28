import React from "react";
import ReactDOM from "react-dom/client";
import "../shared/theme.css";
import { installDevtoolsShortcut, installErrorReporting } from "../shared/runtime";
import { CrashBoundary } from "../shared/CrashBoundary";
import { WidgetApp } from "./App";
import { WidgetRootCrash } from "./components/WidgetRootCrash";

installErrorReporting("widget");
installDevtoolsShortcut();
const id = new URLSearchParams(window.location.search).get("id") ?? "";
const root = document.getElementById("root");

if (root) {
  ReactDOM.createRoot(root).render(
    <React.StrictMode>
      <CrashBoundary context="widget-root" fallback={(info) => <WidgetRootCrash info={info} />}>
        <WidgetApp id={id} />
      </CrashBoundary>
    </React.StrictMode>,
  );
}

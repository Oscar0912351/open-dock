import { useCallback, useEffect, useRef, useState } from "react";
import type { ControlTheme, WhatsNew } from "../shared/bindings";
import { t } from "../shared/i18n";
import { DockLogo } from "../shared/icons/DockLogo";
import { WeatherSprite } from "../shared/icons/WeatherSprite";
import { ipc, windowControls } from "../shared/ipc";
import { reportFailure } from "../shared/logging";
import { useTauriEvent } from "../shared/hooks/useTauriEvent";
import { Sidebar } from "./components/Sidebar";
import { TitleBar } from "./components/TitleBar";
import { WhatsNewDrawer } from "./components/WhatsNew";
import { ToastStack } from "./components/Toast";
import { Desktop } from "./routes/Desktop";
import { Gallery } from "./routes/Gallery";
import { Onboarding } from "./routes/Onboarding";
import { Settings } from "./routes/Settings";
import { Wallpapers } from "./routes/Wallpapers";
import { runIpc } from "./runIpc";
import { initControlStore, useControlStore } from "./store";

const onWindowResized = (cb: (payload: void) => void) => windowControls.onResized(() => cb());

export function App() {
  const onboarded = useControlStore((s) => s.config?.onboarded);
  const controlTheme = useControlStore((s) => s.config?.general.controlTheme);
  const route = useControlStore((s) => s.route);
  const setRoute = useControlStore((s) => s.setRoute);
  const isWindows11 = useControlStore((s) => s.isWindows11);
  const locale = useControlStore((s) => s.locale);

  const showOnboarding = onboarded === false;
  const uiTheme: ControlTheme = controlTheme ?? "dark";
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    return initControlStore();
  }, []);

  // Noter fra en netop gennemført opdatering vises én gang, når kontrolcentret
  // åbner efter genstarten. Rust sletter dem først, når de er lukket.
  const [whatsNew, setWhatsNew] = useState<WhatsNew | null>(null);
  useEffect(() => {
    if (onboarded !== true) return;
    let cancelled = false;
    void ipc
      .updateWhatsNew()
      .then((next) => {
        if (!cancelled) setWhatsNew(next);
      })
      .catch((reason: unknown) => reportFailure("update_whats_new", reason));
    return () => {
      cancelled = true;
    };
  }, [onboarded]);
  const closeWhatsNew = useCallback(() => {
    setWhatsNew(null);
    runIpc(ipc.updateWhatsNewDismiss(), "update_whats_new_dismiss");
  }, []);

  useEffect(() => {
    document.documentElement.lang = locale;
  }, [locale]);

  useEffect(() => {
    document.documentElement.dataset.uiTheme = uiTheme;
    document.documentElement.style.colorScheme = uiTheme;
  }, [uiTheme]);

  const resizeTimerRef = useRef<number | null>(null);
  const syncMaximized = useCallback(() => {
    void windowControls
      .isMaximized()
      .then((val) => setMaximized(val))
      .catch((reason: unknown) => reportFailure("window_is_maximized", reason));
  }, []);

  useEffect(() => {
    syncMaximized();
    return () => {
      if (resizeTimerRef.current !== null) window.clearTimeout(resizeTimerRef.current);
    };
  }, [syncMaximized]);

  // Resize-events fyrir i hælene under træk — maksimeret-tilstanden ændrer sig
  // først når træk-kasketten er stilnet af, så trailing-debounce er nok.
  useTauriEvent(onWindowResized, () => {
    if (resizeTimerRef.current !== null) window.clearTimeout(resizeTimerRef.current);
    resizeTimerRef.current = window.setTimeout(syncMaximized, 150);
  }, "window_on_resized");

  useEffect(() => {
    if (showOnboarding) return;
    const onKeyDown = (event: KeyboardEvent) => {
      const target = event.target as HTMLElement | null;
      const inInput = Boolean(
        target &&
          (target.tagName === "INPUT" ||
            target.tagName === "TEXTAREA" ||
            target.tagName === "SELECT" ||
            target.isContentEditable),
      );
      if (inInput) return;

      if (event.ctrlKey && !event.altKey && !event.shiftKey) {
        if (event.key === "1") {
          event.preventDefault();
          setRoute("gallery");
          return;
        }
        if (event.key === "2") {
          event.preventDefault();
          setRoute("desktop");
          return;
        }
        if (event.key === "3") {
          event.preventDefault();
          setRoute("wallpapers");
          return;
        }
        if (event.key === "4") {
          event.preventDefault();
          setRoute("settings");
          return;
        }
        if (event.key.toLowerCase() === "n") {
          event.preventDefault();
          setRoute("gallery");
          return;
        }
      }
    };

    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [showOnboarding, setRoute]);

  const shellClass = [
    "cc-window",
    !isWindows11 ? "is-win10" : "",
    maximized ? "is-maximized" : "",
    showOnboarding ? "is-onboarding" : "",
  ]
    .filter(Boolean)
    .join(" ");

  return (
    <section className={shellClass} data-ui-theme={uiTheme}>
      <WeatherSprite />
      <TitleBar
        maximized={maximized}
        showOnboarding={showOnboarding}
      />
      <div className="cc-body">
        <Sidebar />
        <main className="cc-main">
          {onboarded === undefined ? (
            <div className="cc-boot-placeholder" aria-hidden="true">
              <DockLogo size={36} />
            </div>
          ) : (
            <>
              {route === "gallery" && <Gallery key="gallery" />}
              {route === "desktop" && <Desktop key="desktop" />}
              {route === "wallpapers" && <Wallpapers key="wallpapers" />}
              {route === "settings" && <Settings key="settings" />}
            </>
          )}
        </main>
      </div>
      {showOnboarding && <Onboarding />}
      {whatsNew && (
        <WhatsNewDrawer
          open
          subtitle={t("whatsNew.updatedTo", { version: whatsNew.version })}
          releases={whatsNew.releases}
          onClose={closeWhatsNew}
        />
      )}
      <ToastStack />
    </section>
  );
}

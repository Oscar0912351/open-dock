import { useCallback, useSyncExternalStore } from "react";
import { reportFailure } from "../logging";
import { da } from "./da";

export type Messages = typeof da;
export type Locale = "da" | "en";
export type Interpolation = Record<string, string | number>;

/** Engelsk indlæses først ved behov som separat chunk — dansk er standard og
    skal ikke bære begge sprog i hvert widget-vindue. Indtil en er klar,
    falder translate tilbage på da. */
let enMessages: Messages | null = null;
let enPromise: Promise<void> | null = null;

export function loadLocale(locale: Locale): Promise<void> {
  if (locale === "da") return Promise.resolve();
  enPromise ??= import("./en").then((mod) => {
    enMessages = mod.en;
    listeners.forEach((listener) => listener());
  });
  return enPromise.catch((reason: unknown) => {
    enPromise = null;
    reportFailure("i18n loadLocale (en)", reason);
  });
}

function messagesFor(locale: Locale): Messages {
  return locale === "en" ? (enMessages ?? da) : da;
}

let currentLocale: Locale = "da";
const listeners = new Set<() => void>();

export function setLocale(locale: Locale) {
  if (locale === currentLocale) return;
  currentLocale = locale;
  if (locale === "en") void loadLocale("en");
  listeners.forEach((listener) => listener());
}

export function getLocale(): Locale {
  // Snapshot'et skal skifte, når de engelske tekster er klar, ikke før.
  return currentLocale === "en" && !enMessages ? "da" : currentLocale;
}

export function subscribeLocale(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function useLocale(): Locale {
  return useSyncExternalStore(subscribeLocale, getLocale, getLocale);
}

export function useT(): (key: string, values?: Interpolation) => string {
  const locale = useLocale();
  return useCallback(
    (key: string, values?: Interpolation) => translate(locale, key, values),
    [locale],
  );
}

export function translate(locale: Locale, key: string, values: Interpolation = {}): string {
  const source = key.split(".").reduce<unknown>((current, part) => {
    if (typeof current !== "object" || current === null || !(part in current)) return undefined;
    return (current as Record<string, unknown>)[part];
  }, messagesFor(locale));

  if (typeof source !== "string") return key;
  return source.replace(/\{(\w+)\}/g, (match, name: string) => {
    const value = values[name];
    return value === undefined ? match : String(value);
  });
}

export function t(key: string, values: Interpolation = {}): string {
  return translate(currentLocale, key, values);
}

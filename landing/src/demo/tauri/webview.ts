import { emit, emitTo, listen, once } from "./event";

export const webview = { label: "demo", listen, once, emit, emitTo };
export type Webview = typeof webview;

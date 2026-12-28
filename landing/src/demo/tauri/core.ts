import { handleCommand } from "../backend";

export type InvokeOptions = { headers?: Record<string, string> };

export function invoke<T>(command: string, args?: Record<string, unknown>, _options?: InvokeOptions): Promise<T> {
  return handleCommand(command, args ?? {}) as Promise<T>;
}

export function convertFileSrc(path: string): string {
  return path;
}

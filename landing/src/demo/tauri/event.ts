export type Event<T> = { event: string; id: number; payload: T };
export type EventCallback<T> = (event: Event<T>) => void;
export type EventTarget = { kind: string; label?: string };
export type UnlistenFn = () => void;

const listeners = new Map<string, Set<EventCallback<never>>>();

export function listen<T>(name: string, callback: EventCallback<T>): Promise<UnlistenFn> {
  const set = listeners.get(name) ?? new Set();
  listeners.set(name, set);
  set.add(callback as EventCallback<never>);
  return Promise.resolve(() => void set.delete(callback as EventCallback<never>));
}

export function once<T>(name: string, callback: EventCallback<T>): Promise<UnlistenFn> {
  let unlisten: UnlistenFn = () => {};
  return listen<T>(name, (event) => {
    unlisten();
    callback(event);
  }).then((dispose) => (unlisten = dispose));
}

export function emit(name: string, payload?: unknown): Promise<void> {
  for (const callback of [...(listeners.get(name) ?? [])]) {
    (callback as EventCallback<unknown>)({ event: name, id: 0, payload });
  }
  return Promise.resolve();
}

export function emitTo(_target: EventTarget | string, name: string, payload?: unknown): Promise<void> {
  return emit(name, payload);
}

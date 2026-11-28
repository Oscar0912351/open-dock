import type { DiscordLevels, MediaLevels } from "../shared/bindings";
import { on } from "../shared/ipc";
import { reportFailure } from "../shared/logging";

// Refcounted delte abonnementer på niveau-events: én lytter pr. vindue uanset
// hvor mange equalizere/speak-bars der er monteret. Den seneste payload caches
// og gives straks til nye abonnenter, så de ikke blinker ved gen-mount.

type Unsubscribe = () => void;
type Listener<T> = (callback: (payload: T) => void) => Promise<() => void>;

function makeShared<T>(listen: Listener<T>, context: string) {
  let count = 0;
  let unlisten: (() => void) | null = null;
  let opening = false;
  let last: T | null = null;
  const subscribers = new Set<(payload: T) => void>();

  return function subscribe(callback: (payload: T) => void): Unsubscribe {
    subscribers.add(callback);
    count += 1;
    if (last !== null) {
      callback(last);
    }
    if (!unlisten && !opening) {
      opening = true;
      listen((payload) => {
        last = payload;
        for (const cb of subscribers) cb(payload);
      }).then(
        (dispose) => {
          opening = false;
          if (count === 0) {
            dispose();
            return;
          }
          unlisten = dispose;
        },
        (reason: unknown) => {
          opening = false;
          reportFailure(context, reason);
        },
      );
    }
    return () => {
      subscribers.delete(callback);
      count = Math.max(0, count - 1);
      if (count === 0) {
        unlisten?.();
        unlisten = null;
      }
    };
  };
}

export const subscribeMediaLevels = makeShared<MediaLevels>(
  (cb) => on.mediaLevels(cb),
  "provider://media-levels",
);

export const subscribeDiscordLevels = makeShared<DiscordLevels>(
  (cb) => on.discordLevels(cb),
  "provider://discord-levels",
);

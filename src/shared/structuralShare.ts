/**
 * Structural sharing i TanStack-stil: hvis `next` er deep-equal med `prev`
 * returneres `prev` uændret (samme reference → ingen re-render). Ellers
 * returneres en ny beholder der genbruger de af `prev`s børn der er
 * deep-equal, så nedstrøms selektorer på uændrede grene bevarer identitet.
 */
export function replaceEqualDeep<T>(prev: T, next: T): T {
  if (prev === next) return prev;

  if (Array.isArray(prev) && Array.isArray(next)) {
    let equalItems = 0;
    const copy = next.map((item, index) => {
      const shared = index < prev.length ? replaceEqualDeep(prev[index], item) : item;
      if (shared === prev[index] && index < prev.length) equalItems += 1;
      return shared;
    });
    if (prev.length === next.length && equalItems === prev.length) return prev;
    return copy as T;
  }

  if (isPlainObject(prev) && isPlainObject(next)) {
    const nextKeys = Object.keys(next);
    let equalItems = 0;
    const copy: Record<string, unknown> = {};
    for (const key of nextKeys) {
      const shared = replaceEqualDeep(
        (prev as Record<string, unknown>)[key],
        (next as Record<string, unknown>)[key],
      );
      if (shared === (prev as Record<string, unknown>)[key] && key in (prev as object)) {
        equalItems += 1;
      }
      copy[key] = shared;
    }
    if (Object.keys(prev).length === nextKeys.length && equalItems === nextKeys.length) {
      return prev;
    }
    return copy as T;
  }

  return next;
}

function isPlainObject(value: unknown): value is Record<string, unknown> {
  if (typeof value !== "object" || value === null) return false;
  const proto = Object.getPrototypeOf(value);
  return proto === Object.prototype || proto === null;
}

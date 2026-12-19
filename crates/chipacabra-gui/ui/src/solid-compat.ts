/**
 * Compatibility shim for lucide-solid built against Solid 1.
 *
 * Solid 2 no longer exports splitProps, so the icon package gets this lazy
 * getter-based splitter instead. Property reads stay reactive because they
 * forward to the original props object.
 */
export function splitProps<T extends Record<PropertyKey, unknown>, K extends keyof T>(
  props: T,
  keys: readonly K[],
): [Pick<T, K>, Omit<T, K>] {
  const selected = new Set<PropertyKey>(keys);
  const picked = {} as Pick<T, K>;
  for (const key of keys) {
    Object.defineProperty(picked, key, {
      enumerable: true,
      configurable: true,
      get: () => props[key],
    });
  }
  const rest = new Proxy({} as Omit<T, K>, {
    get(_target, key) {
      return selected.has(key) ? undefined : props[key];
    },
    has(_target, key) {
      return !selected.has(key) && key in props;
    },
    ownKeys() {
      return Reflect.ownKeys(props).filter((key) => !selected.has(key));
    },
    getOwnPropertyDescriptor(_target, key) {
      if (selected.has(key) || !Object.prototype.hasOwnProperty.call(props, key)) {
        return undefined;
      }
      return {
        enumerable: true,
        configurable: true,
        get: () => props[key as keyof T],
      };
    },
  });
  return [picked, rest];
}

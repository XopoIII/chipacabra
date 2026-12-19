import { describe, expect, it } from "vitest";
import { splitProps } from "./solid-compat";

describe("splitProps compatibility shim", () => {
  it("splits selected props lazily and forwards the rest", () => {
    const props: Record<string, unknown> = { selected: 1, rest: 2 };
    const [picked, remaining] = splitProps(props, ["selected"]);
    const rest = remaining as Record<PropertyKey, unknown>;

    expect(picked.selected).toBe(1);
    expect(rest.rest).toBe(2);
    expect(rest.selected).toBeUndefined();
    expect("selected" in rest).toBe(false);
    expect("rest" in rest).toBe(true);
    expect("missing" in rest).toBe(false);
    expect(Object.keys(rest)).toEqual(["rest"]);
    expect(Object.getOwnPropertyDescriptor(rest, "selected")).toBeUndefined();
    expect(Object.getOwnPropertyDescriptor(rest, "missing")).toBeUndefined();
    expect(Object.getOwnPropertyDescriptor(rest, "rest")?.get?.()).toBe(2);

    props.rest = 3;
    expect(rest.rest).toBe(3);
    expect(picked.selected).toBe(1);
  });
});

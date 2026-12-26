// A release may add to the public API; it may not take anything away. The record is test/data/api_surface.json
// (update it with `node --experimental-strip-types test/api_surface.ts --update`, which refuses to record a loss).
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { collect, merge, parse, problems, RECORD, type Surface, sameType } from "./api_surface.ts";

const recorded = (): Surface => JSON.parse(readFileSync(RECORD, "utf8")) as Surface;
const clone = (s: Surface): Surface => structuredClone(s);

describe("public API of the TypeScript package", () => {
  it("lost nothing a user of the recorded surface relies on", () => {
    const lost = problems(recorded(), collect());
    expect(lost, `the public API lost something:\n  ${lost.join("\n  ")}`).toEqual([]);
  });

  it("records both entry points, the errors and the main classes", () => {
    const r = recorded();
    expect(Object.keys(r.index ?? {})).toEqual(expect.arrayContaining(["NetDecimal", "MidpointRounding", "total", "mean", "dot"]));
    expect(Object.keys(r.wire ?? {})).toEqual(expect.arrayContaining(["dumps", "loads", "NetDate", "NetDateTime", "Double", "Raw"]));
    expect(Object.keys(r.errors ?? {})).toEqual(expect.arrayContaining(["OverflowError", "DivideByZeroError", "FormatError"]));
  });
});

describe("the checker itself", () => {
  it("lets a frozen object gain entries but not lose or change one", () => {
    const one = 'Readonly<{ readonly A: "a"; }>';
    expect(sameType(one, 'Readonly<{ readonly A: "a"; readonly B: "b"; }>')).toBe(true);
    expect(sameType('Readonly<{ readonly A: "a"; readonly B: "b"; }>', one)).toBe(false);
    expect(sameType(one, 'Readonly<{ readonly A: "x"; }>')).toBe(false);
    expect(sameType("string", "number")).toBe(false);
  });

  const base = parse(`
    export interface Options { a?: number; }
    export declare class C {
      constructor(value?: string);
      static make(x: number, opts?: { k?: number }): C;
      get size(): number;
      readonly name: string;
      run(first: string, second?: number): void;
    }
    export declare function f(a: string, b?: number): string;
    export declare const K: number;
  `);
  const surface = (items: typeof base): Surface => ({ index: items });
  const fresh = () => clone(surface(base));

  it("reads classes, getters, static methods, optional parameters and interfaces", () => {
    const c = base.C;
    expect(c?.members?.["static make"]?.params).toEqual([
      ["x", false, "number"],
      ["opts", true, "{ k?: number }"],
    ]);
    expect(c?.members?.["get size"]?.kind).toBe("getter");
    expect(c?.members?.name?.readonly).toBe(true);
    expect(base.Options?.members?.a?.optional).toBe(true);
  });

  it("allows additions: a member, an export, an optional parameter", () => {
    const now = fresh();
    now.index!.C!.members!.extra = { kind: "method", static: false, optional: false, params: [], type: "void" };
    now.index!.C!.members!.run!.params!.push(["third", true, "boolean"]);
    now.index!.g = { kind: "function", params: [], type: "void" };
    expect(problems(fresh(), now)).toEqual([]);
  });

  it("notices a removed export", () => {
    const now = fresh();
    delete now.index!.f;
    expect(problems(fresh(), now)).toContain("index: f was removed");
  });

  it("notices a removed member", () => {
    const now = fresh();
    delete now.index!.C!.members!["get size"];
    expect(problems(fresh(), now).join()).toContain("C.get size was removed");
  });

  it("notices a renamed or moved parameter", () => {
    const now = fresh();
    now.index!.f!.params![0]![0] = "renamed";
    expect(problems(fresh(), now).join()).toContain("renamed or moved");
  });

  it("notices a new required parameter", () => {
    const now = fresh();
    now.index!.f!.params!.push(["c", false, "number"]);
    expect(problems(fresh(), now).join()).toContain("has no default");
  });

  it("notices an optional parameter that became required", () => {
    const now = fresh();
    now.index!.f!.params![1]![1] = false;
    expect(problems(fresh(), now).join()).toContain("lost its '?'");
  });

  it("notices a changed type", () => {
    const now = fresh();
    now.index!.K!.type = "string";
    expect(problems(fresh(), now).join()).toContain("type changed");
  });

  it("notices a new required property of an options object, but not an optional one", () => {
    const required = fresh();
    required.index!.Options!.members!.b = { kind: "property", static: false, readonly: false, optional: false, type: "string" };
    expect(problems(fresh(), required).join()).toContain("new required property");
    const optional = fresh();
    optional.index!.Options!.members!.b = { kind: "property", static: false, readonly: false, optional: true, type: "string" };
    expect(problems(fresh(), optional)).toEqual([]);
  });

  it("merges additions into a record without losing what it had", () => {
    const now = fresh();
    now.index!.g = { kind: "function", params: [], type: "void" };
    const merged = merge(fresh(), now);
    expect(Object.keys(merged.index!)).toEqual(expect.arrayContaining(["C", "f", "g"]));
  });
});

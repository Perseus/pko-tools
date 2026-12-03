import { describe, expect, it } from "vitest";
import { resolveBootstrapRoute } from "./appRoute";

describe("resolveBootstrapRoute", () => {
  it("sends first-time users to project creation", () => {
    expect(resolveBootstrapRoute(0, "/")).toBe("/project-creator");
  });

  it("lands existing projects on characters instead of a blank root", () => {
    expect(resolveBootstrapRoute(1, "/")).toBe("/characters");
  });

  it("keeps the first project form open without redirecting it to itself", () => {
    expect(resolveBootstrapRoute(0, "/project-creator")).toBeNull();
  });

  it("keeps explicit deep links in place", () => {
    expect(resolveBootstrapRoute(1, "/items")).toBeNull();
  });
});

import { describe, expect, it } from "vitest";
import { buildLicenceList, npmLicence, npmPackageDir, repositoryUrl, rustPackages } from "../../tools/licences.mjs";

describe("licence list tool", () => {
  it("finds the npm package of a bundled module", () => {
    expect(npmPackageDir("/app/node_modules/svelte/src/internal/client/index.js")).toBe("/app/node_modules/svelte");
    expect(npmPackageDir("/app/node_modules/@fontsource/lexend/400.css?inline")).toBe("/app/node_modules/@fontsource/lexend");
    expect(npmPackageDir("\0/app/node_modules/a/node_modules/b/x.js")).toBe("/app/node_modules/a/node_modules/b");
    expect(npmPackageDir("C:\\app\\node_modules\\clsx\\dist\\clsx.mjs")).toBe("C:/app/node_modules/clsx");
    expect(npmPackageDir("/app/src/lib/about.ts")).toBeNull();
    expect(npmPackageDir("/app/node_modules/@scope")).toBeNull();
  });

  it("reads every way a package states its licence", () => {
    expect(npmLicence({ license: "MIT" })).toBe("MIT");
    expect(npmLicence({ license: { type: "ISC" } })).toBe("ISC");
    expect(npmLicence({ licenses: [{ type: "MIT" }, "Apache-2.0"] })).toBe("MIT OR Apache-2.0");
    expect(npmLicence({})).toBe("");
  });

  it("keeps only plain https source links", () => {
    expect(repositoryUrl("git+https://github.com/sveltejs/svelte.git")).toBe("https://github.com/sveltejs/svelte");
    expect(repositoryUrl({ url: "github:maplibre/maplibre-gl-js" })).toBe("https://github.com/maplibre/maplibre-gl-js");
    expect(repositoryUrl("lukeed/clsx")).toBe("https://github.com/lukeed/clsx");
    expect(repositoryUrl("javascript:alert(1)")).toBe("");
    expect(repositoryUrl(undefined)).toBe("");
  });

  it("follows only normal Rust dependencies from the app itself", () => {
    const meta = {
      resolve: {
        root: "app",
        nodes: [
          { id: "app", deps: [{ pkg: "tokio", dep_kinds: [{ kind: null }] }, { pkg: "cc", dep_kinds: [{ kind: "build" }] }, { pkg: "test-only", dep_kinds: [{ kind: "dev" }] }] },
          { id: "tokio", deps: [{ pkg: "bytes", dep_kinds: [{ kind: null }] }] },
          { id: "bytes", deps: [{ pkg: "tokio", dep_kinds: [{ kind: null }] }] },
          { id: "cc", deps: [] },
          { id: "test-only", deps: [] },
        ],
      },
      packages: [
        { id: "app", name: "app", version: "0.1.0", license: "MIT", manifest_path: "/app/Cargo.toml" },
        { id: "tokio", name: "tokio", version: "1.0.0", license: "MIT", repository: "https://github.com/tokio-rs/tokio", manifest_path: "/r/tokio/Cargo.toml" },
        { id: "bytes", name: "bytes", version: "1.1.0", license: null, license_file: "LICENSE", manifest_path: "/r/bytes/Cargo.toml" },
        { id: "cc", name: "cc", version: "1.0.0", license: "MIT", manifest_path: "/r/cc/Cargo.toml" },
        { id: "test-only", name: "test-only", version: "1.0.0", license: "MIT", manifest_path: "/r/t/Cargo.toml" },
      ],
    };
    const crates = rustPackages(meta);
    expect(crates.map((c: { name: string }) => c.name).sort()).toEqual(["bytes", "tokio"]);
    expect(crates.find((c: { name: string }) => c.name === "bytes")?.licence).toBe("see licence file");
    expect(crates.find((c: { name: string }) => c.name === "tokio")?.dir).toBe("/r/tokio");
  });

  it("stores identical licence texts once and sorts by name", () => {
    const texts: Record<string, string[]> = { "/a": ["MIT text"], "/b": ["MIT text", "Apache text"], "/c": [] };
    const list = buildLicenceList(
      {
        npm: [{ name: "zeta", version: "1.0.0", licence: "MIT", repository: "", dir: "/a" }],
        rust: [
          { name: "beta", version: "2.0.0", licence: "MIT OR Apache-2.0", repository: "", dir: "/b" },
          { name: "alpha", version: "1.0.0", licence: "MIT", repository: "", dir: "/c" },
          { name: "alpha", version: "1.0.0", licence: "MIT", repository: "", dir: "/c" },
        ],
      },
      (dir: string) => texts[dir],
    );
    expect(list.rust.map((p: { name: string }) => p.name)).toEqual(["alpha", "beta"]);
    expect(Object.keys(list.texts)).toHaveLength(2);
    expect(list.npm[0].texts[0]).toBe(list.rust[1].texts[0]);
    expect(list.npm[0]).not.toHaveProperty("dir");
  });
});

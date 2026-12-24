// @ts-nocheck: a plain JavaScript build tool, run by Node; Node type definitions are not installed.
// The list of all packages in a release (SBOM), in the CycloneDX form that tools for vulnerabilities
// and licences read. It holds what the About view shows, from the same list (licences.json, made with
// every build by tools/licences.mjs): the npm packages in the pages and the Rust crates in the app.
// Programs that only help building or testing are not in it.
// Form: https://cyclonedx.org/docs/1.6/json/

import { randomUUID } from "node:crypto";

export const SBOM = "sbom.cdx.json";

/** The address of a package in the form every such tool knows: https://github.com/package-url/purl-spec */
export function packageUrl({ source, name, version }) {
  const type = source === "rust" ? "cargo" : "npm";
  return `pkg:${type}/${name.split("/").map(encodeURIComponent).join("/")}@${encodeURIComponent(version)}`;
}

/** Older Rust crates write "MIT/Apache-2.0"; the official form is "MIT OR Apache-2.0". */
function licence(text) {
  const expression = text.trim().replace(/\s*\/\s*/g, " OR ");
  if (!expression) return {};
  // Anything else than names with AND, OR and WITH is not an expression, only a name.
  const known = /^[\w.+()-]+( (AND|OR|WITH) [\w.+()-]+)*$/.test(expression);
  return { licenses: [known ? { expression } : { license: { name: text.trim() } }] };
}

function component(p) {
  const purl = packageUrl(p);
  return {
    type: "library",
    "bom-ref": purl,
    name: p.name,
    version: p.version,
    purl,
    ...licence(p.licence),
    ...(p.repository ? { externalReferences: [{ type: "vcs", url: p.repository }] } : {}),
  };
}

/**
 * `list`: licences.json of this build. `commit`: the exact code it was built from.
 * `tools`: the programs that built it, with their versions.
 */
export function sbom({ list, version, commit, repository, date, tools = {}, id = randomUUID() }) {
  if (!list?.npm?.length || !list?.rust?.length) throw new Error("The list of packages of this build is empty.");
  const app = "companion-for-multiviewer";
  return {
    $schema: "http://cyclonedx.org/schema/bom-1.6.schema.json",
    bomFormat: "CycloneDX",
    specVersion: "1.6",
    serialNumber: `urn:uuid:${id}`,
    version: 1,
    metadata: {
      timestamp: date.toISOString(),
      component: {
        type: "application",
        "bom-ref": app,
        name: "Companion for MultiViewer",
        version,
        licenses: [{ expression: "MIT" }],
        externalReferences: [{ type: "vcs", url: `${repository}/tree/${commit}` }],
      },
      properties: [
        { name: "companion:commit", value: commit },
        { name: "companion:target", value: list.target },
        ...Object.entries(tools).map(([name, value]) => ({ name: `companion:${name}`, value })),
      ],
    },
    components: [...list.npm, ...list.rust].map(component),
  };
}

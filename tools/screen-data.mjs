// Vernieuwt de voorbeelddata van de schermtests (src/screens/data/*.json): de echte
// kern draait even tegen de nagebootste MultiViewer. Nodig als de kern iets nieuws of
// iets anders naar de vensters stuurt. Duurt ongeveer anderhalve minuut.
// Gebruik: npm run screens:data
import { spawn, spawnSync } from "node:child_process";
import { once } from "node:events";
import { mkdirSync } from "node:fs";
import { fileURLToPath } from "node:url";

const path = (p) => fileURLToPath(new URL(`../${p}`, import.meta.url));
const SETS = [
  // Een race die nat wordt: gevechten, pitstops, banden en crossover.
  { name: "race", port: 10171, seconds: 85, env: { MODE: "race", WET: "1" } },
  { name: "quali", port: 10172, seconds: 30, env: { MODE: "quali" } },
  // Wisselende vlaggen en berichten van de wedstrijdleiding.
  { name: "flags", port: 10173, seconds: 45, env: { MODE: "cycle" } },
];
const TEST = ["test", "--manifest-path", path("src-tauri/Cargo.toml"), "--test", "screen_data"];

mkdirSync(path("build"), { recursive: true }); // Tauri wil deze map zien bij het compileren.
mkdirSync(path("src/screens/data"), { recursive: true });
if (spawnSync("cargo", [...TEST, "--no-run"], { stdio: "inherit" }).status !== 0) process.exit(1);

const codes = await Promise.all(
  SETS.map(async ({ name, port, seconds, env }) => {
    const mock = spawn(process.execPath, [path("tools/mock-multiviewer.mjs")], {
      env: { ...process.env, ...env, PORT: String(port) },
      stdio: ["ignore", "pipe", "inherit"],
    });
    await once(mock.stdout, "data");
    mock.stdout.resume();
    const nowhere = "http://127.0.0.1:9"; // Geen internet: alleen de nagebootste data telt.
    const run = spawn("cargo", [...TEST, "--", "--ignored"], {
      env: {
        ...process.env,
        COMPANION_MOCK_URL: `http://127.0.0.1:${port}/api/graphql`,
        COMPANION_MOCK_SECONDS: String(seconds),
        COMPANION_SCREEN_DATA: path(`src/screens/data/${name}.json`),
        COMPANION_OPENF1_URL: nowhere,
        COMPANION_CIRCUIT_URL: nowhere,
      },
      stdio: "inherit",
    });
    const [code] = await once(run, "exit");
    mock.kill();
    return code;
  }),
);
process.exit(codes.every((c) => c === 0) ? 0 : 1);

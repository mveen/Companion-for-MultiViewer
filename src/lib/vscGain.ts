// How much less a stop under the Virtual Safety Car costs at a circuit, by F1 circuit key.
//
// The values come from OpenF1 and have its licence (CC BY-NC-SA 4.0), which is stricter than the
// MIT licence of the code. That is why they are apart, in the folder openf1. Whoever cannot use them
// deletes that folder: then everything still builds and works, with the share from the settings
// instead (`stopCost` in safetyCar.ts), as at a circuit where nothing was measured.

/** Seconds saved against a normal stop, and from how many stops that was measured. */
export type VscGain = { gain: number; stops: number };
type Measured = { circuits: Record<string, VscGain> };

/** The table out of the files that were found: none after the folder was deleted. */
export function gainsFrom(files: Record<string, Measured>): Readonly<Record<number, VscGain>> {
  const all = Object.values(files).flatMap((file) => Object.entries(file.circuits));
  return Object.fromEntries(all.map(([key, { gain, stops }]) => [Number(key), { gain, stops }]));
}

// Not an import: that would fail without the file.
export const VSC_GAIN_BY_CIRCUIT = gainsFrom(import.meta.glob<Measured>("./openf1/vsc-pit-loss.json", { eager: true, import: "default" }));

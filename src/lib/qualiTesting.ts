// For the tests: the core works out what is still to come on a flying lap (lap_estimate.rs).
import type { QualiCar } from "./coreTypes";

/** The car with its best remaining sectors as what is still to come, unless the test gave a time. */
export function withRest(car: QualiCar): QualiCar {
  const rest = car.bestSectors.slice(car.sectors.filter((s) => s !== null).length);
  const sum = rest.reduce<number | null>((total, s) => (total === null || s === null ? null : total + s), 0);
  return { ...car, rest: car.rest ?? (car.phase === "lap" && car.sectors[0] !== null ? sum : null) };
}

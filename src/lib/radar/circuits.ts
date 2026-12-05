// The circuits the radar window knows. Keys are F1's circuit keys (as in
// SessionInfo.Meeting.Circuit.Key), checked against api.openf1.org and
// api.multiviewer.app on 4 Dec 2026.

/**
 * `radar`: LibreWXR has real ground radar there. `estimate`: it fills the area
 * from satellite and weather models, which must never be shown as radar.
 */
export type RadarKind = "radar" | "estimate";

export type Circuit = {
  key: number;
  name: string;
  lat: number;
  lon: number;
  kind: RadarKind;
  /** Where the data comes from (has to be credited on screen). */
  source: string;
};

const OPERA = "EUMETNET OPERA";
const ESTIMATE = "NOAA satellite / ECMWF";

function radar(key: number, name: string, lat: number, lon: number, source: string): Circuit {
  return { key, name, lat, lon, kind: "radar", source };
}
function estimate(key: number, name: string, lat: number, lon: number): Circuit {
  return { key, name, lat, lon, kind: "estimate", source: ESTIMATE };
}

export const CIRCUITS: readonly Circuit[] = [
  estimate(63, "Bahrain", 26.0325, 50.5106),
  estimate(149, "Jeddah", 21.6319, 39.1044),
  estimate(10, "Melbourne", -37.8497, 144.968),
  radar(46, "Suzuka", 34.8431, 136.541, "JMA"),
  estimate(49, "Shanghai", 31.3389, 121.22),
  radar(151, "Miami", 25.9581, -80.2389, "NOAA MRMS"),
  radar(23, "Montreal", 45.5017, -73.5267, "ECCC"),
  radar(22, "Monaco", 43.7347, 7.4206, OPERA),
  radar(147, "Portimão", 37.227, -8.6267, OPERA),
  radar(2, "Silverstone", 52.0733, -1.0147, OPERA),
  radar(19, "Spielberg", 47.2197, 14.7647, OPERA),
  radar(7, "Spa-Francorchamps", 50.4372, 5.9714, OPERA),
  radar(4, "Budapest", 47.5817, 19.2506, OPERA),
  radar(39, "Monza", 45.6206, 9.2894, "Protezione Civile (CC BY-SA 4.0)"),
  radar(153, "Madrid", 40.4657, -3.6168, OPERA),
  estimate(144, "Baku", 40.3725, 49.8533),
  estimate(59, "Istanbul", 40.9517, 29.405),
  radar(61, "Singapore", 1.2914, 103.864, "MET Malaysia"),
  radar(9, "Austin", 30.1328, -97.6411, "NOAA MRMS"),
  estimate(65, "Mexico City", 19.4042, -99.0907),
  estimate(14, "São Paulo", -23.7036, -46.6997),
  radar(152, "Las Vegas", 36.1147, -115.1728, "NOAA MRMS"),
  estimate(150, "Lusail", 25.49, 51.4542),
  estimate(70, "Yas Marina", 24.4672, 54.6031),
  // Not on the 2027 calendar, but common in replays.
  radar(55, "Zandvoort", 52.3888, 4.5409, OPERA),
  radar(15, "Barcelona", 41.57, 2.2611, OPERA),
  radar(6, "Imola", 44.3439, 11.7167, "Protezione Civile (CC BY-SA 4.0)"),
];

export function circuitByKey(key: number | null | undefined): Circuit | null {
  return CIRCUITS.find((c) => c.key === key) ?? null;
}

/** "auto" follows the session; a number is the circuit the user picked. */
export type CircuitChoice = "auto" | number;

export function chosenCircuit(choice: CircuitChoice, sessionKey: number | null): Circuit | null {
  return circuitByKey(choice === "auto" ? sessionKey : choice);
}

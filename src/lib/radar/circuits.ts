// The circuits the radar window knows. Keys are F1's circuit keys (as in
// SessionInfo.Meeting.Circuit.Key), checked against api.openf1.org and
// api.multiviewer.app on 4 Dec 2026.

/**
 * `radar`: LibreWXR has real ground radar there. `estimate`: it fills the area
 * from satellite and weather models, which must never be shown as radar.
 */
export type RadarKind = "radar" | "estimate";

/**
 * Which forecast model Open-Meteo is asked for, and how fine it is there.
 * Each pair was compared with the named model's own answer on 5 Dec 2026.
 * `model: null`: Open-Meteo's own choice, treated as a coarse global model.
 * `quarters`: the model itself calculates per 15 minutes; otherwise the service
 * spreads hourly values over the quarters.
 */
export type ForecastModel = { model: string | null; km: number | null; quarters: boolean };

const ICON_D2: ForecastModel = { model: "icon_seamless", km: 2, quarters: true };
const ICON_EU: ForecastModel = { model: "icon_seamless", km: 7, quarters: false };
const UKV: ForecastModel = { model: "ukmo_seamless", km: 2, quarters: false };
const AROME: ForecastModel = { model: "meteofrance_seamless", km: 2, quarters: true };
const HRRR: ForecastModel = { model: "gfs_seamless", km: 3, quarters: true };
const JMA_MSM: ForecastModel = { model: "jma_seamless", km: 5, quarters: false };
const GLOBAL: ForecastModel = { model: null, km: null, quarters: false };

export type Circuit = {
  key: number;
  name: string;
  lat: number;
  lon: number;
  kind: RadarKind;
  /** Where the data comes from (has to be credited on screen). */
  source: string;
  forecast: ForecastModel;
  /** Estimate circuits where RainViewer does have real radar for the past. */
  realPast?: true;
};

const OPERA = "EUMETNET OPERA";
const ESTIMATE = "NOAA satellite / ECMWF";

function radar(key: number, name: string, lat: number, lon: number, source: string, forecast: ForecastModel): Circuit {
  return { key, name, lat, lon, kind: "radar", source, forecast };
}
function estimate(key: number, name: string, lat: number, lon: number, forecast: ForecastModel): Circuit {
  return { key, name, lat, lon, kind: "estimate", source: ESTIMATE, forecast };
}
function pastRadar(circuit: Circuit): Circuit {
  return { ...circuit, realPast: true };
}

export const CIRCUITS: readonly Circuit[] = [
  estimate(63, "Bahrain", 26.0325, 50.5106, GLOBAL),
  estimate(149, "Jeddah", 21.6319, 39.1044, GLOBAL),
  pastRadar(estimate(10, "Melbourne", -37.8497, 144.968, GLOBAL)),
  radar(46, "Suzuka", 34.8431, 136.541, "JMA", JMA_MSM),
  pastRadar(estimate(49, "Shanghai", 31.3389, 121.22, JMA_MSM)),
  radar(151, "Miami", 25.9581, -80.2389, "NOAA MRMS", HRRR),
  radar(23, "Montreal", 45.5017, -73.5267, "ECCC", HRRR),
  radar(22, "Monaco", 43.7347, 7.4206, OPERA, ICON_D2),
  radar(147, "Portimão", 37.227, -8.6267, OPERA, ICON_EU),
  radar(2, "Silverstone", 52.0733, -1.0147, OPERA, UKV),
  radar(19, "Spielberg", 47.2197, 14.7647, OPERA, ICON_D2),
  radar(7, "Spa-Francorchamps", 50.4372, 5.9714, OPERA, ICON_D2),
  radar(4, "Budapest", 47.5817, 19.2506, OPERA, ICON_EU),
  radar(39, "Monza", 45.6206, 9.2894, "Protezione Civile (CC BY-SA 4.0)", ICON_D2),
  radar(153, "Madrid", 40.4657, -3.6168, OPERA, AROME),
  estimate(144, "Baku", 40.3725, 49.8533, ICON_EU),
  pastRadar(estimate(59, "Istanbul", 40.9517, 29.405, ICON_EU)),
  radar(61, "Singapore", 1.2914, 103.864, "MET Malaysia", GLOBAL),
  radar(9, "Austin", 30.1328, -97.6411, "NOAA MRMS", HRRR),
  pastRadar(estimate(65, "Mexico City", 19.4042, -99.0907, GLOBAL)),
  pastRadar(estimate(14, "São Paulo", -23.7036, -46.6997, GLOBAL)),
  radar(152, "Las Vegas", 36.1147, -115.1728, "NOAA MRMS", HRRR),
  estimate(150, "Lusail", 25.49, 51.4542, GLOBAL),
  estimate(70, "Yas Marina", 24.4672, 54.6031, GLOBAL),
  // Not on the 2027 calendar, but common in replays.
  radar(55, "Zandvoort", 52.3888, 4.5409, OPERA, ICON_D2),
  radar(15, "Barcelona", 41.57, 2.2611, OPERA, AROME),
  radar(6, "Imola", 44.3439, 11.7167, "Protezione Civile (CC BY-SA 4.0)", ICON_D2),
];

export function circuitByKey(key: number | null | undefined): Circuit | null {
  return CIRCUITS.find((c) => c.key === key) ?? null;
}

/** "auto" follows the session; a number is the circuit the user picked. */
export type CircuitChoice = "auto" | number;

export function chosenCircuit(choice: CircuitChoice, sessionKey: number | null): Circuit | null {
  return circuitByKey(choice === "auto" ? sessionKey : choice);
}

// Which colour a window shows. Pure functions, covered by tone.test.ts.

export type Tone = "green" | "yellow" | "orange" | "red" | "blue" | "bw" | "neutral";

export type TrackState =
  | "allClear"
  | "yellow"
  | "safetyCar"
  | "red"
  | "virtualSafetyCar"
  | "virtualSafetyCarEnding"
  | "unknown";

export function trackTone(track: TrackState): Tone {
  switch (track) {
    case "allClear":
      return "green";
    case "yellow":
      return "yellow";
    case "safetyCar":
    case "virtualSafetyCar":
    case "virtualSafetyCarEnding":
      return "orange";
    case "red":
      return "red";
    default:
      return "neutral";
  }
}

/** Colour for a race control message, based on its flag and category. */
export function messageTone(message: {
  flag?: string | null;
  category?: string | null;
}): Tone {
  const category = (message.category ?? "").toUpperCase();
  const flag = (message.flag ?? "").toUpperCase();

  if (category.includes("SAFETYCAR")) return "orange";
  if (flag.includes("YELLOW")) return "yellow";
  if (flag === "RED") return "red";
  if (flag === "GREEN" || flag === "CLEAR" || flag === "OPEN") return "green";
  if (flag === "BLUE") return "blue";
  if (flag.includes("ORANGE")) return "orange"; // "BLACK AND ORANGE" before "BLACK"
  if (flag.includes("BLACK") || flag.includes("CHEQUERED")) return "bw";
  return "neutral";
}

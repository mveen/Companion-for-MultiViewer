// A driver's name you can click: he lights up in every window, and My driver shows him. The core
// remembers who it is (clicked.rs). Used as attributes: `<b {...driverName(car.number, car.colour)}>`.
import { invoke } from "@tauri-apps/api/core";
import "./clicked.css";
import { i18n } from "./i18n/i18n.svelte";
import { live } from "./live.svelte";
import { readableColour } from "./rcm";

let press = (number: string): void => {
  invoke("click_driver", { number }).catch((e) => console.error("click_driver", e));
};

/** The phone has no `invoke`: it sends the click its own way. */
export function clickWith(send: (number: string) => void) {
  press = send;
}

export const clickDriver = (number: string) => press(number);

/** `name`: the full name, for the hint, where only the abbreviation is shown. */
export function driverName(number: string, colour = "", name = "") {
  const lit = live.clicked === number;
  const hint = i18n.t(lit ? "driver.unlight" : "driver.light");
  return {
    role: "button",
    tabindex: 0,
    "aria-pressed": lit,
    "data-driver": number,
    "data-clicked": lit ? "" : undefined,
    // Clicking a name uses the window, it does not unlock it.
    "data-no-unlock": "",
    title: name ? `${name} · ${hint}` : hint,
    style: colour ? `color: ${readableColour(colour)}` : undefined,
    onclick: () => press(number),
    onkeydown: (e: KeyboardEvent) => {
      // A real button turns these keys into a click by itself.
      if ((e.key !== "Enter" && e.key !== " ") || e.currentTarget instanceof HTMLButtonElement) return;
      e.preventDefault();
      press(number);
    },
  };
}

/** For a row that is about one driver: the strip in his team colour when he was clicked. */
export function driverRow(number: string | undefined, colour = "") {
  if (!number || live.clicked !== number) return {};
  return { "data-clicked-row": "", style: `--team: ${colour ? readableColour(colour) : "var(--text)"}` };
}

/** The clicked driver, if he is one of these. */
export function clickedOf<T extends { number: string }>(drivers: readonly T[]): T | undefined {
  return drivers.find((d) => d.number === live.clicked);
}

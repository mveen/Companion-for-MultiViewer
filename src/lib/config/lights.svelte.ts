// The lights in the settings window: what the core says about the Hue Bridge, and the
// buttons to find it, pair with it and try a situation.
import { invoke } from "@tauri-apps/api/core";
import { listenAll } from "../events";
import type { FoundBridge, HueRoom, LightsSettings, LightsStatus, Situation } from "../lights";
import { settings } from "../settings.svelte";

class Lights {
  status = $state<LightsStatus | null>(null);
  rooms = $state<HueRoom[] | null>(null);
  found = $state<FoundBridge[] | null>(null);
  /** What is going on: looking for a Bridge, or waiting for its button at this address. */
  busy = $state<"" | "find" | "pair" | "rooms">("");
  /** Why the last button did not work (a HueError). */
  error = $state<string>("");

  start(): () => void {
    void invoke<LightsStatus>("lights_status")
      .then((s) => (this.status = s))
      .catch(() => {});
    return listenAll({ lights: (s) => (this.status = s as LightsStatus) });
  }

  /** The lights follow these settings; the core gets them at the start and after each change. */
  send() {
    void invoke("set_lights_config", { config: $state.snapshot(settings.value.lights) }).catch(() => {});
  }

  update(patch: Partial<LightsSettings>) {
    settings.update({ lights: { ...settings.value.lights, ...patch } });
  }

  private async during(what: "find" | "pair" | "rooms", work: () => Promise<void>) {
    this.busy = what;
    this.error = "";
    try {
      await work();
    } catch (e) {
      this.error = String(e);
    }
    this.busy = "";
  }

  find() {
    return this.during("find", async () => {
      this.found = await invoke<FoundBridge[]>("lights_find");
    });
  }

  async pair(address: string) {
    await this.during("pair", async () => {
      this.status = await invoke<LightsStatus>("lights_pair", { address });
    });
    if (this.status?.bridge && !this.error) await this.loadRooms();
  }

  loadRooms() {
    return this.during("rooms", async () => {
      this.rooms = await invoke<HueRoom[]>("lights_rooms");
    });
  }

  /** Forgets the Bridge and what was chosen in it; the colours stay. */
  forget() {
    return this.during("pair", async () => {
      this.status = await invoke<LightsStatus>("lights_forget");
      this.rooms = null;
      this.found = null;
      this.update({ enabled: false, group: "", base: null });
    });
  }

  /** Shows a situation for a moment; without one: turns the usual light on. */
  try(situation: Situation | null) {
    void invoke("lights_preview", { situation }).catch((e) => (this.error = String(e)));
  }
}

export const lights = new Lights();

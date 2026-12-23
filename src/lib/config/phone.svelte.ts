// The page "Phone" in the settings window: what the core says about the phone's connection.
import { invoke } from "@tauri-apps/api/core";
import { listenAll } from "../events";

export type PhoneDoor = { interface: string; address: string; qr: string; size: number };
export type PhoneStatus = { enabled: boolean; error: "port" | null; phones: number; addresses: PhoneDoor[] };

class Phone {
  status = $state<PhoneStatus | null>(null);
  busy = $state(false);
  error = $state("");

  start(): () => void {
    void this.refresh();
    return listenAll({ phone: () => void this.refresh() });
  }

  async refresh() {
    try {
      this.status = await invoke<PhoneStatus>("phone_status");
    } catch {
      /* keeps what it knew */
    }
  }

  enable(on: boolean) {
    return this.#during(() => invoke<PhoneStatus>("phone_enable", { on }));
  }

  /** Every phone has to scan the new code. */
  unpair() {
    return this.#during(() => invoke<PhoneStatus>("phone_unpair"));
  }

  async #during(work: () => Promise<PhoneStatus>) {
    this.busy = true;
    this.error = "";
    try {
      this.status = await work();
    } catch (e) {
      this.error = String(e);
    }
    this.busy = false;
  }
}

export const phone = new Phone();

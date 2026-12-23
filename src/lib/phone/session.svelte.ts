// What several parts of the phone page need to know about the session and the video.
import { live } from "../live.svelte";
import { link } from "./link.svelte";
import { settings } from "../settings.svelte";

class Session {
  readonly field = $derived(live.connection?.kind === "connected" ? live.field : null);
  /** Chosen on the phone, else the first "My driver" on the Mac. */
  readonly number = $derived(link.saved.driver || settings.value.drivers.find(Boolean) || "");
  readonly car = $derived(this.field?.cars.find((c) => c.number === this.number) ?? null);
  /** There is a video to steer. */
  readonly video = $derived(!!live.sync && live.sync.state !== "noPlayers" && live.sync.state !== "offline");
  readonly paused = $derived(live.sync?.state === "paused");
  /** Rewinding and jumping only work in a replay. */
  readonly canJump = $derived(this.video && live.sync?.live === false);

  jump(at: number) {
    return link.act({ do: "jump", at: Math.round(at), before: settings.value.jumpSeconds });
  }
}

export const session = new Session();

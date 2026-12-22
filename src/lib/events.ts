import { listen } from "@tauri-apps/api/event";

/** Listens to several events of the core at once; returns a function that stops all of them. */
export function listenAll(handlers: Record<string, (payload: unknown) => void>): () => void {
  let alive = true;
  const stops: (() => void)[] = [];
  for (const [event, handler] of Object.entries(handlers)) {
    void listen(event, (e) => handler(e.payload)).then((stop) => {
      if (alive) stops.push(stop);
      else stop();
    });
  }
  return () => {
    alive = false;
    for (const stop of stops) stop();
  };
}

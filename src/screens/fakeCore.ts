// Stands in for the Rust core in the screen tests: answers `invoke` and can send
// events. `installFakeCore` runs inside the page, so it can only use its argument.

export type FakeCore = {
  /** Label of the window, as in tauri.conf.json. */
  label: string;
  /** What each command answers; `{ fails: "reason" }` makes it fail. Any other command counts as a mistake. */
  answers: Record<string, unknown>;
  /** Put in localStorage before the page starts. */
  storage: Record<string, string>;
};

export type FakeWindow = {
  __emit: (event: string, payload: unknown) => number;
  /** What each command answers; a test can change it. */
  __answers: Record<string, unknown>;
  __unknownCommands: string[];
  /** Every command of the app the page called, with what it sent along. */
  __calls: { command: string; args: unknown }[];
  /** Every event the page sent itself. */
  __emitted: { event: string; payload: unknown }[];
};

export function installFakeCore({ label, answers, storage }: FakeCore) {
  type Handler = (data: unknown) => void;
  const callbacks = new Map<number, Handler>();
  const listeners = new Map<string, number[]>();
  const unknown: string[] = [];
  const calls: { command: string; args: unknown }[] = [];
  const emitted: { event: string; payload: unknown }[] = [];
  let next = 1;
  for (const [key, value] of Object.entries(storage)) localStorage.setItem(key, value);

  const internals = {
    metadata: { currentWindow: { label }, currentWebview: { windowLabel: label, label } },
    transformCallback(callback: Handler | undefined) {
      const id = next++;
      callbacks.set(id, (data) => callback?.(data));
      return id;
    },
    unregisterCallback: (id: number) => callbacks.delete(id),
    convertFileSrc: (path: string) => path,
    async invoke(command: string, args: { event: string; handler: number }) {
      if (command === "plugin:event|listen") {
        listeners.set(args.event, [...(listeners.get(args.event) ?? []), args.handler]);
        return args.handler;
      }
      if (command === "plugin:event|emit") emitted.push(args as unknown as { event: string; payload: unknown });
      // Window size, position and other parts of Tauri itself.
      if (command.startsWith("plugin:")) return null;
      if (!(command in answers)) {
        unknown.push(command);
        throw new Error(`unknown command: ${command}`);
      }
      calls.push({ command, args });
      const answer = answers[command];
      const reason = (answer as { fails?: string } | null)?.fails;
      // Not really an Error: Rust gives plain text, and the pages count on that.
      if (reason !== undefined) throw reason as unknown as Error;
      return answer;
    },
  };
  Object.assign(window, {
    __TAURI_INTERNALS__: internals,
    __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener: () => {} },
    __answers: answers,
    __unknownCommands: unknown,
    __calls: calls,
    __emitted: emitted,
    /** Sends an event to the page; returns how many listeners it reached. */
    __emit(event: string, payload: unknown) {
      const ids = listeners.get(event) ?? [];
      for (const id of ids) callbacks.get(id)?.({ event, id, payload });
      return ids.length;
    },
  });
}

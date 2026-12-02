// Shows items one at a time: each stays visible for a while, then disappears,
// then the next one follows. Pure logic (timers can be replaced), covered by displayQueue.test.ts.

export type DisplayQueueOptions<T> = {
  /** How long an item stays visible. Read again for every item, so a setting change applies to the next one. */
  showMs: () => number;
  /** Pause between two items. */
  gapMs: number;
  /** Waiting items beyond this number: the oldest are dropped. */
  maxQueued: number;
  /** Called with the item to show, or `null` to hide. */
  onChange: (item: T | null) => void;
};

export class DisplayQueue<T> {
  #queue: T[] = [];
  #busy = false;
  #timer: ReturnType<typeof setTimeout> | undefined;
  #options: DisplayQueueOptions<T>;

  constructor(options: DisplayQueueOptions<T>) {
    this.#options = options;
  }

  push(item: T) {
    if (!this.#busy) {
      this.#show(item);
      return;
    }
    this.#queue.push(item);
    while (this.#queue.length > this.#options.maxQueued) this.#queue.shift();
  }

  /** Hides what is visible and forgets everything that was waiting. */
  clear() {
    clearTimeout(this.#timer);
    this.#queue = [];
    if (this.#busy) this.#options.onChange(null);
    this.#busy = false;
  }

  #show(item: T) {
    this.#busy = true;
    this.#options.onChange(item);
    this.#timer = setTimeout(() => this.#hide(), Math.max(0, this.#options.showMs()));
  }

  #hide() {
    this.#options.onChange(null);
    this.#timer = setTimeout(() => this.#next(), Math.max(0, this.#options.gapMs));
  }

  #next() {
    const item = this.#queue.shift();
    if (item === undefined) this.#busy = false;
    else this.#show(item);
  }
}

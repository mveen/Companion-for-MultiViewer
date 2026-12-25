<script lang="ts">
  // The buttons above the list of moments: the filters, and Step away. They stay on one row: in
  // a narrower window they give up their words, the least needed first. What a choice does is up to the page.
  import { tick, untrack } from "svelte";
  import Icon from "../../lib/config/Icon.svelte";
  import { MOMENT_ICONS } from "../../lib/configIcons";
  import { i18n } from "../../lib/i18n/i18n.svelte";
  import { MOMENT_FILTERS, type MomentFilter } from "../../lib/race";

  type View = MomentFilter | "missed";

  let {
    filter,
    hasMissed,
    isAway,
    awayKey,
    toggling,
    onchoose,
    onaway,
  }: {
    filter: View;
    hasMissed: boolean;
    isAway: boolean;
    /** The shortcut for Step away, "" without one. */
    awayKey: string;
    toggling: boolean;
    onchoose: (next: View) => void;
    onaway: () => void;
  } = $props();

  /** What is given up at each step; a step includes all steps before it. */
  const AWAY_ICON = 1;
  const SHORT = 2;
  const ALL_ICON = 3;
  const ICONS = 4; // the chosen filter keeps its name, so you can see what the list shows
  const ONLY_ICONS = 5;

  let step = $state(0);
  let nav: HTMLElement | undefined = $state();

  const views = $derived<View[]>(hasMissed ? [...MOMENT_FILTERS, "missed"] : [...MOMENT_FILTERS]);

  function label(view: View) {
    if (step >= SHORT && view === "mine") return i18n.t("moments.mineShort");
    if (step >= SHORT && view === "missed") return i18n.t("moments.missedShort");
    return i18n.t(`moments.${view}`);
  }

  function named(view: View) {
    if (step >= ONLY_ICONS) return false;
    if (step >= ICONS) return view === filter;
    return step < ALL_ICON || view !== "all";
  }

  const awayText = $derived(i18n.t(isAway ? "moments.imBack" : "moments.stepAway"));
  const awayHint = $derived(awayKey ? i18n.t("moments.stepAwayHint", { key: awayKey }) : i18n.t("moments.stepAwayNoKey"));

  let round = 0;
  /** Starts with every word and drops one step at a time until the row fits, all before the window is drawn. */
  async function fit() {
    const mine = ++round;
    for (let next = 0; next <= ONLY_ICONS; next++) {
      step = next;
      await tick();
      if (mine !== round || !nav || nav.scrollWidth <= nav.clientWidth) return;
    }
  }

  // Another language, choice or button changes the width of the row.
  $effect(() => {
    void [filter, hasMissed, awayText, awayKey, i18n.locale];
    untrack(() => void fit());
  });

  // So do another window or text size, and the font when it arrives.
  $effect(() => {
    if (!nav) return;
    const again = () => void fit();
    const observer = new ResizeObserver(again);
    observer.observe(nav);
    document.fonts.addEventListener("loadingdone", again);
    return () => {
      observer.disconnect();
      document.fonts.removeEventListener("loadingdone", again);
    };
  });
</script>

<nav bind:this={nav} class={{ tight: step >= ICONS, wrap: step === ONLY_ICONS }} data-no-unlock>
  {#each views as view (view)}
    {const name = $derived(i18n.t(`moments.${view}`))}
    <button class={{ on: filter === view, missed: view === "missed" }} aria-pressed={filter === view} aria-label={name} title={named(view) && label(view) === name ? undefined : name} onclick={() => onchoose(view)}>
      <Icon d={MOMENT_ICONS[view]} size="1.4em" />{#if named(view)}<span>{label(view)}</span>{/if}
    </button>
  {/each}
  <button class={["away", { active: isAway }]} disabled={toggling} aria-label={awayText} title={step >= AWAY_ICON ? `${awayText}. ${awayHint}` : awayHint} onclick={onaway}>
    <Icon d={MOMENT_ICONS.away} size="1.4em" />{#if step < AWAY_ICON}<span>{awayText}</span>{#if awayKey}<kbd>{awayKey}</kbd>{/if}{/if}
  </button>
</nav>

<style>
  nav {
    flex: none;
    display: flex;
    gap: 0.4em;
    padding: 0.5em 0.8em;
    overflow: hidden;
    cursor: default;
  }
  /* Very large text in a small window: even the icons need a second row. */
  nav.wrap {
    flex-wrap: wrap;
  }
  button {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 0.45em;
    padding: 0.3em 0.5em;
    border: 1px solid var(--hairline);
    border-radius: var(--corner);
    background: transparent;
    color: inherit;
    font: inherit;
    font-size: var(--size-small);
    white-space: nowrap;
    cursor: pointer;
  }
  .tight {
    gap: 0.3em;
  }
  .tight button {
    gap: 0.35em;
    padding-inline: 0.4em;
  }
  button:disabled {
    cursor: default;
  }
  button:focus-visible {
    outline: 2px solid var(--focus);
    outline-offset: -2px;
  }
  button.on {
    border-color: var(--control-on);
    background: var(--message-blue);
  }
  /* "What I missed" stands out: yellow, like a flag you should look at. */
  button.missed {
    border-color: var(--alert-yellow);
    color: var(--alert-yellow);
  }
  button.missed.on {
    background: var(--alert-yellow);
    color: var(--ink);
    font-weight: 700;
  }
  button.away {
    margin-left: auto;
  }
  button.away.active {
    border-color: var(--alert-yellow);
    background: var(--panel-raised);
  }
  kbd {
    font: inherit;
    color: var(--text-muted);
  }
</style>

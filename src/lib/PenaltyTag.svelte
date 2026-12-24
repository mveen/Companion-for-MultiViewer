<script lang="ts">
  // "+5 s" behind a driver's name: a time penalty he still has to serve.
  import { i18n } from "./i18n/i18n.svelte";

  let { seconds }: { seconds: number | undefined } = $props();
</script>

{#if seconds}<span class="penalty" title={i18n.t("penalty.open", { s: seconds })}>+{seconds} s</span>{/if}

<style>
  .penalty {
    margin-left: 0.35em;
    padding: 0.05em 0.35em;
    border-radius: var(--corner);
    background: var(--bad-bg);
    color: var(--bad-soft);
    font-size: var(--size-small, 13px);
    font-weight: 700;
    white-space: nowrap;
  }
</style>

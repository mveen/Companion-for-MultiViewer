<script lang="ts">
  let { locale }: { locale: string } = $props();
</script>

<svg class="flag" width="24" height="16" viewBox="0 0 24 16" aria-hidden="true">
  <clipPath id="flag-clip"><rect width="24" height="16" rx="2.5" /></clipPath>
  <g clip-path="url(#flag-clip)">
    {#if locale === "nl"}
      <rect width="24" height="5.34" fill="#ae1c28" />
      <rect y="5.33" width="24" height="5.34" fill="#ffffff" />
      <rect y="10.66" width="24" height="5.34" fill="#21468b" />
    {:else}
      <!-- United Kingdom: the app's English is British English. -->
      <rect width="24" height="16" fill="#012169" />
      <path d="M0 0L24 16M24 0L0 16" stroke="#ffffff" stroke-width="3.2" />
      <path d="M0 0L24 16M24 0L0 16" stroke="#c8102e" stroke-width="1.1" />
      <path d="M12 0v16M0 8h24" stroke="#ffffff" stroke-width="5" />
      <path d="M12 0v16M0 8h24" stroke="#c8102e" stroke-width="3" />
    {/if}
  </g>
  <rect x="0.5" y="0.5" width="23" height="15" rx="2" fill="none" stroke="rgba(0,0,0,0.25)" />
</svg>

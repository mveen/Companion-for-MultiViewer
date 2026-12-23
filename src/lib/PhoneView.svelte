<script lang="ts">
  // The page "Phone" in the settings window: switch it on, scan the code, unpair.
  import { onMount } from "svelte";
  import { phone } from "./config/phone.svelte";
  import Switch from "./config/Switch.svelte";
  import { i18n } from "./i18n/i18n.svelte";

  /** The address can change while this page is open (another network, a cable). */
  const LOOK_MS = 5000;

  const status = $derived(phone.status);
  const on = $derived(status?.enabled ?? false);
  let picked = $state("");
  const door = $derived(status?.addresses.find((a) => a.interface === picked) ?? status?.addresses[0] ?? null);

  const line = $derived.by(() => {
    if (!on) return { tone: "", text: i18n.t("phone.line.off") };
    if (status?.error) return { tone: "warn", text: i18n.t("phone.line.port") };
    if (!door) return { tone: "warn", text: i18n.t("phone.line.noNetwork") };
    const n = status?.phones ?? 0;
    if (n === 0) return { tone: "ok", text: i18n.t("phone.line.ready") };
    return { tone: "ok", text: n === 1 ? i18n.t("phone.line.one") : i18n.t("phone.line.many", { n }) };
  });

  onMount(() => {
    void phone.refresh();
    const timer = setInterval(() => void phone.refresh(), LOOK_MS);
    return () => clearInterval(timer);
  });
</script>

<div class="view">
  <section class="panel page" aria-labelledby="ph-title">
    <div class="head">
      <div class="grow">
        <h2 id="ph-title">{i18n.t("phone.title")}</h2>
        <p class="muted">{i18n.t("phone.intro")}</p>
      </div>
      <Switch {on} labelledby="ph-title" disabled={phone.busy || !status} onclick={() => phone.enable(!on)} />
    </div>
    <p class="say {line.tone}" role="status"><span class="dot"></span><span>{line.text}</span></p>
    {#if phone.error}<p class="say warn" role="alert"><span class="dot"></span><span>{phone.error}</span></p>{/if}
  </section>

  {#if on && door}
    <section class="panel page pair" aria-labelledby="ph-pair">
      <svg class="qr" viewBox="-4 -4 {door.size + 8} {door.size + 8}" role="img" aria-label={i18n.t("phone.qr")} shape-rendering="crispEdges">
        <rect x="-4" y="-4" width="100%" height="100%" fill="#fff" />
        <path d={door.qr} fill="#000" />
      </svg>
      <div class="grow steps">
        <h2 id="ph-pair">{i18n.t("phone.pair")}</h2>
        <ol>
          <li>{i18n.t("phone.step.wifi")}</li>
          <li>{i18n.t("phone.step.scan")}</li>
          <li>{i18n.t("phone.step.home")}</li>
        </ol>
        <p class="muted">{i18n.t("phone.private")}</p>
        <div class="setup-row">
          {#if (status?.addresses.length ?? 0) > 1}
            <label for="ph-door">{i18n.t("phone.address")}</label>
            <div class="select">
              <select id="ph-door" value={door.interface} onchange={(e) => (picked = e.currentTarget.value)}>
                {#each status?.addresses ?? [] as a (a.interface)}<option value={a.interface}>{a.address} ({a.interface})</option>{/each}
              </select>
            </div>
          {:else}
            <span class="muted">{i18n.t("phone.address")}: {door.address}</span>
          {/if}
        </div>
      </div>
    </section>
  {/if}

  {#if on}
    <section class="panel page" aria-labelledby="ph-help">
      <h2 id="ph-help">{i18n.t("phone.help")}</h2>
      <ul>
        <li>{i18n.t("phone.help.vpn")} {i18n.t("phone.help.proton")}</li>
        <li>{i18n.t("phone.help.firewall")}</li>
        <li>{i18n.t("phone.help.moved")}</li>
      </ul>
      <div class="setup-row sub">
        <button class="ghost" disabled={phone.busy} onclick={() => phone.unpair()}>{i18n.t("phone.unpair")}</button>
        <span class="muted grow">{i18n.t("phone.unpairHint")}</span>
      </div>
    </section>
  {/if}
</div>

<style>
  .view {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .head {
    display: flex;
    align-items: flex-start;
    gap: 14px;
  }
  .head .muted {
    margin-top: 3px;
    max-width: 90ch;
  }
  .pair {
    flex-direction: row;
    flex-wrap: wrap;
    gap: 22px;
  }
  .qr {
    flex: none;
    width: 240px;
    height: 240px;
    border-radius: 8px;
  }
  .steps {
    flex: 1 1 260px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  ol,
  .view ul {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding-left: 20px;
    color: var(--c-soft);
  }
</style>

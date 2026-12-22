<script lang="ts">
  // One setting: its name, and a number to raise or lower. Something that is not a
  // number is ignored; the settings store keeps it within its limits.
  import Stepper from "./Stepper.svelte";

  type Props = { id: string; text: string; value: number; min: number; max: number; set: (n: number) => void; step?: number };
  let { id, text, value, min, max, set, step = 1 }: Props = $props();
</script>

<div class="row">
  <span {id}>{text}</span>
  <Stepper {id} {value} {min} {max} {step} set={(n) => Number.isFinite(n) && set(n)} />
</div>

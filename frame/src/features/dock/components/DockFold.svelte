<script lang="ts">
  import * as m from "$shared/i18n/messages";
  import { ArrowDown01Icon, ArrowUp01Icon } from "@hugeicons/core-free-icons";
  import Icon from "$shared/ui/Icon";
  import { dockFold } from "../lib/dock-fold.svelte";

  const label = $derived(dockFold.folded ? m.rail_dock_show() : m.rail_dock_hide());
</script>

<!--
  The small handle over the profile in the compact rail of Mail, Calendar and
  Work (T-825). It stands where the rule does in Browse. The dock grows
  upwards, so folding what is above it never moves this or the profile.
-->
<button
  type="button"
  class="dock-fold"
  aria-expanded={!dockFold.folded}
  aria-label={label}
  title={label}
  onclick={() => dockFold.toggle()}
>
  <Icon icon={dockFold.folded ? ArrowUp01Icon : ArrowDown01Icon} size={12} />
</button>

<style>
  .dock-fold {
    display: grid;
    flex: none;
    place-items: center;
    width: 22px;
    height: 14px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-capsule);
    background: transparent;
    color: var(--color-faint);
    cursor: default;
    outline: none;
    transition:
      background-color var(--motion-instant) var(--ease-smooth),
      color var(--motion-instant) var(--ease-smooth);
  }

  .dock-fold:hover {
    background: var(--row-hover);
    color: var(--color-text);
  }

  .dock-fold:focus-visible {
    box-shadow: var(--shadow-field-focus);
  }
</style>

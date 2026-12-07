<script lang="ts">
  import * as m from "$shared/i18n/messages";
  import Select from "$shared/ui/Select";
  import { webext } from "$domain/webext";

  /** Which password manager fills this site, shown only with two or more
   *  password managers, where the desktop keeps the choice (Windows). It lives
   *  in its own chunk, loaded with the site panel, so the panel itself stays
   *  small. Its fixed height keeps the menu from changing size. */
  let { host }: { host: string } = $props();

  let managers = $derived(webext.managerChoices());
  let managerOptions = $derived([
    { value: "", label: m.address_site_manager_none() },
    ...managers.map((extension) => ({ value: extension.id, label: extension.name })),
  ]);
</script>

{#if managers.length >= 2 && webext.managerChoiceAvailable()}
  <div class="manager-row" data-testid="site-manager">
    <span class="label">{m.address_site_manager()}</span>
    <Select
      label={m.address_site_manager()}
      labelHidden
      options={managerOptions}
      value={webext.preferredFor(host) ?? ""}
      onchange={(next) => void webext.setPreferred(host, next === "" ? null : next)}
    />
  </div>
{/if}

<style>
  .manager-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    height: 36px;
    padding: 0 12px;
  }

  .manager-row :global(.ui-select) {
    min-width: 0;
    max-width: 60%;
  }

  .label {
    flex: 1;
    min-inline-size: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    text-wrap: balance;
  }
</style>

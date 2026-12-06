<script lang="ts">
  import { webext } from "$domain/webext";
  import Button from "$shared/ui/Button";
  import Field from "$shared/ui/Field";
  import IconButton from "$shared/ui/IconButton";
  import Select from "$shared/ui/Select";
  import * as m from "$shared/i18n/messages";
  import Cancel01Icon from "@hugeicons/core-free-icons/Cancel01Icon";

  // Shown only with two or more password managers, and only where the desktop
  // stores the choice (Windows).
  const managers = $derived(webext.managerChoices());
  const shown = $derived(managers.length >= 2 && webext.managerChoiceAvailable());
  const sites = $derived(
    Object.entries(webext.preferredSites()).sort(([first], [second]) =>
      first.localeCompare(second),
    ),
  );
  const managerOptions = $derived(
    managers.map((extension) => ({ value: extension.id, label: extension.name })),
  );
  const defaultOptions = $derived([
    { value: "", label: m.settings_passwords_default_none() },
    ...managerOptions,
  ]);

  let newSite = $state("");
  let newManager = $state<string | null>(null);
  let invalid = $state(false);
  const chosenManager = $derived(newManager ?? managers[0]?.id ?? "");

  // A website is a plain host: no scheme, path, port or wildcard. The desktop
  // refuses the same shapes.
  const HOST = /^[a-z0-9-]+(\.[a-z0-9-]+)+$/;

  async function add() {
    const host = webext.canonicalHost(newSite);
    if (!HOST.test(host) || chosenManager === "") {
      invalid = true;
      return;
    }
    invalid = false;
    await webext.setPreferred(host, chosenManager);
    if (webext.choiceError() === null) newSite = "";
  }
</script>

{#if shown}
  <section class="ps" data-testid="password-manager-sites">
    <h3 class="ps-title">{m.settings_passwords_sites_title()}</h3>
    <p class="ps-explain">{m.settings_passwords_sites_explain()}</p>

    <div class="ps-default">
      <Select
        label={m.settings_passwords_default()}
        options={defaultOptions}
        value={webext.defaultManager() ?? ""}
        onchange={(next) => void webext.setDefault(next === "" ? null : next)}
      />
    </div>

    {#if sites.length > 0}
      <ul class="ps-rows">
        {#each sites as [host, id] (host)}
          <li class="ps-row">
            <span class="ps-host">{host}</span>
            <Select
              label={m.address_site_manager()}
              labelHidden
              options={managerOptions}
              value={id}
              onchange={(next) => void webext.setPreferred(host, next)}
            />
            <IconButton
              icon={Cancel01Icon}
              size={14}
              buttonSize={26}
              label={m.settings_passwords_site_remove()}
              onclick={() => void webext.setPreferred(host, null)}
            />
          </li>
        {/each}
      </ul>
    {/if}

    <div class="ps-add">
      <Field
        label={m.settings_passwords_site_label()}
        placeholder="example.com"
        bind:value={newSite}
        error={invalid ? m.settings_passwords_site_invalid() : undefined}
        onkeydown={(event) => {
          if (event.key === "Enter") void add();
        }}
      />
      <Select
        label={m.address_site_manager()}
        options={managerOptions}
        value={chosenManager}
        onchange={(next) => (newManager = next)}
      />
      <Button disabled={sites.length >= webext.MAX_CHOICE_SITES} onclick={() => void add()}>
        {m.settings_passwords_site_add()}
      </Button>
    </div>
  </section>
{/if}

<style>
  .ps {
    display: grid;
    gap: 10px;
    padding: 12px 0;
  }

  .ps-title {
    margin: 0;
    font-size: var(--text-body);
    font-weight: 600;
  }

  .ps-explain {
    margin: 0;
    color: var(--color-muted);
  }

  .ps-rows {
    display: grid;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .ps-row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr) auto;
    align-items: center;
    gap: 8px;
  }

  .ps-host {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .ps-add {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr) auto;
    align-items: end;
    gap: 8px;
  }

  @media (max-width: 520px) {
    .ps-row,
    .ps-add {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>

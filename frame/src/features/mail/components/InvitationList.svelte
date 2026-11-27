<!--
  Loads every calendar invitation part of one message and renders one card per
  distinct event.
-->
<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { MailInvitationSet, type InvitationSource } from "$domain/mail-invitation";
  import InvitationCard from "./InvitationCard.svelte";

  let { sources }: { sources: readonly InvitationSource[] } = $props();

  // svelte-ignore state_referenced_locally
  const set = new MailInvitationSet(sources);
  onMount(() => void set.load());
  onDestroy(() => set.dispose());
</script>

{#each set.visible as card (card)}
  <InvitationCard {card} />
{/each}

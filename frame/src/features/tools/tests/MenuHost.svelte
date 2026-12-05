<script lang="ts">
  import "$styles/global.css";
  import { Delete02Icon, PaintBoardIcon, Settings02Icon } from "@hugeicons/core-free-icons";
  import type { MenuEntry } from "$shared/ui/Menu";
  import type { ToolKind } from "$shared/ipc/bindings";
  import ToolFrame from "../components/ToolFrame.svelte";

  // The real ToolFrame with a More menu of the shapes the tools give it: a
  // long label, a disabled row, a danger row and a row with a hint.
  let {
    tool = "ai",
    labels,
    closeLabel,
    width = 372,
    onclose = () => {},
  }: {
    tool?: ToolKind;
    labels: { styles: string; models: string; remove: string };
    closeLabel?: string;
    width?: number;
    onclose?: () => void;
  } = $props();
  const entries = $derived<MenuEntry[]>([
    { kind: "item", id: "styles", label: labels.styles, icon: PaintBoardIcon, disabled: true },
    { kind: "item", id: "models", label: labels.models, icon: Settings02Icon, hint: "ctrl+m" },
    { kind: "separator" },
    { kind: "item", id: "delete", label: labels.remove, icon: Delete02Icon, danger: true },
  ]);
  const draft = $state({
    query: "",
    filter: "all",
    title: "",
    draft: "",
    composing: false,
    submitted: false,
    scrollTop: 0,
  });
</script>

<aside class="host" style:inline-size="{width}px">
  <ToolFrame
    {tool}
    profile="p"
    state={draft}
    edit={(patch) => Object.assign(draft, patch)}
    {onclose}
    more={entries}
    {closeLabel}
    onmore={() => {}}
    caption={false}
  />
</aside>

<style>
  .host {
    display: flex;
    box-sizing: border-box;
    height: 560px;
    background: var(--color-chrome);
    color: var(--color-text);
  }
</style>

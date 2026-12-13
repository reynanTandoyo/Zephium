<script lang="ts" module>
  import type { IconSvgElement } from "@hugeicons/svelte";

  /** One of the icon-only quick actions drawn in a row above the list. */
  export type MenuAction = {
    id: string;
    label: string;
    icon: IconSvgElement;
    disabled?: boolean;
    danger?: boolean;
  };

  export function contextMenuTrigger(
    node: HTMLElement,
    openFn: (event: MouseEvent | KeyboardEvent) => void,
  ) {
    let handler = openFn;

    function onContextMenu(event: MouseEvent) {
      event.preventDefault();
      event.stopPropagation();
      handler(event);
    }

    function onKeyDown(event: KeyboardEvent) {
      if (event.key === "ContextMenu" || (event.shiftKey && event.key === "F10")) {
        event.preventDefault();
        event.stopPropagation();
        handler(event);
      }
    }

    node.addEventListener("contextmenu", onContextMenu);
    node.addEventListener("keydown", onKeyDown);

    return {
      update(next: (event: MouseEvent | KeyboardEvent) => void) {
        handler = next;
      },
      destroy() {
        node.removeEventListener("contextmenu", onContextMenu);
        node.removeEventListener("keydown", onKeyDown);
      },
    };
  }
</script>

<script lang="ts">
  import { DropdownMenu } from "bits-ui";
  import { ArrowRight01Icon } from "@hugeicons/core-free-icons";
  import Icon from "../Icon/Icon.svelte";
  import FavIcon from "../FavIcon/FavIcon.svelte";
  import Mark from "./Mark.svelte";
  import MenuStep from "./MenuStep.svelte";
  import type { MenuEntry } from "./Menu.svelte";
  import "./popover.css";
  import "./context-menu.css";
  import { menuMaterialFor } from "./material";
  import { reportMenuRects, type MenuRect } from "./float";
  import { tooltip } from "../Tooltip";

  let {
    label,
    entries,
    actions = [],
    contentClass = "",
    returnFocus,
    onselect,
    onopenchange,
  }: {
    label: string;
    entries: MenuEntry[];
    /** Icon-only quick actions for the top row; named by their label. */
    actions?: MenuAction[];
    contentClass?: string;
    returnFocus?: () => boolean;
    onselect: (id: string) => void;
    onopenchange?: (open: boolean) => void;
  } = $props();

  let isOpen = $state(false);
  let point = $state({ x: 0, y: 0 });
  let material = $state<"opaque" | undefined>();
  let opener: HTMLElement | null = null;

  const anchor = { getBoundingClientRect: () => new DOMRect(point.x, point.y, 0, 0) };

  const choosing = (list: MenuEntry[]) =>
    list.some((entry) => entry.kind === "item" && "checked" in entry);

  let contentClasses = $derived(["ui-menu ui-menu-scroll", contentClass].filter(Boolean).join(" "));

  const MAX_SURFACES = 4;

  // While open, the rectangles of the menu and its open submenus go to the
  // float handler, so native can bring the chrome over a page for them. A
  // frame loop, because positioning and the open animation move them.
  $effect(() => {
    if (!isOpen) return;
    let frame = 0;
    let last = "";
    const sample = () => {
      const rects: MenuRect[] = [];
      for (const node of document.querySelectorAll<HTMLElement>(
        '[data-context-menu][data-state="open"]',
      )) {
        if (rects.length >= MAX_SURFACES) break;
        const box = node.getBoundingClientRect();
        const x = Math.floor(box.left);
        const y = Math.floor(box.top);
        rects.push({
          x,
          y,
          width: Math.ceil(box.right) - x,
          height: Math.ceil(box.bottom) - y,
        });
      }
      const key = JSON.stringify(rects);
      if (key !== last) {
        last = key;
        reportMenuRects(rects);
      }
      frame = requestAnimationFrame(sample);
    };
    frame = requestAnimationFrame(sample);
    return () => {
      cancelAnimationFrame(frame);
      reportMenuRects([]);
    };
  });

  // A click on a page takes the keyboard from the chrome on Windows and never
  // reaches this document, so losing the window's focus closes the menu.
  $effect(() => {
    if (!isOpen) return;
    const close = () => {
      isOpen = false;
    };
    window.addEventListener("blur", close);
    return () => window.removeEventListener("blur", close);
  });

  /** ArrowLeft and ArrowRight walk the quick-action row; the rest is bits-ui's. */
  function rowKeys(event: KeyboardEvent) {
    if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
    const row =
      event.currentTarget instanceof HTMLElement
        ? event.currentTarget.closest(".ui-menu-actions")
        : null;
    if (!row) return;
    const buttons = [...row.querySelectorAll<HTMLElement>(".ui-menu-action")].filter(
      (button) =>
        button.getAttribute("aria-disabled") !== "true" && !button.hasAttribute("data-disabled"),
    );
    if (buttons.length === 0) return;
    event.preventDefault();
    event.stopPropagation();
    const here = buttons.findIndex((button) => button === document.activeElement);
    const step = event.key === "ArrowRight" ? 1 : -1;
    const next =
      here < 0
        ? step > 0
          ? 0
          : buttons.length - 1
        : (here + step + buttons.length) % buttons.length;
    buttons[next]?.focus();
  }

  export function open(event: MouseEvent | KeyboardEvent | { x: number; y: number }) {
    if ("x" in event && "y" in event) {
      opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
      point = { x: event.x, y: event.y };
    } else {
      const target =
        event.currentTarget instanceof HTMLElement
          ? event.currentTarget
          : event.target instanceof HTMLElement
            ? event.target
            : document.activeElement instanceof HTMLElement
              ? document.activeElement
              : null;
      opener = target;
      const isPointer =
        event instanceof MouseEvent &&
        (event.clientX !== 0 || event.clientY !== 0) &&
        event.detail !== 0;
      if (isPointer) {
        point = { x: event.clientX, y: event.clientY };
      } else if (target) {
        const box = target.getBoundingClientRect();
        point = { x: box.left + box.width / 2, y: box.top + box.height / 2 };
      } else {
        point = { x: 16, y: 16 };
      }
    }
    material = menuMaterialFor(opener);
    isOpen = true;
  }
</script>

{#snippet lead(entry: Extract<MenuEntry, { kind: "item" | "submenu" }>)}
  {#if "image" in entry && entry.image}
    <span class="ui-menu-icon" aria-hidden="true"
      ><img src={entry.image} width="16" height="16" alt="" draggable="false" /></span
    >
  {:else if "site" in entry && entry.site}
    <span class="ui-menu-icon" aria-hidden="true"
      ><FavIcon
        image={entry.site.image}
        tone={entry.site.tone}
        size={16}
        lit
        fallback={entry.icon}
      /></span
    >
  {:else if entry.icon}
    <span class="ui-menu-icon" aria-hidden="true"><Icon icon={entry.icon} size={15} /></span>
  {:else}
    <span class="ui-menu-icon" aria-hidden="true"></span>
  {/if}
{/snippet}

{#snippet list(items: MenuEntry[])}
  {@const choice = choosing(items)}
  {#each items as entry, index (index)}
    {#if entry.kind === "separator"}
      <DropdownMenu.Separator class="ui-menu-separator" />
    {:else if entry.kind === "heading"}
      <div class="ui-menu-heading" role="presentation">{entry.label}</div>
    {:else if entry.kind === "submenu"}
      <DropdownMenu.Sub>
        <DropdownMenu.SubTrigger class="ui-menu-item">
          {@render lead(entry)}
          {entry.label}
          <span class="ui-menu-chevron" aria-hidden="true"
            ><Icon icon={ArrowRight01Icon} size={12} strokeWidth={2} /></span
          >
        </DropdownMenu.SubTrigger>
        <DropdownMenu.Portal>
          <DropdownMenu.SubContent
            data-context-menu=""
            data-menu-material={material}
            class={`${contentClasses} ui-menu-sub`}
            sideOffset={4}
            collisionPadding={10}
          >
            <MenuStep dir="up" />
            {@render list(entry.entries)}
            <MenuStep dir="down" />
          </DropdownMenu.SubContent>
        </DropdownMenu.Portal>
      </DropdownMenu.Sub>
    {:else}
      {@const Item = "checked" in entry ? DropdownMenu.CheckboxItem : DropdownMenu.Item}
      <Item
        {..."checked" in entry ? { checked: entry.checked === true } : {}}
        class="ui-menu-item"
        textValue={entry.label}
        disabled={entry.disabled}
        data-danger={entry.danger || undefined}
        onSelect={() => onselect(entry.id)}
      >
        {@render lead(entry)}
        {entry.label}
        {#if entry.hint}<span class="ui-menu-hint" aria-hidden="true">{entry.hint}</span>{/if}
        {#if choice}<Mark on={entry.checked === true} />{/if}
      </Item>
    {/if}
  {/each}
{/snippet}

<DropdownMenu.Root
  bind:open={isOpen}
  onOpenChange={(next) => {
    onopenchange?.(next);
  }}
>
  <DropdownMenu.Portal>
    <DropdownMenu.Content
      data-context-menu=""
      data-menu-material={material}
      class={contentClasses}
      aria-label={label}
      customAnchor={anchor}
      side="bottom"
      align="start"
      sideOffset={2}
      collisionPadding={10}
      onCloseAutoFocus={(event) => {
        event.preventDefault();
        if ((!returnFocus || returnFocus()) && opener?.isConnected) {
          opener.focus();
        }
      }}
    >
      <MenuStep dir="up" />
      {#if actions.length > 0}
        <div class="ui-menu-actions" role="group" aria-label={label}>
          {#each actions as action (action.id)}
            <DropdownMenu.Item
              class="ui-menu-action"
              aria-label={action.label}
              textValue={action.label}
              disabled={action.disabled}
              data-danger={action.danger || undefined}
              onkeydown={rowKeys}
              onSelect={() => onselect(action.id)}
            >
              <span use:tooltip={{ label: action.label }} class="ui-menu-action-glyph">
                <Icon icon={action.icon} size={16} />
              </span>
            </DropdownMenu.Item>
          {/each}
        </div>
        {#if entries.length > 0}<DropdownMenu.Separator class="ui-menu-separator" />{/if}
      {/if}
      {@render list(entries)}
      <MenuStep dir="down" />
    </DropdownMenu.Content>
  </DropdownMenu.Portal>
</DropdownMenu.Root>

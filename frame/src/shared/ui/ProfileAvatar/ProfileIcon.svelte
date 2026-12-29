<script lang="ts">
  /** One of the 12 abstract profile icons (docs/fork-profile-icons.svg), by index 0 to 11.
   *  Drawn in currentColor, so the avatar ink colours it. */
  let { index, size }: { index: number; size: number } = $props();
</script>

<svg viewBox="0 0 24 24" width={size} height={size} aria-hidden="true">
  {#if index === 0}
    <!-- orbit --><circle cx="12" cy="12" r="3.6" fill="currentColor" /><ellipse
      cx="12"
      cy="12"
      rx="9.4"
      ry="4"
      transform="rotate(-35 12 12)"
      fill="none"
      stroke="currentColor"
      stroke-width="1.7"
    /><circle cx="19.3" cy="6.2" r="1.7" fill="currentColor" />
  {:else if index === 1}
    <!-- quarters --><path d="M11.2 11.2H3.5A7.7 7.7 0 0 1 11.2 3.5Z" fill="currentColor" /><path
      d="M12.8 3.5h7.7a7.7 7.7 0 0 1-7.7 7.7Z"
      fill="currentColor"
      opacity=".5"
    /><path d="M11.2 20.5H3.5a7.7 7.7 0 0 1 7.7-7.7Z" fill="currentColor" opacity=".5" /><path
      d="M12.8 12.8h7.7a7.7 7.7 0 0 1-7.7 7.7Z"
      fill="currentColor"
    />
  {:else if index === 2}
    <!-- tide --><g fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round"
      ><path d="M3.5 7.5c2.8-3 5.7-3 8.5 0s5.7 3 8.5 0" /><path
        d="M3.5 12.5c2.8-3 5.7-3 8.5 0s5.7 3 8.5 0"
        opacity=".7"
      /><path d="M3.5 17.5c2.8-3 5.7-3 8.5 0s5.7 3 8.5 0" opacity=".4" /></g
    >
  {:else if index === 3}
    <!-- overlap --><circle cx="9" cy="12" r="6" fill="currentColor" opacity=".55" /><circle
      cx="15"
      cy="12"
      r="6"
      fill="currentColor"
      opacity=".55"
    /><path d="M12 6.8a6 6 0 0 1 0 10.4a6 6 0 0 1 0-10.4Z" fill="currentColor" />
  {:else if index === 4}
    <!-- shift --><path d="M11.2 3.6a7 7 0 0 0 0 14Z" fill="currentColor" /><path
      d="M12.8 6.4a7 7 0 0 1 0 14Z"
      fill="currentColor"
      opacity=".55"
    />
  {:else if index === 5}
    <!-- interlock --><g
      fill="none"
      stroke="currentColor"
      stroke-width="3"
      stroke-linecap="round"
      stroke-linejoin="round"
      ><path d="M5 13.5V7.5A2.5 2.5 0 0 1 7.5 5h6" /><path
        d="M19 10.5v6a2.5 2.5 0 0 1-2.5 2.5h-6"
        opacity=".55"
      /></g
    ><rect
      x="9.7"
      y="9.7"
      width="4.6"
      height="4.6"
      rx="1.2"
      transform="rotate(45 12 12)"
      fill="currentColor"
    />
  {:else if index === 6}
    <!-- prism --><path d="M12 3.4 3.6 18.6 12 14.6Z" fill="currentColor" /><path
      d="M12 3.4 20.4 18.6 12 14.6Z"
      fill="currentColor"
      opacity=".55"
    /><path d="M3.6 18.6 12 14.6l8.4 4Z" fill="currentColor" opacity=".3" />
  {:else if index === 7}
    <!-- pinwheel --><g fill="currentColor"
      ><path d="M12 12V3.6c4.2 0 6.2 3.4 4.4 6.4Z" transform="rotate(0 12 12)" opacity="1" /><path
        d="M12 12V3.6c4.2 0 6.2 3.4 4.4 6.4Z"
        transform="rotate(90 12 12)"
        opacity="0.6"
      /><path
        d="M12 12V3.6c4.2 0 6.2 3.4 4.4 6.4Z"
        transform="rotate(180 12 12)"
        opacity="1"
      /><path
        d="M12 12V3.6c4.2 0 6.2 3.4 4.4 6.4Z"
        transform="rotate(270 12 12)"
        opacity="0.6"
      /></g
    >
  {:else if index === 8}
    <!-- slant --><g stroke="currentColor" stroke-width="3.4" stroke-linecap="round"
      ><path d="M5.2 13.8 10.4 5.6" opacity=".45" /><path d="M8.4 18.6 15.6 5.4" /><path
        d="M13.6 18.4 18.8 10.2"
        opacity=".7"
      /></g
    >
  {:else if index === 9}
    <!-- cascade --><g fill="currentColor"
      ><rect x="3.6" y="3.6" width="9.2" height="9.2" rx="2.6" opacity=".4" /><rect
        x="7.4"
        y="7.4"
        width="9.2"
        height="9.2"
        rx="2.6"
        opacity=".55"
      /><rect x="11.2" y="11.2" width="9.2" height="9.2" rx="2.6" /></g
    >
  {:else if index === 10}
    <!-- swing --><path
      d="M3.8 12a4.1 4.1 0 0 1 8.2 0"
      fill="none"
      stroke="currentColor"
      stroke-width="3.2"
      stroke-linecap="round"
    /><path
      d="M12 12a4.1 4.1 0 0 0 8.2 0"
      fill="none"
      stroke="currentColor"
      stroke-width="3.2"
      stroke-linecap="round"
      opacity=".55"
    /><circle cx="16.1" cy="8.2" r="2" fill="currentColor" /><circle
      cx="7.9"
      cy="15.8"
      r="2"
      fill="currentColor"
      opacity=".55"
    />
  {:else if index === 11}
    <!-- mosaic --><g fill="currentColor"
      ><circle cx="7.5" cy="7.5" r="3.9" /><path
        d="M12.6 11.4V6.2a2.6 2.6 0 0 1 2.6-2.6h5.2a7.8 7.8 0 0 1-7.8 7.8Z"
        opacity=".5"
      /><path
        d="M3.6 12.6h7.8v5.2a2.6 2.6 0 0 1-2.6 2.6H6.2a2.6 2.6 0 0 1-2.6-2.6Z"
        opacity=".5"
      /><path d="M12.6 20.4a7.8 7.8 0 0 1 7.8-7.8v7.8Z" /></g
    >
  {/if}
</svg>

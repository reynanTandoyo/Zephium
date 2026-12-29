<script lang="ts" module>
  /** The stored numbers of the 12 abstract icons (16 to 27); 0 to 15 are the old
   *  glyphs, which now show letters. Rust accepts symbols below 28. */
  export const AVATAR_SYMBOLS: readonly number[] = Array.from({ length: 12 }, (_, i) => 16 + i);
  export const AVATAR_COLORS = 10;

  /** Display-only: what to draw, already resolved by the caller. */
  export type ProfileAvatarView = {
    style: "initials" | "symbol" | "photo";
    color: number;
    symbol: number;
    initials: string;
    src: string | null;
    /** 0xRRGGBB the person chose; null or absent draws the numbered hue. */
    tint?: number | null;
  };
</script>

<script lang="ts">
  import ProfileIcon from "./ProfileIcon.svelte";
  import { tintInk, tintToHex, validTint } from "./tint";

  let {
    view,
    size = 32,
    label,
  }: { view: ProfileAvatarView; size?: number; label?: string } = $props();
  let broken = $state<string | null>(null);
  /** The person's own colour, when it is a valid one; it replaces the numbered hue. */
  const own = $derived(validTint(view.tint) ? view.tint : null);
  const photo = $derived(
    view.style === "photo" && view.src && broken !== view.src ? view.src : null,
  );
  const symbol = $derived(
    view.style === "symbol" && view.symbol >= 16 && view.symbol < 28 ? view.symbol - 16 : null,
  );
  const color = $derived(
    Number.isInteger(view.color) && view.color >= 0 && view.color < AVATAR_COLORS ? view.color : 0,
  );
</script>

<span
  class="profile-avatar"
  data-color={color}
  data-photo={photo ? "" : undefined}
  style:--avatar-size={`${size}px`}
  style:--avatar-top={own === null
    ? undefined
    : `color-mix(in oklab, ${tintToHex(own)} 82%, white)`}
  style:--avatar-bottom={own === null ? undefined : tintToHex(own)}
  style:color={own === null ? undefined : tintInk(own)}
  role={label ? "img" : undefined}
  aria-label={label}
  aria-hidden={label ? undefined : "true"}
  >{#if photo}<img
      src={photo}
      alt=""
      draggable="false"
      onerror={() => (broken = photo)}
    />{:else if symbol !== null}<ProfileIcon
      index={symbol}
      size={Math.round(size * 0.6)}
    />{:else}<span class="letters">{view.initials}</span>{/if}</span
>

<style>
  .profile-avatar {
    --avatar-top: var(--avatar-0-top);
    --avatar-bottom: var(--avatar-0-bottom);

    position: relative;
    display: grid;
    flex: none;
    overflow: hidden;
    inline-size: var(--avatar-size);
    block-size: var(--avatar-size);
    border-radius: 50%;
    background: linear-gradient(180deg, var(--avatar-top), var(--avatar-bottom));
    color: var(--avatar-ink);
    place-items: center;
    user-select: none;
  }

  /* A hairline keeps a pale photo or hue from melting into its ground. */
  .profile-avatar::after {
    position: absolute;
    border-radius: inherit;
    box-shadow: inset 0 0 0 0.5px var(--avatar-rim);
    content: "";
    inset: 0;
    pointer-events: none;
  }

  .profile-avatar[data-photo] {
    background: var(--color-fill-strong);
  }

  img {
    inline-size: 100%;
    block-size: 100%;
    object-fit: cover;
  }

  .letters {
    font-size: calc(var(--avatar-size) * 0.4);
    font-weight: 600;
    letter-spacing: 0.01em;
    line-height: 1;
  }

  .profile-avatar[data-color="1"] {
    --avatar-top: var(--avatar-1-top);
    --avatar-bottom: var(--avatar-1-bottom);
  }

  .profile-avatar[data-color="2"] {
    --avatar-top: var(--avatar-2-top);
    --avatar-bottom: var(--avatar-2-bottom);
  }

  .profile-avatar[data-color="3"] {
    --avatar-top: var(--avatar-3-top);
    --avatar-bottom: var(--avatar-3-bottom);
  }

  .profile-avatar[data-color="4"] {
    --avatar-top: var(--avatar-4-top);
    --avatar-bottom: var(--avatar-4-bottom);
  }

  .profile-avatar[data-color="5"] {
    --avatar-top: var(--avatar-5-top);
    --avatar-bottom: var(--avatar-5-bottom);
  }

  .profile-avatar[data-color="6"] {
    --avatar-top: var(--avatar-6-top);
    --avatar-bottom: var(--avatar-6-bottom);
  }

  .profile-avatar[data-color="7"] {
    --avatar-top: var(--avatar-7-top);
    --avatar-bottom: var(--avatar-7-bottom);
  }

  .profile-avatar[data-color="8"] {
    --avatar-top: var(--avatar-8-top);
    --avatar-bottom: var(--avatar-8-bottom);
  }

  .profile-avatar[data-color="9"] {
    --avatar-top: var(--avatar-9-top);
    --avatar-bottom: var(--avatar-9-bottom);
  }

  @media (forced-colors: active) {
    .profile-avatar {
      background: Canvas;
      color: CanvasText;
      outline: 1px solid CanvasText;
    }
  }
</style>

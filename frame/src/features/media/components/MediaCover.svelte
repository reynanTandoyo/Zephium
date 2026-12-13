<script lang="ts">
  type Props = {
    /** The fixed 64x64 cover raster native sent. */
    image: ImageData;
    /** Edge of the square box it fills, in CSS pixels. */
    size: number;
    /** A disc instead of a softly rounded square. */
    round?: boolean;
  };

  let { image, size, round = false }: Props = $props();
  let canvas: HTMLCanvasElement | undefined = $state();

  $effect(() => {
    const pixels = image;
    if (!pixels || !canvas) return;
    canvas.getContext("2d")?.putImageData(pixels, 0, 0);
  });
</script>

<!--
  A page's cover art never reaches chrome as an address or an img source:
  native fetches it anonymously, decodes it and sends one fixed raster, which
  is painted here directly, exactly as favicons are.
-->
<canvas
  bind:this={canvas}
  class="media-cover"
  class:media-cover-round={round}
  width={image.width}
  height={image.height}
  style:width={`${size}px`}
  style:height={`${size}px`}
  aria-hidden="true"
  data-media-cover
></canvas>

<style>
  .media-cover {
    display: block;
    border-radius: var(--radius-inset);
  }

  .media-cover-round {
    border-radius: var(--radius-capsule);
  }
</style>

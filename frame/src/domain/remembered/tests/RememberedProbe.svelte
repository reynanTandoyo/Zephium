<script lang="ts">
  import { remembered } from "../index";

  let { name }: { name: string } = $props();
</script>

<p data-testid="value">{remembered.get(name) ?? "default"}</p>

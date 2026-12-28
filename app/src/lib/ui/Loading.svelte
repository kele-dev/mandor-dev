<script lang="ts">
  import Spinner from "./Spinner.svelte";

  let { text }: { text: string } = $props();
</script>

<p class="muted" role="status"><Spinner />{text}</p>

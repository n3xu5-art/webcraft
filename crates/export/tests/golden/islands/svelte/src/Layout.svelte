<script>
  import Top from "./components/Top.svelte";
  let { children } = $props();
</script>

<Top />
{@render children?.()}

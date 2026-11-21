<script>
  import SiteHeader from "./components/SiteHeader.svelte";
  let { children } = $props();
</script>

<SiteHeader />
{@render children?.()}

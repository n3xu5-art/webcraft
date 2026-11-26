<script>
  import Card from "../components/Card.svelte";

  let count = $state(0);
  let open = $state(false);
  const tips = ["Draw", "Export", "Own"];
</script>

<main class="home">
  <h1 class="title">Svelte fixture</h1>
  <p class="intro">A page with code in it.</p>
  <Card>
    <p>Inside a card.</p>
  </Card>
  <button class="counter" onclick={() => count++}>Clicked {count} times</button>
  <ul class="tips">
    {#each tips as tip}
      <li>{tip}</li>
    {/each}
  </ul>
  {#if open}
    <p class="more">More.</p>
  {/if}
  <button onclick={() => (open = !open)}>Toggle</button>
  <p class="note">{"A { brace and a } brace"}</p>
</main>

<style>
  .home {
    display: flex;
    flex-direction: column;
    gap: 16px;
    padding: 24px;
  }

  .title {
    font-size: 2rem;
  }
</style>

<script>
  let count = $state(5);
</script>

<div>
  <button onclick={() => count++}>Count {count}</button>
  <header>
    <p>Shared header</p>
  </header>
  <main>
    <h1>Island site</h1>
    <ul>
      <!-- webcraft: JSX code kept in the site file -->
      <!-- webcraft: Solid JSX code kept in the site file -->
      <!-- webcraft: Vue template code kept in the site file -->
      {#each items as item}
        <li>{item.name}</li>
      {/each}
      <!-- webcraft: Astro code kept in the site file -->
      <!-- webcraft: Nunjucks code kept in the site file -->
      <!-- webcraft: Liquid code kept in the site file -->
      <!-- webcraft: Go template code kept in the site file -->
      <!-- webcraft: Jinja code kept in the site file -->
    </ul>
  </main>
</div>

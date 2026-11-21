<script setup>
import Layout from "../Layout.vue";
</script>

<template>
  <Layout>
    <main v-pre class="content">
      <h1 class="title">Plain files you own</h1>
      <p class="intro">Draw a page, get HTML &amp; CSS that reflows.</p>
      <img src="hero.png" alt="A page being drawn on a canvas" />
      <section class="cards">
        <article class="card">
          <h2>Semantic</h2>
          <p>Real elements, not boxes.</p>
        </article>
        <article class="card">
          <h2>Responsive</h2>
          <p>Breakpoints from small up.</p>
        </article>
      </section>
    </main>
    <footer v-pre>
      <p>Made with WebCraft</p>
    </footer>
  </Layout>
</template>

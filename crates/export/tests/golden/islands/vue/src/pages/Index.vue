<script setup>
import { ref } from "vue";
const count = ref(5);
</script>

<template>
  <div>
    <button @click="count++">Count {{ count }}</button>
    <header v-pre>
      <p>Shared header</p>
    </header>
    <main v-pre>
      <h1>Island site</h1>
      <ul>
        <!-- webcraft: JSX code kept in the site file -->
        <!-- webcraft: Solid JSX code kept in the site file -->
        <li v-for="item in items" :key="item.id">
          {{ item.name }}
        </li>
        <!-- webcraft: Svelte code kept in the site file -->
        <!-- webcraft: Astro code kept in the site file -->
        <!-- webcraft: Nunjucks code kept in the site file -->
        <!-- webcraft: Liquid code kept in the site file -->
        <!-- webcraft: Go template code kept in the site file -->
        <!-- webcraft: Jinja code kept in the site file -->
      </ul>
    </main>
  </div>
</template>

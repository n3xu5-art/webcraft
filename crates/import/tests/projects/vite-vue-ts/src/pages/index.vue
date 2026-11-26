<script setup lang="ts">
import { ref } from "vue";
import Card from "../components/Card.vue";

const count = ref<number>(0);
const open = ref<boolean>(false);
const tips: string[] = ["Draw", "Export", "Own"];
</script>

<template>
  <main class="home">
    <h1 class="title">Vue fixture</h1>
    <p class="intro">A page with code in it.</p>
    <Card>
      <p>Inside a card.</p>
    </Card>
    <button class="counter" @click="count++">Clicked {{ count }} times</button>
    <ul class="tips">
      <li v-for="tip in tips" :key="tip">{{ tip }}</li>
    </ul>
    <p v-if="open" class="more">More.</p>
    <button @click="open = !open">Toggle</button>
    <p class="note">{{ "A { brace and a } brace" }}</p>
  </main>
</template>

<style scoped>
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

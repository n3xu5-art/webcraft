<script setup>
import Layout from "../Layout.vue";
</script>

<template>
  <Layout>
    <main v-pre>
      <h1>Members</h1>
      <form method="post" action="/_webcraft/auth/sign-out">
        <button type="submit">Sign out</button>
      </form>
      <form method="post" action="/_webcraft/auth/sign-out">
        <button class="sign-out" type="submit">Leave</button>
      </form>
    </main>
  </Layout>
</template>

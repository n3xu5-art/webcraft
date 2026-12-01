<script setup>
import Layout from "../Layout.vue";
</script>

<template>
  <Layout>
    <main v-pre>
      <h1>Home</h1>
      <iframe src="https://www.youtube-nocookie.com/embed/YbJOTdZBX1g" title="Tom &amp; &quot;Jerry&quot; &lt;b&gt;{{ x }}&lt;/b&gt; {% y %} ${z} `q`" loading="lazy" referrerpolicy="strict-origin-when-cross-origin" allow="encrypted-media; picture-in-picture; fullscreen" allowfullscreen></iframe>
      <figure data-video="YbJOTdZBX1g">
        <img src="images/poster.jpg" alt="" />
        <a href="https://www.youtube.com/watch?v=YbJOTdZBX1g">Watch “Tom &amp; &quot;Jerry&quot; &lt;b&gt;{{ x }}&lt;/b&gt; {% y %} ${z} `q`” on YouTube</a>
        <button type="button" data-video-play hidden>Play here (loads YouTube)</button>
      </figure>
    </main>
  </Layout>
</template>

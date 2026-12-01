import Layout from "../Layout.jsx";

export default function About() {
  return (
    <Layout>
      <main>
        <h1>About</h1>
        <figure data-video="YbJOTdZBX1g">
          <a href="https://www.youtube.com/watch?v=YbJOTdZBX1g">Watch “Plain title” on YouTube</a>
          <button type="button" data-video-play hidden>Play here (loads YouTube)</button>
        </figure>
      </main>
    </Layout>
  );
}

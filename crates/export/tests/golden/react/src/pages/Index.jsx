import Layout from "../Layout.jsx";

export default function Index() {
  return (
    <Layout>
      <main className="content">
        <h1 className="title">Plain files you own</h1>
        <p className="intro">Draw a page, get HTML &amp; CSS that reflows.</p>
        <img src="hero.png" alt="A page being drawn on a canvas" />
        <section className="cards">
          <article className="card">
            <h2>Semantic</h2>
            <p>Real elements, not boxes.</p>
          </article>
          <article className="card">
            <h2>Responsive</h2>
            <p>Breakpoints from small up.</p>
          </article>
        </section>
      </main>
      <footer>
        <p>Made with WebCraft</p>
      </footer>
    </Layout>
  );
}

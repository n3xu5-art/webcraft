import Layout from "../Layout.jsx";

export default function Index() {
  return (
    <Layout>
      <main className="flex flex-col gap-6 p-4">
        <h1 className="text-[2.5rem]">Plain files you own</h1>
        <p className="max-w-[640px]">Draw a page, get HTML &amp; CSS that reflows.</p>
        <img src="hero.png" alt="A page being drawn on a canvas" />
        <section className="grid grid-cols-1 gap-4 wide:grid-cols-2">
          <article className="flex flex-col gap-2 p-4">
            <h2>Semantic</h2>
            <p>Real elements, not boxes.</p>
          </article>
          <article className="flex flex-col gap-2 p-4">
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

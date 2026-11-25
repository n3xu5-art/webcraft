import { useState } from "react";

export default function Page() {
  const [count, setCount] = useState(5);
  return (
    <div>
      <button onClick={() => setCount(count + 1)}>Count {count}</button>
      <header>
        <p>Shared header</p>
      </header>
      <main>
        <h1>Island site</h1>
        <ul>
          {items.map((item) => (
            <li key={item.id}>{item.name}</li>
          ))}
          {/* webcraft: Solid JSX code kept in the site file */}
          {/* webcraft: Vue template code kept in the site file */}
          {/* webcraft: Svelte code kept in the site file */}
          {/* webcraft: Astro code kept in the site file */}
          {/* webcraft: Nunjucks code kept in the site file */}
          {/* webcraft: Liquid code kept in the site file */}
          {/* webcraft: Go template code kept in the site file */}
          {/* webcraft: Jinja code kept in the site file */}
        </ul>
      </main>
    </div>
  );
}

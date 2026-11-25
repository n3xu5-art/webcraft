import { useState } from "preact/hooks";

export default function Home() {
  const [name, setName] = useState("world");
  return (
    <main class="home">
      <h1>Preact app</h1>
      <p>Hello, {name}!</p>
      <input value={name} onInput={(e) => setName(e.target.value)} />
      <a href="/about.html" class="link">About</a>
    </main>
  );
}

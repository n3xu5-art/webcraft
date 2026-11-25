import { createSignal, For } from "solid-js";

export default function Home() {
  const [items] = createSignal(["One", "Two"]);
  return (
    <main class="home">
      <h1>Solid app</h1>
      <ul>
        <For each={items()}>{(item) => <li>{item}</li>}</For>
      </ul>
      <label for="q">Search</label>
    </main>
  );
}

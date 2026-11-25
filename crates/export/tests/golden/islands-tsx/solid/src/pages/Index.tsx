import { createSignal } from "solid-js";

function Counter(props: { label: string }) {
  const [count, setCount] = createSignal<number>(0);
  return <button onClick={() => setCount(count() + 1)}>{props.label} {count()}</button>;
}

export default function Page() {
  return (
    <div>
      <header>
        <p>Shared header</p>
      </header>
      <main>
        <h1>Typed</h1>
        <Counter label="Clicks" />
        <ul>
          {[1, 2, 3].map((n) => (
            <li>Item {n}</li>
          ))}
        </ul>
      </main>
    </div>
  );
}

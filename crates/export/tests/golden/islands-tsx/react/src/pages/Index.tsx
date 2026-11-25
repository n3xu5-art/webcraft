import { useState } from "react";

function Counter({ label }: { label: string }) {
  const [count, setCount] = useState<number>(0);
  return <button onClick={() => setCount(count + 1)}>{label} {count}</button>;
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
            <li key={n}>Item {n}</li>
          ))}
        </ul>
      </main>
    </div>
  );
}

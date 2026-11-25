import { useState } from "react";
import Card from "../components/Card";
import "../style.css";

const tips = ["Draw", "Export", "Own"];

export default function Home() {
  const [count, setCount] = useState<number>(0);
  const [open, setOpen] = useState<boolean>(false);
  return (
    <main className="home">
      <h1 className="title">Fixture app</h1>
      <p className="intro">A page with code in it.</p>
      <Card>
        <p>Inside a card.</p>
      </Card>
      <button className="counter" onClick={() => setCount(count + 1)}>
        Clicked {count} times
      </button>
      <ul className="tips">
        {tips.map((tip) => (
          <li key={tip}>{tip}</li>
        ))}
      </ul>
      {open && <p className="more">More.</p>}
      <button onClick={() => setOpen(!open)}>Toggle</button>
    </main>
  );
}
